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
        Self {
            program: crate::managed::resolve_ww_program(),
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
        file: Option<String>,
        action: Option<String>,
        downloading: Option<bool>,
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
            let stdout_events = event_tx.clone();
            let stdout_thread = match thread::Builder::new()
                .name("ww-backend-stdout".to_string())
                .spawn(move || read_stdout(stdout, stdout_shared, stdout_events))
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
            let stderr_events = event_tx.clone();
            if let Err(error) = thread::Builder::new()
                .name("ww-backend-stderr".to_string())
                .spawn(move || read_stderr(stderr, stderr_shared, stderr_events))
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

    pub fn cancel(&self) -> Result<Value, BackendError> {
        self.call("cancel", json!({}))
    }

    pub fn status(&self, game_path: Option<&Path>) -> Result<Value, BackendError> {
        self.call("status", params(&[], game_path))
    }

    pub fn check_updates(&self, game_path: Option<&Path>) -> Result<Value, BackendError> {
        self.call("check_updates", params(&[], game_path))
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

mod protocol;
#[cfg(test)]
mod tests;

use protocol::*;
