use super::*;

pub(super) fn read_stdout(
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

pub(super) fn read_stderr(
    stderr: std::process::ChildStderr,
    shared: Arc<Shared>,
    event_tx: Sender<BackendEvent>,
) {
    let reader = BufReader::new(stderr);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        if !line.trim().is_empty() {
            let _ = event_tx.send(BackendEvent::Log {
                request_id: None,
                level: "stderr".to_string(),
                message: line.clone(),
            });
        }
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

pub(super) fn format_disconnected(stderr_tail: &str) -> String {
    let tail = stderr_tail.trim();
    if tail.is_empty() {
        "ww-manager 后端已退出".to_string()
    } else {
        format!("ww-manager 后端已退出: {tail}")
    }
}

pub(super) fn handle_line(line: &str, shared: &Shared, event_tx: &Sender<BackendEvent>) {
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

pub(super) fn parse_event(value: &Value) -> Result<BackendEvent, String> {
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
            file: value
                .get("file")
                .and_then(Value::as_str)
                .filter(|file| !file.is_empty())
                .map(ToString::to_string),
            action: value
                .get("action")
                .and_then(Value::as_str)
                .filter(|action| !action.is_empty())
                .map(ToString::to_string),
            downloading: value.get("downloading").and_then(Value::as_bool),
        }),
        other => Err(format!("未知事件类型: {other}")),
    }
}
