use std::io::{self, Write};

use serde_json::json;

pub(crate) mod args;
pub(crate) mod commands;
pub(crate) mod help;
pub(crate) mod output;
pub(crate) mod support;
pub(crate) mod types;
#[cfg(test)]
mod tests;

use args::parse_args;
use commands::execute;
use help::HELP;
use output::{emit_error, emit_success, success_json, CliIo};
use types::Parsed;

pub fn run(args: Vec<String>) -> u8 {
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut stdout = stdout.lock();
    let mut stderr = stderr.lock();
    run_with_io(args, &mut stdout, &mut stderr)
}

pub fn run_with_io(args: Vec<String>, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let wants_json = args.iter().any(|arg| arg == "--json");
    let mut io = CliIo::new(wants_json, stdout, stderr);
    let parsed = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(error) => {
            let command = args
                .iter()
                .find(|arg| !arg.starts_with('-'))
                .map(String::as_str)
                .unwrap_or("ww-launcher");
            emit_error(&io, command, &error);
            return error.kind.code();
        }
    };
    match parsed {
        Parsed::Help => {
            if io.json {
                let value = success_json("help", json!({"text": HELP.trim_end()}));
                io.outln(&value.to_string());
            } else {
                io.outln(HELP.trim_end());
            }
            0
        }
        Parsed::Version => {
            let version = env!("CARGO_PKG_VERSION");
            if io.json {
                let value = success_json("version", json!({"version": version}));
                io.outln(&value.to_string());
            } else {
                io.outln(&format!("ww-launcher {version}"));
            }
            0
        }
        Parsed::Run(global, command) => {
            io.json = global.json;
            match execute(global, command.clone(), &io) {
                Ok(data) => {
                    emit_success(&io, command.name(), data);
                    0
                }
                Err(error) => {
                    emit_error(&io, command.name(), &error);
                    error.kind.code()
                }
            }
        }
    }
}
