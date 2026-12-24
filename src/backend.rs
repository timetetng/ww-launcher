use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Map, Value, json};

const STDERR_TAIL_LIMIT: usize = 8192;

#[derive(Debug, Clone)]
pub struct BackendConfig {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
}

impl Default for BackendConfig {
    fn default() -> Self {
        let program = std::env::var("WW_LAUNCHER_WW")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "ww".to_string());
        Self {
            program,
            args: Vec::new(),
            envs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BackendError {
    Spawn(String),
    Io(String),
    Server { code: String, message: String },
    Protocol(String),
    Disconnected { message: String },
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn(message) => write!(f, "{message}"),
            Self::Io(message) => write!(f, "{message}"),
            Self::Server { code, message } => write!(f, "{code}: {message}"),
            Self::Protocol(message) => write!(f, "{message}"),
            Self::Disconnected { message } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for BackendError {}

#[derive(Debug, Clone, PartialEq)]
pub enum BackendEvent {
    Ready {
        protocol: u64,
        version: String,
    },
    Log {
        request_id: Option<u64>,
        level: String,
        message: String,
    },
    Progress {
        request_id: Option<u64>,
        task_id: u64,
        kind: Option<String>,
        label: String,
        completed: f64,
        total: Option<f64>,
        speed: Option<f64>,
        state: String,
    },
    Disconnected {
        message: String,
    },
    ProtocolError {
        line: String,
        message: String,
    },
}

type PendingSender = Sender<Result<Value, BackendError>>;
type RequestId = u64;

struct PendingState {
    pending: HashMap<RequestId, PendingSender>,
    disconnected: Option<String>,
}

struct Shared {
    state: Mutex<PendingState>,
    stderr_tail: Mutex<String>,
}

struct BackendInner {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    shared: Arc<Shared>,
    next_id: AtomicU64,
    events: Mutex<Receiver<BackendEvent>>,
}

#[derive(Clone)]
pub struct BackendClient {
    inner: Arc<BackendInner>,
}

impl BackendClient {
    pub fn spawn(config: BackendConfig) -> Result<Self, BackendError> {
        let mut command = Command::new(&config.program);
        command
            .args(&config.args)
            .arg("serve")
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &config.envs {
            command.env(key, value);
        }
        let mut child = command.spawn().map_err(|error| {
            BackendError::Spawn(format!("无法启动 {}: {error}", config.program))
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            BackendError::Spawn("ww-manager 标准输入不可用".to_string())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            BackendError::Spawn("ww-manager 标准输出不可用".to_string())
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            BackendError::Spawn("ww-manager 标准错误不可用".to_string())
        })?;

        let shared = Arc::new(Shared {
            state: Mutex::new(PendingState {
                pending: HashMap::new(),
                disconnected: None,
            }),
            stderr_tail: Mutex::new(String::new()),
        });
        let (event_tx, event_rx) = mpsc::channel();

        {
            let stdout_shared = Arc::clone(&shared);
            let stdout_thread = match thread::Builder::new()
                .name("ww-backend-stdout".to_string())
                .spawn(move || read_stdout(stdout, stdout_shared, event_tx))
            {
                Ok(handle) => handle,
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(BackendError::Spawn(format!(
                        "无法启动输出读取线程: {error}"
                    )));
                }
            };
            let stderr_shared = Arc::clone(&shared);
            if let Err(error) = thread::Builder::new()
                .name("ww-backend-stderr".to_string())
                .spawn(move || read_stderr(stderr, stderr_shared))
            {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_thread.join();
                return Err(BackendError::Spawn(format!(
                    "无法启动错误读取线程: {error}"
                )));
            }
        }

        Ok(Self {
            inner: Arc::new(BackendInner {
                child: Mutex::new(child),
                stdin: Mutex::new(stdin),
                shared,
                next_id: AtomicU64::new(1),
                events: Mutex::new(event_rx),
            }),
        })
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, BackendError> {
        if !params.is_object() {
            return Err(BackendError::Protocol(
                "请求参数必须是 JSON 对象".to_string(),
            ));
        }
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        {
            let mut state = lock(&self.inner.shared.state);
            if let Some(message) = &state.disconnected {
                return Err(BackendError::Disconnected {
                    message: message.clone(),
                });
            }
            state.pending.insert(id, tx);
        }

        let request = json!({ "id": id, "method": method, "params": params });
        let line = serde_json::to_string(&request)
            .map_err(|error| BackendError::Protocol(format!("无法编码请求: {error}")))?;
        let write_result = {
            let mut stdin = lock(&self.inner.stdin);
            stdin
                .write_all(line.as_bytes())
                .and_then(|_| stdin.write_all(b"\n"))
                .and_then(|_| stdin.flush())
        };
        if let Err(error) = write_result {
            let mut state = lock(&self.inner.shared.state);
            state.pending.remove(&id);
            let disconnected = state.disconnected.clone();
            drop(state);
            if let Some(message) = disconnected {
                return Err(BackendError::Disconnected { message });
            }
            return Err(BackendError::Io(format!(
                "写入 ww-manager 请求失败: {error}"
            )));
        }

        match rx.recv() {
            Ok(result) => result,
            Err(_) => Err(BackendError::Disconnected {
                message: "ww-manager 后端响应通道已关闭".to_string(),
            }),
        }
    }

    pub fn drain_events(&self) -> Vec<BackendEvent> {
        let receiver = lock(&self.inner.events);
        receiver.try_iter().collect()
    }

    pub fn stderr_tail(&self) -> String {
        lock(&self.inner.shared.stderr_tail).clone()
    }

    pub fn ping(&self) -> Result<Value, BackendError> {
        self.call("ping", json!({}))
    }

    pub fn status(&self, game_path: Option<&Path>) -> Result<Value, BackendError> {
        self.call("status", params(&[], game_path))
    }

    pub fn config_list(&self) -> Result<Value, BackendError> {
        self.call("config", json!({}))
    }

    pub fn config_get(&self, key: &str) -> Result<Value, BackendError> {
        self.call("config", json!({ "key": key }))
    }

    pub fn config_set(&self, key: &str, value: Value) -> Result<Value, BackendError> {
        self.call("config", json!({ "key": key, "value": value }))
    }

    pub fn config_unset(&self, key: &str) -> Result<Value, BackendError> {
        self.call("config", json!({ "key": key, "unset": true }))
    }

    pub fn sync(
        &self,
        game_path: &Path,
        force: bool,
        new: bool,
        recheck: bool,
    ) -> Result<Value, BackendError> {
        self.call(
            "sync",
            params(
                &[
                    ("force", json!(force)),
                    ("new", json!(new)),
                    ("recheck", json!(recheck)),
                ],
                Some(game_path),
            ),
        )
    }

    pub fn download(
        &self,
        game_path: &Path,
        server: &str,
        tier: &str,
        force: bool,
    ) -> Result<Value, BackendError> {
        self.call(
            "download",
            params(
                &[
                    ("server", json!(server)),
                    ("tier", json!(tier)),
                    ("force", json!(force)),
                ],
                Some(game_path),
            ),
        )
    }

    pub fn resource_list(&self, game_path: &Path) -> Result<Value, BackendError> {
        self.call(
            "resource",
            params(&[("action", json!("list"))], Some(game_path)),
        )
    }

    pub fn resource_install(
        &self,
        game_path: &Path,
        tier: &str,
        config_url: Option<&str>,
        force_md5: bool,
        force: bool,
    ) -> Result<Value, BackendError> {
        let mut map = base_params(Some(game_path));
        map.insert("action".to_string(), json!("install"));
        map.insert("tier".to_string(), json!(tier));
        map.insert("force_md5".to_string(), json!(force_md5));
        map.insert("force".to_string(), json!(force));
        if let Some(url) = config_url {
            map.insert("config_url".to_string(), json!(url));
        }
        self.call("resource", Value::Object(map))
    }

    pub fn resource_remove(
        &self,
        game_path: &Path,
        tier: &str,
        confirmed: bool,
    ) -> Result<Value, BackendError> {
        self.call(
            "resource",
            params(
                &[
                    ("action", json!("remove")),
                    ("tier", json!(tier)),
                    ("confirmed", json!(confirmed)),
                ],
                Some(game_path),
            ),
        )
    }

    pub fn resource_use(&self, game_path: &Path, tier: &str) -> Result<Value, BackendError> {
        self.call(
            "resource",
            params(
                &[("action", json!("use")), ("tier", json!(tier))],
                Some(game_path),
            ),
        )
    }

    pub fn launch(&self, game_path: &Path) -> Result<Value, BackendError> {
        self.call("launch", params(&[], Some(game_path)))
    }

    pub fn setup_check(&self, game_path: Option<&Path>) -> Result<Value, BackendError> {
        self.call(
            "setup_linux",
            params(&[("action", json!("check"))], game_path),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn setup_run(
        &self,
        game_path: &Path,
        yes: bool,
        no_install: bool,
        check_only: bool,
        rebuild: bool,
        proton: Option<&str>,
    ) -> Result<Value, BackendError> {
        let mut map = base_params(Some(game_path));
        map.insert("action".to_string(), json!("run"));
        map.insert("yes".to_string(), json!(yes));
        map.insert("no_install".to_string(), json!(no_install));
        map.insert("check_only".to_string(), json!(check_only));
        map.insert("rebuild".to_string(), json!(rebuild));
        if let Some(proton) = proton.filter(|value| !value.trim().is_empty()) {
            map.insert("proton".to_string(), json!(proton.trim()));
        }
        self.call("setup_linux", Value::Object(map))
    }

    pub fn checkout(
        &self,
        game_path: &Path,
        server: &str,
        force_sync: bool,
        force: bool,
        cache_mode: Option<&str>,
    ) -> Result<Value, BackendError> {
        let mut map = base_params(Some(game_path));
        map.insert("server".to_string(), json!(server));
        map.insert("force_sync".to_string(), json!(force_sync));
        map.insert("force".to_string(), json!(force));
        if let Some(mode) = cache_mode {
            map.insert("cache_mode".to_string(), json!(mode));
        }
        self.call("checkout", Value::Object(map))
    }

    pub fn predownload(
        &self,
        game_path: &Path,
        action: &str,
        force: bool,
        config_url: Option<&str>,
        confirmed: bool,
    ) -> Result<Value, BackendError> {
        self.predownload_with_method(
            "predownload",
            game_path,
            action,
            force,
            config_url,
            confirmed,
        )
    }

    pub fn incremental(
        &self,
        game_path: &Path,
        action: &str,
        force: bool,
        config_url: Option<&str>,
        confirmed: bool,
    ) -> Result<Value, BackendError> {
        self.predownload_with_method(
            "incremental",
            game_path,
            action,
            force,
            config_url,
            confirmed,
        )
    }

    fn predownload_with_method(
        &self,
        method: &str,
        game_path: &Path,
        action: &str,
        force: bool,
        config_url: Option<&str>,
        confirmed: bool,
    ) -> Result<Value, BackendError> {
        let mut map = base_params(Some(game_path));
        map.insert("action".to_string(), json!(action));
        map.insert("force".to_string(), json!(force));
        map.insert("confirmed".to_string(), json!(confirmed));
        if let Some(url) = config_url {
            map.insert("config_url".to_string(), json!(url));
        }
        self.call(method, Value::Object(map))
    }

    pub fn clean_list(&self, game_path: &Path) -> Result<Value, BackendError> {
        self.call(
            "clean",
            params(&[("action", json!("list"))], Some(game_path)),
        )
    }

    pub fn clean_delete(
        &self,
        game_path: &Path,
        key: &str,
        confirmed: bool,
        confirm_server: Option<&str>,
    ) -> Result<Value, BackendError> {
        let mut map = base_params(Some(game_path));
        map.insert("action".to_string(), json!("delete"));
        map.insert("key".to_string(), json!(key));
        map.insert("confirmed".to_string(), json!(confirmed));
        if let Some(server) = confirm_server {
            map.insert("confirm_server".to_string(), json!(server));
        }
        self.call("clean", Value::Object(map))
    }

    pub fn update(&self) -> Result<Value, BackendError> {
        self.call("update", json!({}))
    }

    pub fn log(&self, game_path: &Path) -> Result<Value, BackendError> {
        self.call("log", params(&[], Some(game_path)))
    }
}

impl Drop for BackendInner {
    fn drop(&mut self) {
        let message = format_disconnected(&lock(&self.shared.stderr_tail));
        let waiters = {
            let mut state = lock(&self.shared.state);
            state.disconnected = Some(message.clone());
            state
                .pending
                .drain()
                .map(|(_, sender)| sender)
                .collect::<Vec<_>>()
        };
        for sender in waiters {
            let _ = sender.send(Err(BackendError::Disconnected {
                message: message.clone(),
            }));
        }
        let mut child = lock(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn base_params(game_path: Option<&Path>) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(path) = game_path {
        map.insert(
            "game_path".to_string(),
            Value::String(path.to_string_lossy().into_owned()),
        );
    }
    map
}

fn params(extra: &[(&str, Value)], game_path: Option<&Path>) -> Value {
    let mut map = base_params(game_path);
    for (key, value) in extra {
        map.insert((*key).to_string(), value.clone());
    }
    Value::Object(map)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn read_stdout(
    stdout: std::process::ChildStdout,
    shared: Arc<Shared>,
    event_tx: Sender<BackendEvent>,
) {
    let reader = BufReader::new(stdout);
    for line in reader.lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let _ = event_tx.send(BackendEvent::ProtocolError {
                    line: String::new(),
                    message: format!("读取 ww-manager 输出失败: {error}"),
                });
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        handle_line(&line, &shared, &event_tx);
    }

    let message = format_disconnected(&lock(&shared.stderr_tail));
    let waiters = {
        let mut state = lock(&shared.state);
        state.disconnected = Some(message.clone());
        state
            .pending
            .drain()
            .map(|(_, sender)| sender)
            .collect::<Vec<_>>()
    };
    for sender in waiters {
        let _ = sender.send(Err(BackendError::Disconnected {
            message: message.clone(),
        }));
    }
    let _ = event_tx.send(BackendEvent::Disconnected { message });
}

fn read_stderr(stderr: std::process::ChildStderr, shared: Arc<Shared>) {
    let reader = BufReader::new(stderr);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let mut tail = lock(&shared.stderr_tail);
        tail.push_str(&line);
        tail.push('\n');
        if tail.len() > STDERR_TAIL_LIMIT {
            let cut = tail.len() - STDERR_TAIL_LIMIT;
            let cut = tail
                .char_indices()
                .find(|(index, _)| *index >= cut)
                .map(|(index, _)| index)
                .unwrap_or(tail.len());
            tail.drain(..cut);
        }
    }
}

fn format_disconnected(stderr_tail: &str) -> String {
    let tail = stderr_tail.trim();
    if tail.is_empty() {
        "ww-manager 后端已退出".to_string()
    } else {
        format!("ww-manager 后端已退出: {tail}")
    }
}

fn handle_line(line: &str, shared: &Shared, event_tx: &Sender<BackendEvent>) {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            let _ = event_tx.send(BackendEvent::ProtocolError {
                line: line.to_string(),
                message: format!("无法解析 ww-manager 输出: {error}"),
            });
            return;
        }
    };
    let Some(object) = value.as_object() else {
        let _ = event_tx.send(BackendEvent::ProtocolError {
            line: line.to_string(),
            message: "ww-manager 输出不是 JSON 对象".to_string(),
        });
        return;
    };

    if object.contains_key("event") {
        match parse_event(&value) {
            Ok(event) => {
                let _ = event_tx.send(event);
            }
            Err(message) => {
                let _ = event_tx.send(BackendEvent::ProtocolError {
                    line: line.to_string(),
                    message,
                });
            }
        }
        return;
    }

    let Some(ok) = object.get("ok").and_then(Value::as_bool) else {
        let _ = event_tx.send(BackendEvent::ProtocolError {
            line: line.to_string(),
            message: "ww-manager 响应缺少 ok 字段".to_string(),
        });
        return;
    };
    let Some(id) = object.get("id").and_then(Value::as_u64) else {
        let _ = event_tx.send(BackendEvent::ProtocolError {
            line: line.to_string(),
            message: "ww-manager 响应缺少整数 id".to_string(),
        });
        return;
    };
    let sender = lock(&shared.state).pending.remove(&id);
    let Some(sender) = sender else {
        let _ = event_tx.send(BackendEvent::ProtocolError {
            line: line.to_string(),
            message: format!("收到未知请求 id 的响应: {id}"),
        });
        return;
    };
    let result = if ok {
        Ok(object.get("result").cloned().unwrap_or(Value::Null))
    } else {
        let error = object.get("error");
        let code = error
            .and_then(|value| value.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("unknown_error")
            .to_string();
        let message = error
            .and_then(|value| value.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("ww-manager 返回未知错误")
            .to_string();
        Err(BackendError::Server { code, message })
    };
    let _ = sender.send(result);
}

fn parse_event(value: &Value) -> Result<BackendEvent, String> {
    let kind = value
        .get("event")
        .and_then(Value::as_str)
        .ok_or_else(|| "事件缺少字符串 event 字段".to_string())?;
    match kind {
        "ready" => Ok(BackendEvent::Ready {
            protocol: value.get("protocol").and_then(Value::as_u64).unwrap_or(0),
            version: value
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }),
        "log" => Ok(BackendEvent::Log {
            request_id: value.get("id").and_then(Value::as_u64),
            level: value
                .get("level")
                .and_then(Value::as_str)
                .unwrap_or("info")
                .to_string(),
            message: value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }),
        "progress" => Ok(BackendEvent::Progress {
            request_id: value.get("id").and_then(Value::as_u64),
            task_id: value.get("task_id").and_then(Value::as_u64).unwrap_or(0),
            kind: value
                .get("kind")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            label: value
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            completed: value
                .get("completed")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            total: value.get("total").and_then(Value::as_f64),
            speed: value.get("speed").and_then(Value::as_f64),
            state: value
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("updated")
                .to_string(),
        }),
        other => Err(format!("未知事件类型: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    static NEXT_SCRIPT: AtomicU64 = AtomicU64::new(1);

    const MOCK_SERVER: &str = r#"
import json
import sys


def send(payload):
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


send({"event": "ready", "protocol": 1, "version": "9.9.9"})
for raw in sys.stdin:
    line = raw.strip()
    if not line:
        continue
    request = json.loads(line)
    request_id = request.get("id")
    method = request.get("method")
    params = request.get("params") or {}
    if method == "config" and params.get("key") == "bad":
        send({"id": request_id, "ok": False, "error": {"code": "config_error", "message": "bad key"}})
        continue
    if method == "download":
        send({"event": "log", "id": request_id, "level": "info", "message": "started"})
        send({"event": "progress", "id": request_id, "task_id": 7, "kind": "download", "label": "pack", "completed": 1.5, "total": 3.0, "speed": 2.0, "state": "updated"})
        send({"event": "progress", "id": request_id, "task_id": 7, "kind": "download", "label": "pack", "completed": 3.0, "total": 3.0, "speed": 2.0, "state": "removed"})
    send({"id": request_id, "ok": True, "result": {"method": method, "params": params}})
"#;

    struct Mock {
        client: BackendClient,
        script: PathBuf,
    }

    impl Drop for Mock {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.script);
        }
    }

    fn mock() -> Mock {
        let unique = NEXT_SCRIPT.fetch_add(1, Ordering::SeqCst);
        let script = std::env::temp_dir().join(format!(
            "ww-launcher-mock-{}-{unique}.py",
            std::process::id()
        ));
        fs::write(&script, MOCK_SERVER).expect("写入 mock 服务脚本");
        let config = BackendConfig {
            program: "python3".to_string(),
            args: vec!["-u".to_string(), script.to_string_lossy().into_owned()],
            envs: Vec::new(),
        };
        let client = BackendClient::spawn(config).expect("启动 mock 服务");
        Mock { client, script }
    }

    fn assert_method(result: &Value, method: &str) {
        assert_eq!(result["method"], method);
    }

    #[test]
    fn all_command_methods_round_trip() {
        let mock = mock();
        let client = &mock.client;
        let game = Path::new("/tmp/ww-launcher-test-game");

        assert_method(&client.ping().unwrap(), "ping");

        let status = client.status(Some(game)).unwrap();
        assert_method(&status, "status");
        assert_eq!(status["params"]["game_path"], "/tmp/ww-launcher-test-game");
        assert_eq!(client.status(None).unwrap()["params"], json!({}));

        assert_eq!(client.config_list().unwrap()["params"], json!({}));
        assert_eq!(
            client.config_get("lang").unwrap()["params"],
            json!({"key": "lang"})
        );
        assert_eq!(
            client.config_set("lang", json!("en")).unwrap()["params"],
            json!({"key": "lang", "value": "en"})
        );
        assert_eq!(
            client.config_unset("lang").unwrap()["params"],
            json!({"key": "lang", "unset": true})
        );

        let sync = client.sync(game, true, false, true).unwrap();
        assert_method(&sync, "sync");
        assert_eq!(
            sync["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "force": true, "new": false, "recheck": true})
        );

        let download = client.download(game, "cn", "hd", true).unwrap();
        assert_method(&download, "download");
        assert_eq!(
            download["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "server": "cn", "tier": "hd", "force": true})
        );

        let resource_list = client.resource_list(game).unwrap();
        assert_method(&resource_list, "resource");
        assert_eq!(resource_list["params"]["action"], "list");
        assert_eq!(
            resource_list["params"]["game_path"],
            "/tmp/ww-launcher-test-game"
        );

        let resource_install = client
            .resource_install(
                game,
                "uhd",
                Some("https://example.invalid/index"),
                true,
                false,
            )
            .unwrap();
        assert_method(&resource_install, "resource");
        assert_eq!(
            resource_install["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "install",
                "tier": "uhd",
                "config_url": "https://example.invalid/index",
                "force_md5": true,
                "force": false
            })
        );

        let resource_remove = client.resource_remove(game, "sd", true).unwrap();
        assert_method(&resource_remove, "resource");
        assert_eq!(
            resource_remove["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "action": "remove", "tier": "sd", "confirmed": true})
        );

        let resource_use = client.resource_use(game, "hd").unwrap();
        assert_method(&resource_use, "resource");
        assert_eq!(
            resource_use["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "action": "use", "tier": "hd"})
        );

        let launch = client.launch(game).unwrap();
        assert_method(&launch, "launch");
        assert_eq!(
            launch["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game"})
        );

        let setup_check = client.setup_check(Some(game)).unwrap();
        assert_method(&setup_check, "setup_linux");
        assert_eq!(
            setup_check["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "action": "check"})
        );

        let setup_run = client
            .setup_run(game, true, false, false, true, Some("11.0-20"))
            .unwrap();
        assert_method(&setup_run, "setup_linux");
        assert_eq!(
            setup_run["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "run",
                "yes": true,
                "no_install": false,
                "check_only": false,
                "rebuild": true,
                "proton": "11.0-20"
            })
        );

        let checkout = client
            .checkout(game, "bilibili", true, false, Some("hardlink"))
            .unwrap();
        assert_method(&checkout, "checkout");
        assert_eq!(
            checkout["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "server": "bilibili",
                "force_sync": true,
                "force": false,
                "cache_mode": "hardlink"
            })
        );
        let checkout_default = client.checkout(game, "cn", false, false, None).unwrap();
        assert!(checkout_default["params"].get("cache_mode").is_none());

        let predownload = client
            .predownload(
                game,
                "apply",
                true,
                Some("https://example.invalid/cfg"),
                true,
            )
            .unwrap();
        assert_method(&predownload, "predownload");
        assert_eq!(
            predownload["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "apply",
                "force": true,
                "confirmed": true,
                "config_url": "https://example.invalid/cfg"
            })
        );

        let incremental = client
            .incremental(game, "download", false, None, false)
            .unwrap();
        assert_method(&incremental, "incremental");
        assert_eq!(
            incremental["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "download",
                "force": false,
                "confirmed": false
            })
        );

        let clean_list = client.clean_list(game).unwrap();
        assert_method(&clean_list, "clean");
        assert_eq!(clean_list["params"]["action"], "list");

        let clean_delete = client
            .clean_delete(game, "cache:packages", true, Some("cn"))
            .unwrap();
        assert_method(&clean_delete, "clean");
        assert_eq!(
            clean_delete["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "delete",
                "key": "cache:packages",
                "confirmed": true,
                "confirm_server": "cn"
            })
        );

        assert_method(&client.update().unwrap(), "update");
        let log = client.log(game).unwrap();
        assert_method(&log, "log");
        assert_eq!(
            log["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game"})
        );
    }

    #[test]
    fn events_are_decoded_from_download() {
        let mock = mock();
        let client = &mock.client;
        client.ping().unwrap();

        let events = client.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            BackendEvent::Ready { protocol: 1, version } if version == "9.9.9"
        )));

        client
            .download(Path::new("/tmp/ww-launcher-test-game"), "cn", "hd", false)
            .unwrap();
        let events = client.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            BackendEvent::Log { request_id: Some(_), level, message }
                if level == "info" && message == "started"
        )));
        let progress: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                BackendEvent::Progress {
                    task_id,
                    kind,
                    label,
                    completed,
                    total,
                    speed,
                    state,
                    ..
                } => Some((
                    *task_id,
                    kind.as_deref(),
                    label.as_str(),
                    *completed,
                    *total,
                    *speed,
                    state.as_str(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            progress,
            vec![
                (
                    7,
                    Some("download"),
                    "pack",
                    1.5,
                    Some(3.0),
                    Some(2.0),
                    "updated"
                ),
                (
                    7,
                    Some("download"),
                    "pack",
                    3.0,
                    Some(3.0),
                    Some(2.0),
                    "removed"
                ),
            ]
        );
    }

    #[test]
    fn server_errors_are_returned_and_process_stays_alive() {
        let mock = mock();
        let client = &mock.client;
        let error = client.config_get("bad").unwrap_err();
        assert_eq!(
            error,
            BackendError::Server {
                code: "config_error".to_string(),
                message: "bad key".to_string(),
            }
        );
        assert_eq!(client.ping().unwrap()["method"], "ping");
    }

    #[test]
    fn spawn_failure_is_reported() {
        let config = BackendConfig {
            program: "/definitely/not/a/ww-manager".to_string(),
            args: Vec::new(),
            envs: Vec::new(),
        };
        assert!(matches!(
            BackendClient::spawn(config),
            Err(BackendError::Spawn(_))
        ));
    }

    #[test]
    fn real_backend_safe_command_smoke_when_configured() {
        let Ok(program) = std::env::var("WW_MANAGER_BIN") else {
            eprintln!("未设置 WW_MANAGER_BIN，跳过真实后端冒烟测试");
            return;
        };
        let unique = NEXT_SCRIPT.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("ww-launcher-real-{}-{unique}", std::process::id()));
        let game = root.join("game");
        let config_home = root.join("config");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&config_home).unwrap();
        let config = BackendConfig {
            program,
            args: Vec::new(),
            envs: vec![(
                "XDG_CONFIG_HOME".to_string(),
                config_home.to_string_lossy().into_owned(),
            )],
        };
        let client = BackendClient::spawn(config).expect("启动真实 ww-manager");

        let ping = client.ping().expect("ping");
        assert!(ping["protocol"].is_number());
        let status = client.status(Some(&game)).expect("status");
        assert_eq!(
            status["game_dir"],
            game.to_string_lossy().as_ref(),
            "status 返回游戏目录"
        );
        let config_list = client.config_list().expect("config list");
        assert!(config_list["items"].is_array());
        let lang = client.config_get("lang").expect("config get");
        assert_eq!(lang["items"][0]["key"], "lang");
        client.config_set("lang", json!("zh")).expect("config set");
        client.config_unset("lang").expect("config unset");

        assert!(client.resource_list(&game).expect("resource list")["tiers"].is_array());
        assert!(client.clean_list(&game).expect("clean list")["categories"].is_array());
        let log = client.log(&game).expect("log");
        assert!(log.get("found").is_some());

        let missing = game.join("missing");
        let sync_error = client.sync(&missing, false, false, false).unwrap_err();
        assert!(matches!(
            sync_error,
            BackendError::Server { ref code, .. } if code == "path_not_found"
        ));
        let download_error = client
            .download(&game, "bad-server", "hd", false)
            .unwrap_err();
        assert!(matches!(
            download_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let install_error = client
            .call("resource", json!({"action": "install", "game_path": game}))
            .unwrap_err();
        assert!(matches!(
            install_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let remove_error = client.resource_remove(&game, "hd", false).unwrap_err();
        assert!(matches!(
            remove_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let checkout_error = client
            .checkout(&game, "bad-server", false, false, None)
            .unwrap_err();
        assert!(matches!(
            checkout_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let predownload_error = client
            .predownload(&game, "apply", false, None, false)
            .unwrap_err();
        assert!(matches!(
            predownload_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let incremental_error = client
            .incremental(&game, "apply", false, None, false)
            .unwrap_err();
        assert!(matches!(
            incremental_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let clean_error = client
            .clean_delete(&game, "no-such-target", true, None)
            .unwrap_err();
        assert!(matches!(
            clean_error,
            BackendError::Server { ref code, .. } if code == "not_found"
        ));

        drop(client);
        let _ = fs::remove_dir_all(&root);
    }
}
