mod common;

use std::fs;
#[cfg(unix)]
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use common::{TestEnv, assert_code, assert_success, assert_usage_error, parse_json};
use serde_json::{Value, json};

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_secs() as i64
}

fn stats_dir(env: &TestEnv) -> std::path::PathBuf {
    env.home
        .join(".local")
        .join("share")
        .join("ww-launcher")
        .join("stats")
}

fn write_sessions(env: &TestEnv, lines: &[String]) {
    let dir = stats_dir(env);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("sessions.jsonl"), lines.join("\n")).unwrap();
}

fn session_line(start: i64, end: i64, duration_secs: u64, tier: &str) -> String {
    json!({
        "start": start,
        "end": end,
        "duration_secs": duration_secs,
        "tier": tier,
        "game_version": "4.0.0",
        "unclean": false,
    })
    .to_string()
}

fn run_stats(env: &TestEnv, args: &[&str]) -> (Value, std::process::Output) {
    let output = env
        .command(args)
        .env("TZ", "UTC")
        .output()
        .expect("run ww-launcher binary");
    let value = parse_json(&output);
    (value, output)
}

#[test]
fn stats_aggregates_sessions_and_prints_recent_sessions() {
    let env = TestEnv::new("stats-aggregate");
    let now = now_secs();
    let today_start = if cfg!(windows) {
        now
    } else {
        now - now.rem_euclid(86400)
    };
    let old_start = now - 40 * 86400;
    write_sessions(
        &env,
        &[
            session_line(today_start, today_start + 600, 600, "hd"),
            session_line(today_start, today_start + 1200, 1200, "uhd"),
            session_line(old_start, old_start + 3000, 3000, "sd"),
        ],
    );

    let (value, output) = run_stats(&env, &["--json", "stats"]);
    assert_code(&output, 0);
    assert_success(&value, "stats");
    let data = &value["data"];
    assert_eq!(data["total_secs"], Value::from(4800));
    assert_eq!(data["today_secs"], Value::from(1800));
    assert_eq!(data["week_secs"], Value::from(1800));
    assert_eq!(data["month_secs"], Value::from(1800));
    assert_eq!(data["streak_days"], Value::from(1));
    assert_eq!(data["launches"], Value::from(3));
    assert_eq!(data["average_secs"], Value::from(1600));
    assert_eq!(data["longest_secs"], Value::from(3000));
    let recent = data["recent"].as_array().expect("recent array");
    assert_eq!(recent.len(), 3);
    assert_eq!(recent[0]["duration_secs"], Value::from(1200));
    assert_eq!(recent[0]["tier"], Value::String("uhd".into()));
    assert_eq!(recent[1]["duration_secs"], Value::from(600));
    assert_eq!(recent[2]["duration_secs"], Value::from(3000));
    assert_eq!(
        data["path"],
        Value::String(stats_dir(&env).display().to_string())
    );

    let output = env
        .command(&["stats"])
        .env("TZ", "UTC")
        .output()
        .expect("run ww-launcher binary");
    assert_code(&output, 0);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("total_secs: 4800"), "stdout:\n{stdout}");
    assert!(stdout.contains("launches: 3"), "stdout:\n{stdout}");
    assert!(stdout.contains("recent:"), "stdout:\n{stdout}");
}

#[test]
fn stats_recovers_stale_active_session_once_and_marks_unclean() {
    let env = TestEnv::new("stats-recover");
    let now = now_secs();
    let dir = stats_dir(&env);
    fs::create_dir_all(&dir).unwrap();
    let start = now - 3600;
    let last_seen = now - 2400;
    fs::write(
        dir.join("active.json"),
        json!({
            "id": "stale-session",
            "start": start,
            "last_seen": last_seen,
            "tier": "hd",
            "game_version": "4.0.0",
            "game_dir": env.root.join("no-game"),
            "prefix": env.root.join("no-prefix"),
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("sessions.jsonl"),
        format!(
            "{}\nnot-json-line\n",
            session_line(start - 100, start - 40, 60, "sd")
        ),
    )
    .unwrap();

    let (value, output) = run_stats(&env, &["--json", "stats"]);
    assert_code(&output, 0);
    assert_success(&value, "stats");
    let data = &value["data"];
    assert_eq!(data["launches"], Value::from(2));
    assert_eq!(data["total_secs"], Value::from(1260));
    assert!(!dir.join("active.json").exists());
    let recent = data["recent"].as_array().unwrap();
    assert_eq!(recent[0]["start"], Value::from(start));
    assert_eq!(recent[0]["end"], Value::from(last_seen));
    assert_eq!(recent[0]["duration_secs"], Value::from(1200));
    assert_eq!(recent[0]["unclean"], Value::Bool(true));

    let (value, output) = run_stats(&env, &["--json", "stats"]);
    assert_code(&output, 0);
    assert_success(&value, "stats");
    assert_eq!(value["data"]["launches"], Value::from(2));
    assert_eq!(value["data"]["total_secs"], Value::from(1260));
}

#[test]
fn stats_on_empty_data_returns_zeros_and_rejects_extra_args() {
    let env = TestEnv::new("stats-empty");

    let (value, output) = run_stats(&env, &["--json", "stats"]);
    assert_code(&output, 0);
    assert_success(&value, "stats");
    let data = &value["data"];
    assert_eq!(data["total_secs"], Value::from(0));
    assert_eq!(data["launches"], Value::from(0));
    assert_eq!(data["streak_days"], Value::from(0));
    assert_eq!(data["recent"], Value::Array(Vec::new()));

    let output = env
        .command(&["--json", "stats", "extra"])
        .env("TZ", "UTC")
        .output()
        .expect("run ww-launcher binary");
    let value = parse_json(&output);
    assert_code(&output, 2);
    assert_usage_error(&value, "stats");
}

#[cfg(unix)]
#[test]
fn active_session_for_running_game_is_not_closed() {
    let env = TestEnv::new("stats-running");
    let now = now_secs();
    let dir = stats_dir(&env);
    fs::create_dir_all(&dir).unwrap();
    let prefix = env.root.join("prefix");
    let start = now - 120;
    let active = json!({
        "id": "live-session",
        "start": start,
        "last_seen": now,
        "tier": "hd",
        "game_version": null,
        "game_dir": env.root.join("no-game"),
        "prefix": prefix,
    })
    .to_string();
    fs::write(dir.join("active.json"), &active).unwrap();

    let mut child = Command::new("sh")
        .arg("-c")
        .arg("sleep 30; : wine")
        .env("WINEPREFIX", &prefix)
        .spawn()
        .expect("spawn fake game process");
    let (value, output) = run_stats(&env, &["--json", "stats"]);
    let _ = child.kill();
    let _ = child.wait();
    assert_code(&output, 0);
    assert_success(&value, "stats");
    assert_eq!(value["data"]["launches"], Value::from(0));
    assert_eq!(fs::read_to_string(dir.join("active.json")).unwrap(), active);
}
