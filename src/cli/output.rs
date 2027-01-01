use std::cell::RefCell;
use std::io::Write;

use serde_json::{Value, json};

use super::types::CliError;

pub(crate) struct CliIo<'a> {
    pub(crate) json: bool,
    stdout: RefCell<&'a mut dyn Write>,
    stderr: RefCell<&'a mut dyn Write>,
}

impl<'a> CliIo<'a> {
    pub(crate) fn new(json: bool, stdout: &'a mut dyn Write, stderr: &'a mut dyn Write) -> Self {
        Self {
            json,
            stdout: RefCell::new(stdout),
            stderr: RefCell::new(stderr),
        }
    }

    pub(crate) fn outln(&self, text: &str) {
        let _ = writeln!(self.stdout.borrow_mut(), "{text}");
    }

    pub(crate) fn errln(&self, text: &str) {
        let _ = writeln!(self.stderr.borrow_mut(), "{text}");
    }

    pub(crate) fn log(&self, level: &str, message: &str) {
        if self.json {
            self.errln(&json!({"type": "log", "level": level, "message": message}).to_string());
        } else {
            self.errln(&format!("[{level}] {message}"));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn progress(
        &self,
        task_id: u64,
        kind: Option<&str>,
        label: &str,
        completed: f64,
        total: Option<f64>,
        speed: Option<f64>,
        state: &str,
    ) {
        if self.json {
            self.errln(
                &json!({
                    "type": "progress",
                    "task_id": task_id,
                    "kind": kind,
                    "label": label,
                    "completed": completed,
                    "total": total,
                    "speed": speed,
                    "state": state,
                })
                .to_string(),
            );
        } else {
            let total = total
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "?".into());
            let speed = speed
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into());
            self.errln(&format!(
                "progress task={task_id} kind={} label={label:?} completed={completed:.2} total={total} speed={speed} state={state}",
                kind.unwrap_or("")
            ));
        }
    }
}

pub(crate) fn success_json(command: &str, data: Value) -> Value {
    json!({"ok": true, "command": command, "data": data})
}

pub(crate) fn error_json(command: &str, error: &CliError) -> Value {
    json!({
        "ok": false,
        "command": command,
        "error": error.message,
        "kind": error.kind.label(),
    })
}

pub(crate) fn emit_success(io: &CliIo<'_>, command: &str, data: Value) {
    if io.json {
        io.outln(&success_json(command, data).to_string());
    } else {
        write_human(io, &data);
    }
}

pub(crate) fn emit_error(io: &CliIo<'_>, command: &str, error: &CliError) {
    if io.json {
        io.outln(&error_json(command, error).to_string());
    } else {
        io.errln(&format!("错误：{}", error.message));
    }
}

pub(crate) fn write_human(io: &CliIo<'_>, value: &Value) {
    let mut lines = Vec::new();
    collect_human(value, 0, &mut lines);
    if lines.is_empty() {
        io.outln("null");
        return;
    }
    for line in lines {
        io.outln(&line);
    }
}

pub(crate) fn collect_human(value: &Value, indent: usize, lines: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if map.is_empty() => lines.push(format!("{pad}{{}}")),
        Value::Object(map) => {
            for (key, item) in map {
                match item {
                    Value::Object(_) | Value::Array(_) => {
                        lines.push(format!("{pad}{key}:"));
                        collect_human(item, indent + 2, lines);
                    }
                    _ => lines.push(format!("{pad}{key}: {}", scalar_text(item))),
                }
            }
        }
        Value::Array(items) if items.is_empty() => lines.push(format!("{pad}[]")),
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::Object(_) | Value::Array(_) => {
                        lines.push(format!("{pad}-"));
                        collect_human(item, indent + 2, lines);
                    }
                    _ => lines.push(format!("{pad}- {}", scalar_text(item))),
                }
            }
        }
        other => lines.push(format!("{pad}{}", scalar_text(other))),
    }
}

pub(crate) fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "未设置".into(),
        other => other.to_string(),
    }
}
