//! 本地游戏时长统计：会话记录、异常恢复与按本地时区聚合。

use std::collections::HashSet;
#[cfg(unix)]
use std::ffi::c_char;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::fsutil;
use crate::lock::FileLock;
use crate::runtime::{collect_game_pids, data_home, game_log_path};
use serde::{Deserialize, Serialize};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub start: i64,
    pub end: i64,
    pub duration_secs: u64,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub game_version: Option<String>,
    #[serde(default)]
    pub unclean: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSession {
    pub id: String,
    pub start: i64,
    #[serde(default)]
    pub last_seen: i64,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub game_version: Option<String>,
    #[serde(default)]
    pub game_dir: PathBuf,
    #[serde(default)]
    pub prefix: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub total_secs: u64,
    pub today_secs: u64,
    pub week_secs: u64,
    pub month_secs: u64,
    pub streak_days: u32,
    pub launches: u64,
    pub average_secs: u64,
    pub longest_secs: u64,
    pub recent: Vec<Session>,
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub fn stats_dir() -> PathBuf {
    data_home().join("ww-launcher").join("stats")
}

pub fn sessions_path() -> PathBuf {
    stats_dir().join("sessions.jsonl")
}

pub fn active_path() -> PathBuf {
    stats_dir().join("active.json")
}

fn ensure_dir() -> Result<(), String> {
    fs::create_dir_all(stats_dir()).map_err(|error| format!("无法创建统计目录：{error}"))
}

fn with_stats_lock<T>(f: impl FnOnce() -> T) -> T {
    let _lock = ensure_dir()
        .ok()
        .and_then(|_| FileLock::acquire(&stats_dir().join(".lock")));
    f()
}

fn write_active(active: &ActiveSession) -> Result<(), String> {
    ensure_dir()?;
    let text = serde_json::to_string(active).map_err(|error| format!("无法序列化会话：{error}"))?;
    fsutil::write_atomic(&active_path(), text.as_bytes())
        .map_err(|error| format!("无法更新会话状态：{error}"))
}

pub fn load_active() -> Option<ActiveSession> {
    let text = fs::read_to_string(active_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn append_session(session: &Session) -> Result<(), String> {
    ensure_dir()?;
    let line =
        serde_json::to_string(session).map_err(|error| format!("无法序列化会话记录：{error}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(sessions_path())
        .map_err(|error| format!("无法写入统计记录：{error}"))?;
    file.write_all(line.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .map_err(|error| format!("无法写入统计记录：{error}"))
}

fn claim_active(expected_id: Option<&str>) -> Option<ActiveSession> {
    let active = load_active()?;
    if let Some(expected) = expected_id
        && active.id != expected
    {
        return None;
    }
    let claimed = stats_dir().join(format!(
        "active.claim.{}.{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    if fs::rename(active_path(), &claimed).is_err() {
        return None;
    }
    let text = match fs::read_to_string(&claimed) {
        Ok(text) => text,
        Err(_) => {
            let _ = fs::remove_file(&claimed);
            return None;
        }
    };
    let _ = fs::remove_file(&claimed);
    let claimed_active: ActiveSession = serde_json::from_str(&text).ok()?;
    if let Some(expected) = expected_id
        && claimed_active.id != expected
    {
        return None;
    }
    Some(claimed_active)
}

fn last_trusted(active: &ActiveSession, now: i64) -> i64 {
    let mut end = active.last_seen.max(active.start);
    if let Ok(modified) = fs::metadata(game_log_path()).and_then(|meta| meta.modified())
        && let Ok(since) = modified.duration_since(UNIX_EPOCH)
    {
        end = end.max(since.as_secs() as i64);
    }
    end.clamp(active.start, now.max(active.start))
}

fn close_active(expected_id: Option<&str>, now: i64, unclean: bool) -> Option<Session> {
    let active = claim_active(expected_id)?;
    let end = if unclean {
        last_trusted(&active, now)
    } else {
        now.max(active.start)
    };
    let session = Session {
        start: active.start,
        end,
        duration_secs: (end - active.start).max(0) as u64,
        tier: active.tier,
        game_version: active.game_version,
        unclean,
    };
    let _ = append_session(&session);
    Some(session)
}

fn recover_stale_unlocked(now: i64) -> Option<Session> {
    let active = load_active()?;
    if !active.game_dir.as_os_str().is_empty()
        && !active.prefix.as_os_str().is_empty()
        && !collect_game_pids(&active.game_dir, &active.prefix).is_empty()
    {
        return None;
    }
    close_active(None, now, true)
}

pub fn start_session(
    tier: Option<&str>,
    game_version: Option<&str>,
    game_dir: &Path,
    prefix: &Path,
    now: i64,
) -> Option<String> {
    with_stats_lock(|| {
        let _ = recover_stale_unlocked(now);
        if load_active().is_some() {
            close_active(None, now, true);
        }
        let id = format!(
            "{}-{}-{}",
            std::process::id(),
            now,
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        let active = ActiveSession {
            id: id.clone(),
            start: now,
            last_seen: now,
            tier: tier.map(ToString::to_string),
            game_version: game_version.map(ToString::to_string),
            game_dir: game_dir.to_path_buf(),
            prefix: prefix.to_path_buf(),
        };
        write_active(&active).ok()?;
        Some(id)
    })
}

pub fn finish_session_clean(now: i64) -> bool {
    with_stats_lock(|| close_active(None, now, false).is_some())
}

pub fn finish_session_if_current(id: &str, now: i64) -> bool {
    with_stats_lock(|| close_active(Some(id), now, false).is_some())
}

pub fn recover_stale(now: i64) -> Option<Session> {
    with_stats_lock(|| recover_stale_unlocked(now))
}

pub fn heartbeat(now: i64) {
    with_stats_lock(|| {
        let Some(mut active) = load_active() else {
            return;
        };
        if now.saturating_sub(active.last_seen) < 10 {
            return;
        }
        active.last_seen = now;
        let _ = write_active(&active);
    });
}

pub fn current_active_id() -> Option<String> {
    load_active().map(|active| active.id)
}

pub fn parse_sessions_text(text: &str) -> Vec<Session> {
    let mut sessions = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(session) = serde_json::from_str::<Session>(line) else {
            continue;
        };
        let key = (
            session.start,
            session.end,
            session.duration_secs,
            session.tier.clone(),
            session.game_version.clone(),
            session.unclean,
        );
        if seen.insert(key) {
            sessions.push(session);
        }
    }
    sessions
}

pub fn load_sessions() -> Vec<Session> {
    let text = fs::read_to_string(sessions_path()).unwrap_or_default();
    parse_sessions_text(&text)
}

pub trait TimeZone {
    fn local_date(&self, epoch: i64) -> (i64, u32, u32);
    fn day_start(&self, epoch: i64) -> i64;
    fn week_start(&self, epoch: i64) -> i64;
    fn month_start(&self, epoch: i64) -> i64;
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month = month as i64;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
pub struct FixedOffset(pub i64);

#[cfg(test)]
impl TimeZone for FixedOffset {
    fn local_date(&self, epoch: i64) -> (i64, u32, u32) {
        let days = (epoch + self.0).div_euclid(86400);
        civil_from_days(days)
    }

    fn day_start(&self, epoch: i64) -> i64 {
        let days = (epoch + self.0).div_euclid(86400);
        days * 86400 - self.0
    }

    fn week_start(&self, epoch: i64) -> i64 {
        let days = (epoch + self.0).div_euclid(86400);
        let weekday = (days + 3).rem_euclid(7);
        (days - weekday) * 86400 - self.0
    }

    fn month_start(&self, epoch: i64) -> i64 {
        let (year, month, _) = self.local_date(epoch);
        days_from_civil(year, month, 1) * 86400 - self.0
    }
}

#[cfg(unix)]
#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const c_char,
}

#[cfg(unix)]
unsafe extern "C" {
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    fn mktime(tm: *mut Tm) -> i64;
}

#[cfg(unix)]
fn empty_tm() -> Tm {
    Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    }
}

#[cfg(unix)]
fn local_tm(epoch: i64) -> Option<Tm> {
    let mut tm = empty_tm();
    let result = unsafe { localtime_r(&epoch, &mut tm) };
    if result.is_null() { None } else { Some(tm) }
}

#[cfg(unix)]
fn normalize_tm(mut tm: Tm) -> Option<i64> {
    tm.tm_sec = 0;
    tm.tm_min = 0;
    tm.tm_hour = 0;
    tm.tm_isdst = -1;
    let value = unsafe { mktime(&mut tm) };
    if value < 0 { None } else { Some(value) }
}

pub struct SystemTimeZone;

#[cfg(unix)]
impl TimeZone for SystemTimeZone {
    fn local_date(&self, epoch: i64) -> (i64, u32, u32) {
        match local_tm(epoch) {
            Some(tm) => (
                tm.tm_year as i64 + 1900,
                (tm.tm_mon + 1) as u32,
                tm.tm_mday as u32,
            ),
            None => civil_from_days(epoch.div_euclid(86400)),
        }
    }

    fn day_start(&self, epoch: i64) -> i64 {
        local_tm(epoch)
            .and_then(normalize_tm)
            .unwrap_or_else(|| epoch - epoch.rem_euclid(86400))
    }

    fn week_start(&self, epoch: i64) -> i64 {
        let Some(mut tm) = local_tm(epoch) else {
            return epoch - epoch.rem_euclid(86400);
        };
        let days_since_monday = (tm.tm_wday + 6).rem_euclid(7);
        tm.tm_mday -= days_since_monday;
        normalize_tm(tm).unwrap_or_else(|| epoch - epoch.rem_euclid(86400))
    }

    fn month_start(&self, epoch: i64) -> i64 {
        let Some(mut tm) = local_tm(epoch) else {
            return epoch - epoch.rem_euclid(86400);
        };
        tm.tm_mday = 1;
        normalize_tm(tm).unwrap_or_else(|| epoch - epoch.rem_euclid(86400))
    }
}

#[cfg(target_os = "windows")]
fn local_offset_seconds(epoch: i64) -> i64 {
    time::OffsetDateTime::from_unix_timestamp(epoch)
        .ok()
        .and_then(|utc| time::UtcOffset::local_offset_at(utc).ok())
        .map(|offset| offset.whole_seconds() as i64)
        .unwrap_or(0)
}

#[cfg(any(target_os = "windows", test))]
fn boundary_epoch_with(day_index: i64, reference: i64, offset_at: impl Fn(i64) -> i64) -> i64 {
    let mut boundary = day_index * 86400 - offset_at(reference);
    for _ in 0..4 {
        let next = day_index * 86400 - offset_at(boundary);
        if next == boundary {
            return boundary;
        }
        boundary = next;
    }
    boundary
}

#[cfg(target_os = "windows")]
fn boundary_epoch(day_index: i64, reference: i64) -> i64 {
    boundary_epoch_with(day_index, reference, local_offset_seconds)
}

#[cfg(target_os = "windows")]
impl TimeZone for SystemTimeZone {
    fn local_date(&self, epoch: i64) -> (i64, u32, u32) {
        let days = (epoch + local_offset_seconds(epoch)).div_euclid(86400);
        civil_from_days(days)
    }

    fn day_start(&self, epoch: i64) -> i64 {
        let days = (epoch + local_offset_seconds(epoch)).div_euclid(86400);
        boundary_epoch(days, epoch)
    }

    fn week_start(&self, epoch: i64) -> i64 {
        let days = (epoch + local_offset_seconds(epoch)).div_euclid(86400);
        let weekday = (days + 3).rem_euclid(7);
        boundary_epoch(days - weekday, epoch)
    }

    fn month_start(&self, epoch: i64) -> i64 {
        let days = (epoch + local_offset_seconds(epoch)).div_euclid(86400);
        let (year, month, _) = civil_from_days(days);
        boundary_epoch(days_from_civil(year, month, 1), epoch)
    }
}

pub fn summarize(sessions: &[Session], now: i64, tz: &dyn TimeZone) -> Summary {
    let day_start = tz.day_start(now);
    let week_start = tz.week_start(now);
    let month_start = tz.month_start(now);
    let mut summary = Summary {
        launches: sessions.len() as u64,
        ..Summary::default()
    };
    let mut played_days = HashSet::new();
    for session in sessions {
        summary.total_secs = summary.total_secs.saturating_add(session.duration_secs);
        summary.longest_secs = summary.longest_secs.max(session.duration_secs);
        if session.start >= day_start && session.start <= now {
            summary.today_secs = summary.today_secs.saturating_add(session.duration_secs);
        }
        if session.start >= week_start && session.start <= now {
            summary.week_secs = summary.week_secs.saturating_add(session.duration_secs);
        }
        if session.start >= month_start && session.start <= now {
            summary.month_secs = summary.month_secs.saturating_add(session.duration_secs);
        }
        let (year, month, day) = tz.local_date(session.start);
        played_days.insert(days_from_civil(year, month, day));
    }
    if summary.launches > 0 {
        summary.average_secs = summary.total_secs / summary.launches;
    }
    let (year, month, day) = tz.local_date(now);
    let mut cursor = days_from_civil(year, month, day);
    if !played_days.contains(&cursor) {
        cursor -= 1;
    }
    while played_days.contains(&cursor) {
        summary.streak_days += 1;
        cursor -= 1;
    }
    let mut recent = sessions.to_vec();
    recent.sort_by(|left, right| {
        right
            .start
            .cmp(&left.start)
            .then_with(|| right.end.cmp(&left.end))
    });
    recent.truncate(10);
    summary.recent = recent;
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    fn epoch(year: i64, month: u32, day: u32, hour: i64, minute: i64, offset: i64) -> i64 {
        days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 - offset
    }

    fn session(start: i64, duration: u64, tier: &str, unclean: bool) -> Session {
        Session {
            start,
            end: start + duration as i64,
            duration_secs: duration,
            tier: Some(tier.into()),
            game_version: Some("4.0.0".into()),
            unclean,
        }
    }

    #[test]
    fn day_boundary_uses_offset_at_boundary_across_dst() {
        let spring_day = days_from_civil(2025, 3, 9);
        let spring_reference = spring_day * 86400 + 12 * 3600;
        let spring_transition = spring_day * 86400 + 7 * 3600;
        let spring_offset = |epoch: i64| {
            if epoch >= spring_transition {
                -4 * 3600
            } else {
                -5 * 3600
            }
        };
        assert_eq!(
            boundary_epoch_with(spring_day, spring_reference, spring_offset),
            spring_day * 86400 + 5 * 3600
        );

        let fall_day = days_from_civil(2025, 11, 2);
        let fall_reference = fall_day * 86400 + 12 * 3600;
        let fall_transition = fall_day * 86400 + 6 * 3600;
        let fall_offset = |epoch: i64| {
            if epoch >= fall_transition {
                -5 * 3600
            } else {
                -4 * 3600
            }
        };
        assert_eq!(
            boundary_epoch_with(fall_day, fall_reference, fall_offset),
            fall_day * 86400 + 4 * 3600
        );
    }

    #[test]
    fn civil_day_roundtrip() {
        for days in [-1000, 0, 1, 18438, 25000] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn summarizes_local_buckets_and_streak() {
        let offset = 8 * 3600;
        let tz = FixedOffset(offset);
        let now = epoch(2025, 6, 18, 12, 0, offset);
        let sessions = vec![
            session(epoch(2025, 6, 18, 10, 0, offset), 3600, "hd", false),
            session(epoch(2025, 6, 17, 20, 0, offset), 5400, "sd", false),
            session(epoch(2025, 6, 16, 9, 0, offset), 1800, "uhd", true),
            session(epoch(2025, 5, 20, 9, 0, offset), 7200, "hd", false),
        ];
        let summary = summarize(&sessions, now, &tz);
        assert_eq!(summary.total_secs, 18000);
        assert_eq!(summary.today_secs, 3600);
        assert_eq!(summary.week_secs, 10800);
        assert_eq!(summary.month_secs, 10800);
        assert_eq!(summary.launches, 4);
        assert_eq!(summary.average_secs, 4500);
        assert_eq!(summary.longest_secs, 7200);
        assert_eq!(summary.streak_days, 3);
        assert_eq!(summary.recent.len(), 4);
        assert_eq!(summary.recent[0].start, epoch(2025, 6, 18, 10, 0, offset));
        assert!(summary.recent[2].unclean);
    }

    #[test]
    fn local_day_boundaries_shift_with_timezone() {
        let offset = 8 * 3600;
        let tz = FixedOffset(offset);
        let now = epoch(2025, 6, 18, 12, 0, offset);
        // UTC 2025-06-17 15:30 是本地 6 月 17 日 23:30；UTC 23:30 是本地 6 月 18 日 07:30。
        let sessions = vec![
            session(epoch(2025, 6, 17, 15, 30, 0), 100, "hd", false),
            session(epoch(2025, 6, 17, 23, 30, 0), 200, "hd", false),
        ];
        let summary = summarize(&sessions, now, &tz);
        assert_eq!(summary.today_secs, 200);
        assert_eq!(summary.week_secs, 300);
        assert_eq!(summary.month_secs, 300);
        assert_eq!(summary.streak_days, 2);
    }

    #[test]
    fn week_and_month_boundaries_use_local_midnight() {
        let offset = 8 * 3600;
        let tz = FixedOffset(offset);
        let now = epoch(2025, 7, 1, 8, 0, offset);
        let sessions = vec![
            session(epoch(2025, 6, 30, 23, 0, offset), 60, "hd", false),
            session(epoch(2025, 6, 1, 10, 0, offset), 600, "hd", false),
        ];
        let summary = summarize(&sessions, now, &tz);
        assert_eq!(summary.today_secs, 0);
        assert_eq!(summary.week_secs, 60);
        assert_eq!(summary.month_secs, 0);
        assert_eq!(summary.streak_days, 1);
    }

    #[test]
    fn streak_accepts_yesterday_when_today_unplayed() {
        let offset = 8 * 3600;
        let tz = FixedOffset(offset);
        let now = epoch(2025, 6, 18, 12, 0, offset);
        let sessions = vec![
            session(epoch(2025, 6, 17, 10, 0, offset), 60, "hd", false),
            session(epoch(2025, 6, 16, 10, 0, offset), 60, "hd", false),
        ];
        assert_eq!(summarize(&sessions, now, &tz).streak_days, 2);
    }

    #[test]
    fn streak_breaks_on_gap() {
        let offset = 0;
        let tz = FixedOffset(offset);
        let now = epoch(2025, 6, 18, 12, 0, offset);
        let sessions = vec![
            session(epoch(2025, 6, 18, 10, 0, offset), 60, "hd", false),
            session(epoch(2025, 6, 16, 10, 0, offset), 60, "hd", false),
        ];
        assert_eq!(summarize(&sessions, now, &tz).streak_days, 1);
    }

    #[test]
    fn recent_limits_to_ten_latest_sessions() {
        let now = epoch(2025, 6, 18, 12, 0, 0);
        let tz = FixedOffset(0);
        let sessions: Vec<Session> = (0..15)
            .map(|index| session(epoch(2025, 6, 18, 1, index, 0), 10, "hd", false))
            .collect();
        let summary = summarize(&sessions, now, &tz);
        assert_eq!(summary.recent.len(), 10);
        assert_eq!(summary.recent[0].start, epoch(2025, 6, 18, 1, 14, 0));
        assert_eq!(summary.recent[9].start, epoch(2025, 6, 18, 1, 5, 0));
    }

    #[test]
    fn parses_jsonl_tolerating_bad_lines_and_duplicates() {
        let good = r#"{"start":100,"end":160,"duration_secs":60,"tier":"hd","game_version":"4.0.0","unclean":false}"#;
        let dup = r#"{"start":100,"end":160,"duration_secs":60,"tier":"hd","game_version":"4.0.0","unclean":false}"#;
        let other = r#"{"start":200,"end":260,"duration_secs":60,"unclean":true}"#;
        let text = format!("{good}\nnot json\n{{\"start\":1}}\n\n{dup}\n{other}\n");
        let parsed = parse_sessions_text(&text);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].start, 100);
        assert!(!parsed[0].unclean);
        assert_eq!(parsed[1].start, 200);
        assert!(parsed[1].unclean);
        assert_eq!(parsed[1].tier, None);
    }
}
