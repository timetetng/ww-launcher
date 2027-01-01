//! 日志级别、时间与游戏日志过滤的纯逻辑。

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogTone {
    Default,
    Command,
    Success,
    Warn,
    Error,
}

pub(crate) fn local_utc_offset_seconds() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .and_then(|raw| parse_utc_offset(raw.trim()))
            .unwrap_or(0)
    })
}

pub(crate) fn parse_utc_offset(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() < 5 {
        return None;
    }
    let sign = match bytes[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let hours: i64 = raw.get(1..3)?.parse().ok()?;
    let minutes: i64 = raw.get(3..5)?.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3_600 + minutes * 60))
}

pub(crate) fn clock_time() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let seconds_of_day = (seconds + local_utc_offset_seconds()).rem_euclid(86_400) as u64;
    let hours = seconds_of_day / 3_600;
    let minutes = (seconds_of_day % 3_600) / 60;
    let secs = seconds_of_day % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

pub(crate) fn log_tone(level: &str, message: &str) -> LogTone {
    let trimmed = message.trim_start();
    if level.eq_ignore_ascii_case("error")
        || level.eq_ignore_ascii_case("fatal")
        || trimmed.starts_with("[错误]")
        || trimmed.starts_with("[失败]")
    {
        return LogTone::Error;
    }
    if level.eq_ignore_ascii_case("warning")
        || level.eq_ignore_ascii_case("warn")
        || trimmed.starts_with("[提示]")
    {
        return LogTone::Warn;
    }
    if level.eq_ignore_ascii_case("success")
        || trimmed.starts_with("[完成]")
        || trimmed.starts_with("[✓")
        || trimmed.starts_with("✓")
    {
        return LogTone::Success;
    }
    if level.eq_ignore_ascii_case("command")
        || trimmed.starts_with('>')
        || trimmed.contains("> ww ")
    {
        return LogTone::Command;
    }
    if trimmed.contains("已完成")
        || trimmed.contains("已启动")
        || trimmed.contains("已就绪")
        || trimmed.contains("已关闭")
    {
        return LogTone::Success;
    }
    LogTone::Default
}



pub(crate) fn game_log_is_noise(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.contains('\u{FFFD}') || trimmed.starts_with("fixme:") {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("logwindows: error:") {
        return lower.contains("[callstack]")
            || lower.contains("can't get jsstacktrace")
            || lower.contains("can't get csharpstacktrace")
            || trimmed == "LogWindows: Error:";
    }
    if lower.starts_with("logd3d12rhi: error:") || lower.starts_with("logpakfile: error:") {
        return false;
    }
    if lower.starts_with("logkuropak: error:") {
        return !lower.contains("mounted failed");
    }
    const SIGNALS: [&str; 8] = [
        "wine: unimplemented function",
        "wine: call from",
        "unhandled exception",
        "native crash reporting",
        "fatal error!",
        "assertion failed",
        "out of memory",
        "backtrace:",
    ];
    !SIGNALS.iter().any(|signal| lower.contains(signal))
}

pub(crate) fn game_log_key(line: &str) -> String {
    line.chars()
        .filter(|character| character.is_alphabetic())
        .flat_map(char::to_lowercase)
        .take(160)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utc_offsets() {
        assert_eq!(parse_utc_offset("+0800"), Some(8 * 3600));
        assert_eq!(parse_utc_offset("-0530"), Some(-(5 * 3600 + 30 * 60)));
        assert_eq!(parse_utc_offset("+2400"), None);
        assert_eq!(parse_utc_offset("bad"), None);
    }

    #[test]
    fn classifies_log_tones() {
        assert_eq!(log_tone("error", "x"), LogTone::Error);
        assert_eq!(log_tone("info", "[提示] x"), LogTone::Warn);
        assert_eq!(log_tone("info", "✓ done"), LogTone::Success);
        assert_eq!(log_tone("info", "已完成"), LogTone::Success);
        assert_eq!(log_tone("command", "anything"), LogTone::Command);
        assert_eq!(log_tone("info", "hello"), LogTone::Default);
    }

    #[test]
    fn filters_game_log_noise_and_builds_keys() {
        assert!(game_log_is_noise("fixme: stub"));
        assert!(game_log_is_noise("LogWindows: Error: [Callstack]"));
        assert!(!game_log_is_noise("Unhandled exception occurred"));
        assert_eq!(game_log_key("Hello 123 World!"), "helloworld");
    }
}
