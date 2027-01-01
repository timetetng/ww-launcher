use serde_json::{Value, json};

use crate::stats;

use super::super::types::CliError;

pub(crate) fn execute_stats() -> Result<Value, CliError> {
    let now = stats::unix_now();
    let _ = stats::recover_stale(now);
    let sessions = stats::load_sessions();
    let tz = stats::SystemTimeZone;
    let summary = stats::summarize(&sessions, now, &tz);
    Ok(json!({
        "path": stats::stats_dir().display().to_string(),
        "total_secs": summary.total_secs,
        "today_secs": summary.today_secs,
        "week_secs": summary.week_secs,
        "month_secs": summary.month_secs,
        "streak_days": summary.streak_days,
        "launches": summary.launches,
        "average_secs": summary.average_secs,
        "longest_secs": summary.longest_secs,
        "recent": summary.recent,
    }))
}
