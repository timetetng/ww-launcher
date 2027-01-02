#![allow(dead_code)]
//! 战绩页面图片资源缓存：角色头像、海墟信物、深塔层背景与每日组件图标。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ww_launcher::kurobbs::battle::{MatrixReport, RoleData, SlashReport, TowerReport};
use ww_launcher::kurobbs::config::{
    load_data_snapshot, load_snapshot, snapshot_file, snapshot_path, unix_now,
};
use ww_launcher::kurobbs::model::DailyData;

use crate::app::UiMessage;

const ROLE_FALLBACK_HOSTS: [&str; 3] =
    ["ww1.loping151.top", "ww2.loping151.top", "ww3.loping151.cn"];
const ROLE_AVATAR_PATH: &str = "/XutheringWavesUID/resource/avatar";
const ICON_MANIFEST_VERSION: u32 = 1;
const ICON_MANIFEST_FILE: &str = "manifest.json";
const BUILTIN_ICONS: [(&str, &[u8]); 6] = [
    ("rank-3.png", include_bytes!("../assets/matrix/rank-3.png")),
    ("rank-4.png", include_bytes!("../assets/matrix/rank-4.png")),
    ("rank-6.png", include_bytes!("../assets/matrix/rank-6.png")),
    (
        "score_s.png",
        include_bytes!("../assets/matrix/score_s.png"),
    ),
    (
        "score_ss.png",
        include_bytes!("../assets/matrix/score_ss.png"),
    ),
    (
        "score_sss.png",
        include_bytes!("../assets/matrix/score_sss.png"),
    ),
];
pub const ICON_REFRESH_SECS: i64 = 30 * 24 * 60 * 60;
pub const ICON_RETRY_BACKOFF_SECS: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct IconManifest {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    entries: BTreeMap<String, IconManifestEntry>,
    #[serde(default)]
    failures: BTreeMap<String, IconFailure>,
}

impl Default for IconManifest {
    fn default() -> Self {
        Self {
            version: ICON_MANIFEST_VERSION,
            entries: BTreeMap::new(),
            failures: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct IconManifestEntry {
    url: String,
    size: u64,
    fetched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct IconFailure {
    url: String,
    failed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconRequest {
    pub filename: String,
    pub urls: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconSyncOutcome {
    pub ready: Vec<String>,
    pub missing: Vec<String>,
    pub failed: Vec<String>,
    pub skipped: usize,
    pub manifest_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconPruneOutcome {
    pub removed: Vec<String>,
    pub kept: usize,
    pub manifest_error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct IconSources<'a> {
    pub daily: Option<&'a DailyData>,
    pub tower: Option<&'a TowerReport>,
    pub slash: Option<&'a SlashReport>,
    pub matrix: Option<&'a MatrixReport>,
    pub role: Option<&'a RoleData>,
}

pub fn manifest_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join(ICON_MANIFEST_FILE)
}

fn load_icon_manifest(cache_dir: &Path) -> IconManifest {
    let text = match fs::read_to_string(manifest_path(cache_dir)) {
        Ok(text) => text,
        Err(_) => return IconManifest::default(),
    };
    let mut manifest: IconManifest = serde_json::from_str(&text).unwrap_or_default();
    manifest.version = ICON_MANIFEST_VERSION;
    manifest
}

fn save_icon_manifest(cache_dir: &Path, manifest: &IconManifest) -> Result<(), String> {
    fs::create_dir_all(cache_dir)
        .map_err(|error| format!("无法创建图标缓存目录 {}：{error}", cache_dir.display()))?;
    let path = manifest_path(cache_dir);
    let part = cache_dir.join(format!("{ICON_MANIFEST_FILE}.part"));
    let text = serde_json::to_string_pretty(manifest)
        .map_err(|error| format!("无法序列化图标清单：{error}"))?;
    fs::write(&part, text)
        .map_err(|error| format!("无法写入图标清单 {}：{error}", part.display()))?;
    fs::rename(&part, &path)
        .map_err(|error| format!("无法更新图标清单 {}：{error}", path.display()))?;
    Ok(())
}

fn is_safe_cache_filename(filename: &str) -> bool {
    !filename.is_empty()
        && filename != "."
        && filename != ".."
        && !filename.contains('/')
        && !filename.contains('\\')
}

fn request_primary_url(request: &IconRequest) -> Option<&str> {
    request
        .urls
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .find(|url| !url.is_empty())
}

fn cache_file_matches(cache_dir: &Path, filename: &str, entry: &IconManifestEntry) -> bool {
    if !is_safe_cache_filename(filename) {
        return false;
    }
    match fs::metadata(cache_dir.join(filename)) {
        Ok(meta) => meta.is_file() && meta.len() == entry.size,
        Err(_) => false,
    }
}

fn manifest_entry_is_fresh(
    cache_dir: &Path,
    filename: &str,
    entry: &IconManifestEntry,
    primary_url: &str,
    now: i64,
) -> bool {
    entry.url == primary_url
        && now.saturating_sub(entry.fetched_at) < ICON_REFRESH_SECS
        && cache_file_matches(cache_dir, filename, entry)
}

fn failure_is_active(failure: &IconFailure, primary_url: &str, now: i64) -> bool {
    failure.url == primary_url && now.saturating_sub(failure.failed_at) < ICON_RETRY_BACKOFF_SECS
}

fn needs_icon_update(
    cache_dir: &Path,
    request: &IconRequest,
    manifest: &IconManifest,
    now: i64,
) -> bool {
    let Some(primary_url) = request_primary_url(request) else {
        return true;
    };
    if let Some(entry) = manifest.entries.get(&request.filename)
        && manifest_entry_is_fresh(cache_dir, &request.filename, entry, primary_url, now)
    {
        return false;
    }
    if let Some(failure) = manifest.failures.get(&request.filename)
        && failure_is_active(failure, primary_url, now)
    {
        return false;
    }
    true
}

fn pending_icon_requests_at(
    cache_dir: &Path,
    requests: &[IconRequest],
    manifest: &IconManifest,
    now: i64,
) -> Vec<IconRequest> {
    requests
        .iter()
        .filter(|request| needs_icon_update(cache_dir, request, manifest, now))
        .cloned()
        .collect()
}

pub fn cache_dir() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        });
    data_home.join("ww-launcher").join("cache").join("icons")
}

pub fn matrix_rank_icon(rank: i64) -> Option<&'static str> {
    match rank {
        6 => Some("rank-6.png"),
        4 => Some("rank-4.png"),
        3 => Some("rank-3.png"),
        _ => None,
    }
}

pub fn matrix_score_icon(score: i64) -> &'static str {
    if score >= 20_000 {
        "score_sss.png"
    } else if score >= 10_000 {
        "score_ss.png"
    } else {
        "score_s.png"
    }
}

fn materialize_builtin_icons_in(cache_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(cache_dir)
        .map_err(|error| format!("无法创建图标缓存目录 {}：{error}", cache_dir.display()))?;
    for (filename, bytes) in BUILTIN_ICONS {
        let path = cache_dir.join(filename);
        if let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
            && meta.len() == bytes.len() as u64
        {
            continue;
        }
        let part = cache_dir.join(format!("{filename}.part"));
        fs::write(&part, bytes)
            .map_err(|error| format!("无法写入内置图标 {}：{error}", part.display()))?;
        fs::rename(&part, &path)
            .map_err(|error| format!("无法更新内置图标 {}：{error}", path.display()))?;
    }
    Ok(())
}

pub fn materialize_builtin_icons() {
    let _ = materialize_builtin_icons_in(&cache_dir());
}

pub fn role_icon_filename(role_id: i64) -> String {
    format!("role_{role_id}.png")
}

pub fn role_icon_path(role_id: i64) -> PathBuf {
    cache_dir().join(role_icon_filename(role_id))
}

pub fn role_fallback_urls(role_id: i64) -> Vec<String> {
    ROLE_FALLBACK_HOSTS
        .iter()
        .map(|host| format!("https://{host}{ROLE_AVATAR_PATH}/role_head_{role_id}.png"))
        .collect()
}

fn url_basename(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let without_scheme = without_query
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(without_query);
    let (_, path) = without_scheme.split_once('/')?;
    let path = path.trim_end_matches('/');
    if path.is_empty() {
        return None;
    }
    let raw = path.rsplit('/').next()?;
    let decoded = percent_decode(raw);
    let name = decoded.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return None;
    }
    Some(name.to_string())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
        {
            output.push((high << 4) | low);
            index += 3;
            continue;
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn prefixed_icon_filename(url: &str, prefix: &str) -> Option<String> {
    let base = url_basename(url)?;
    let stem = base.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(&base);
    if stem.is_empty() {
        return None;
    }
    if stem.starts_with(prefix) {
        Some(format!("{stem}.png"))
    } else {
        Some(format!("{prefix}{stem}.png"))
    }
}

pub fn buff_icon_filename(url: &str) -> Option<String> {
    prefixed_icon_filename(url, "buff_")
}

pub fn floor_icon_filename(url: &str) -> Option<String> {
    prefixed_icon_filename(url, "floor_")
}

pub fn widget_icon_filename(url: &str) -> Option<String> {
    url_basename(url)
}

fn insert_request(requests: &mut BTreeMap<String, IconRequest>, request: Option<IconRequest>) {
    if let Some(request) = request
        && !request.urls.is_empty()
    {
        requests.entry(request.filename.clone()).or_insert(request);
    }
}

fn push_url_request(
    requests: &mut BTreeMap<String, IconRequest>,
    filename: Option<String>,
    url: &str,
) {
    if let Some(filename) = filename {
        insert_request(
            requests,
            Some(IconRequest {
                filename,
                urls: vec![url.trim().to_string()],
            }),
        );
    }
}

fn push_widget(requests: &mut BTreeMap<String, IconRequest>, url: Option<&str>) {
    let Some(url) = url.map(str::trim).filter(|url| !url.is_empty()) else {
        return;
    };
    push_url_request(requests, widget_icon_filename(url), url);
}

fn record_role_icon(role_urls: &mut BTreeMap<i64, String>, role_id: i64, icon_url: Option<&str>) {
    let clean = icon_url.map(str::trim).filter(|url| !url.is_empty());
    let slot = role_urls.entry(role_id).or_default();
    if slot.is_empty()
        && let Some(url) = clean
    {
        *slot = url.to_string();
    }
}

pub fn collect_icon_requests(sources: &IconSources<'_>) -> Vec<IconRequest> {
    let mut requests: BTreeMap<String, IconRequest> = BTreeMap::new();
    let mut role_urls: BTreeMap<i64, String> = BTreeMap::new();

    if let Some(role) = sources.role {
        for item in &role.role_list {
            record_role_icon(&mut role_urls, item.role_id, item.role_icon_url.as_deref());
        }
    }
    if let Some(tower) = sources.tower
        && let Some(list) = &tower.difficulty_list
    {
        for difficulty in list {
            for area in &difficulty.tower_area_list {
                if let Some(floors) = &area.floor_list {
                    for floor in floors {
                        push_url_request(
                            &mut requests,
                            floor_icon_filename(&floor.pic_url),
                            &floor.pic_url,
                        );
                        if let Some(roles) = &floor.role_list {
                            for role in roles {
                                record_role_icon(
                                    &mut role_urls,
                                    role.role_id,
                                    role.icon_url.as_deref(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(slash) = sources.slash {
        for difficulty in &slash.difficulty_list {
            for challenge in &difficulty.challenge_list {
                for half in &challenge.half_list {
                    push_url_request(
                        &mut requests,
                        buff_icon_filename(&half.buff_icon),
                        &half.buff_icon,
                    );
                    for role in &half.role_list {
                        record_role_icon(&mut role_urls, role.role_id, Some(&role.icon_url));
                    }
                }
            }
        }
    }
    if let Some(matrix) = sources.matrix {
        for mode in &matrix.mode_details {
            for team in &mode.teams {
                for buff in &team.buffs {
                    push_url_request(
                        &mut requests,
                        buff_icon_filename(&buff.buff_icon),
                        &buff.buff_icon,
                    );
                }
                for role in &team.role_list {
                    record_role_icon(&mut role_urls, role.role_id, Some(&role.icon_url));
                }
            }
        }
    }

    for (role_id, payload_url) in role_urls {
        let mut urls = Vec::new();
        if !payload_url.is_empty() {
            urls.push(payload_url);
        }
        urls.extend(role_fallback_urls(role_id));
        insert_request(
            &mut requests,
            Some(IconRequest {
                filename: role_icon_filename(role_id),
                urls,
            }),
        );
    }

    if let Some(daily) = sources.daily {
        push_widget(&mut requests, Some(&daily.energy_data.img));
        push_widget(&mut requests, Some(&daily.liveness_data.img));
        push_widget(
            &mut requests,
            daily
                .store_energy_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .tower_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .slash_tower_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .weekly_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .weekly_rouge_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .new_tower_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        push_widget(
            &mut requests,
            daily
                .weekly_frame_data
                .as_ref()
                .and_then(|data| data.img.as_deref()),
        );
        if let Some(activity) = &daily.activity_data {
            push_widget(&mut requests, activity.bg_img.as_deref());
            push_widget(&mut requests, activity.ios_img.as_deref());
            for reward in &activity.core_rewards {
                push_widget(&mut requests, reward.img.as_deref());
            }
        }
    }

    requests.into_values().collect()
}

pub fn collect_account_icon_requests(role_id: &str) -> Vec<IconRequest> {
    let daily = load_snapshot(&snapshot_path(role_id)).ok().flatten();
    let tower = load_data_snapshot::<TowerReport>(&snapshot_file(role_id, "tower"))
        .ok()
        .flatten();
    let slash = load_data_snapshot::<SlashReport>(&snapshot_file(role_id, "slash"))
        .ok()
        .flatten();
    let matrix = load_data_snapshot::<MatrixReport>(&snapshot_file(role_id, "matrix"))
        .ok()
        .flatten();
    let role = load_data_snapshot::<RoleData>(&snapshot_file(role_id, "role"))
        .ok()
        .flatten();
    let sources = IconSources {
        daily: daily.as_ref().map(|snapshot| &snapshot.data),
        tower: tower.as_ref().map(|snapshot| &snapshot.data),
        slash: slash.as_ref().map(|snapshot| &snapshot.data),
        matrix: matrix.as_ref().map(|snapshot| &snapshot.data),
        role: role.as_ref().map(|snapshot| &snapshot.data),
    };
    collect_icon_requests(&sources)
}

pub fn missing_icon_requests(cache_dir: &Path, requests: &[IconRequest]) -> Vec<IconRequest> {
    requests
        .iter()
        .filter(|request| !cache_dir.join(&request.filename).is_file())
        .cloned()
        .collect()
}

fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("ww-launcher")
        .build()
        .map_err(|error| error.to_string())?;
    let response = client.get(url).send().map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.is_empty() {
        return Err("空响应".into());
    }
    Ok(bytes.to_vec())
}

fn sync_icons_with<F>(
    cache_dir: &Path,
    requests: &[IconRequest],
    now: i64,
    mut fetch: F,
) -> IconSyncOutcome
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let mut outcome = IconSyncOutcome::default();
    if requests.is_empty() {
        return outcome;
    }
    if let Err(error) = fs::create_dir_all(cache_dir) {
        outcome.failed = requests
            .iter()
            .map(|request| request.filename.clone())
            .collect();
        outcome.missing = outcome.failed.clone();
        outcome.manifest_error = Some(format!(
            "无法创建图标缓存目录 {}：{error}",
            cache_dir.display()
        ));
        return outcome;
    }
    let mut manifest = load_icon_manifest(cache_dir);
    for request in requests {
        if !needs_icon_update(cache_dir, request, &manifest, now) {
            outcome.skipped += 1;
            continue;
        }
        let Some(primary_url) = request_primary_url(request).map(str::to_string) else {
            outcome.failed.push(request.filename.clone());
            continue;
        };
        if !is_safe_cache_filename(&request.filename) {
            manifest.failures.insert(
                request.filename.clone(),
                IconFailure {
                    url: primary_url,
                    failed_at: now,
                },
            );
            outcome.failed.push(request.filename.clone());
            continue;
        }
        let mut downloaded = None;
        for url in &request.urls {
            let url = url.trim();
            if url.is_empty() {
                continue;
            }
            match fetch(url) {
                Ok(bytes) if !bytes.is_empty() => {
                    downloaded = Some(bytes);
                    break;
                }
                _ => {}
            }
        }
        let target = cache_dir.join(&request.filename);
        let part = cache_dir.join(format!("{}.part", request.filename));
        let saved = if let Some(bytes) = downloaded {
            let size = bytes.len() as u64;
            match fs::write(&part, &bytes).and_then(|_| fs::rename(&part, &target)) {
                Ok(()) => Some(size),
                Err(_) => {
                    let _ = fs::remove_file(&part);
                    None
                }
            }
        } else {
            None
        };
        match saved {
            Some(size) => {
                manifest.entries.insert(
                    request.filename.clone(),
                    IconManifestEntry {
                        url: primary_url,
                        size,
                        fetched_at: now,
                    },
                );
                manifest.failures.remove(&request.filename);
                outcome.ready.push(request.filename.clone());
            }
            None => {
                let _ = fs::remove_file(&part);
                manifest.failures.insert(
                    request.filename.clone(),
                    IconFailure {
                        url: primary_url,
                        failed_at: now,
                    },
                );
                outcome.failed.push(request.filename.clone());
            }
        }
    }
    if let Err(error) = save_icon_manifest(cache_dir, &manifest) {
        outcome.manifest_error = Some(error);
    }
    for request in requests {
        if !cache_dir.join(&request.filename).is_file() {
            outcome.missing.push(request.filename.clone());
        }
    }
    outcome
}

pub fn sync_icons_now(requests: &[IconRequest]) -> IconSyncOutcome {
    sync_icons_with(&cache_dir(), requests, unix_now(), fetch_bytes)
}

fn prune_icons_at(cache_dir: &Path, now: i64) -> IconPruneOutcome {
    let mut manifest = load_icon_manifest(cache_dir);
    let mut outcome = IconPruneOutcome::default();
    let entries = std::mem::take(&mut manifest.entries);
    for (key, entry) in entries {
        let expired = now.saturating_sub(entry.fetched_at) >= ICON_REFRESH_SECS;
        let safe = is_safe_cache_filename(&key);
        let path = cache_dir.join(&key);
        if expired || !safe || !path.is_file() {
            if safe {
                let _ = fs::remove_file(&path);
            }
            outcome.removed.push(key);
        } else {
            manifest.entries.insert(key, entry);
            outcome.kept += 1;
        }
    }
    manifest
        .failures
        .retain(|_, failure| now.saturating_sub(failure.failed_at) < ICON_REFRESH_SECS);
    if let Err(error) = save_icon_manifest(cache_dir, &manifest) {
        outcome.manifest_error = Some(error);
    }
    outcome
}

pub fn prune_icons_now() -> IconPruneOutcome {
    prune_icons_at(&cache_dir(), unix_now())
}

/// 检查需要更新的图标并在线程里下载；返回待更新的文件名列表，完成后回调 outcome。
pub fn ensure_icons<F>(requests: Vec<IconRequest>, on_done: F) -> Vec<String>
where
    F: FnOnce(IconSyncOutcome) + Send + 'static,
{
    ensure_icons_in(&cache_dir(), requests, on_done)
}

pub fn ensure_icons_in<F>(cache_dir: &Path, requests: Vec<IconRequest>, on_done: F) -> Vec<String>
where
    F: FnOnce(IconSyncOutcome) + Send + 'static,
{
    let now = unix_now();
    let manifest = load_icon_manifest(cache_dir);
    let pending = pending_icon_requests_at(cache_dir, &requests, &manifest, now);
    let pending_names = pending
        .iter()
        .map(|request| request.filename.clone())
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return pending_names;
    }
    let dir = cache_dir.to_path_buf();
    thread::spawn(move || {
        let outcome = sync_icons_with(&dir, &pending, now, fetch_bytes);
        on_done(outcome);
    });
    pending_names
}

/// 供界面调用的钩子：下载完成后发送 UiMessage::IconsSynced。
pub fn ensure_icons_for_ui(requests: Vec<IconRequest>, tx: Sender<UiMessage>) -> Vec<String> {
    ensure_icons(requests, move |outcome| {
        let _ = tx.send(UiMessage::IconsSynced(outcome));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::BTreeSet;

    fn icon_request(filename: &str, url: &str) -> IconRequest {
        IconRequest {
            filename: filename.into(),
            urls: vec![url.into()],
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ww-launcher-icons-{tag}-{}-{}",
            std::process::id(),
            ww_launcher::kurobbs::config::unix_now()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn matrix_badge_names_follow_rank_and_score() {
        assert_eq!(matrix_rank_icon(6), Some("rank-6.png"));
        assert_eq!(matrix_rank_icon(4), Some("rank-4.png"));
        assert_eq!(matrix_rank_icon(3), Some("rank-3.png"));
        assert_eq!(matrix_rank_icon(5), None);
        assert_eq!(matrix_score_icon(20_000), "score_sss.png");
        assert_eq!(matrix_score_icon(19_999), "score_ss.png");
        assert_eq!(matrix_score_icon(10_000), "score_ss.png");
        assert_eq!(matrix_score_icon(9_999), "score_s.png");
    }

    #[test]
    fn builtin_matrix_icons_are_materialized_and_repaired() {
        let dir = temp_dir("builtin");
        materialize_builtin_icons_in(&dir).unwrap();
        for (filename, bytes) in BUILTIN_ICONS {
            let path = dir.join(filename);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::write(dir.join("rank-6.png"), b"broken").unwrap();
        materialize_builtin_icons_in(&dir).unwrap();
        assert_eq!(
            fs::read(dir.join("rank-6.png")).unwrap(),
            include_bytes!("../assets/matrix/rank-6.png").as_slice()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn icon_filenames_follow_cache_convention() {
        assert_eq!(role_icon_filename(1304), "role_1304.png");
        assert_eq!(
            buff_icon_filename(
                "https://web-static.kurobbs.com/adminConfig/116/buff_icon/1780554477483.png"
            )
            .as_deref(),
            Some("buff_1780554477483.png")
        );
        assert_eq!(
            floor_icon_filename(
                "https://web-static.kurobbs.com/adminConfig/67/tower_difficulty_floor_pic/1766625357777.png"
            )
            .as_deref(),
            Some("floor_1766625357777.png")
        );
        assert_eq!(
            widget_icon_filename("https://example.com/game3/energy.png").as_deref(),
            Some("energy.png")
        );
        assert_eq!(
            widget_icon_filename("https://example.com/%E6%B4%BB%E8%B7%83%E5%BA%A6.png").as_deref(),
            Some("活跃度.png")
        );
        assert_eq!(buff_icon_filename("  "), None);
        assert_eq!(floor_icon_filename("https://example.com/"), None);
    }

    #[test]
    fn role_fallback_chain_is_ordered() {
        let urls = role_fallback_urls(1304);
        assert_eq!(urls.len(), 3);
        assert_eq!(
            urls[0],
            "https://ww1.loping151.top/XutheringWavesUID/resource/avatar/role_head_1304.png"
        );
        assert!(urls[1].contains("ww2.loping151.top"));
        assert!(urls[2].starts_with("https://ww3.loping151.cn/"));
    }

    #[test]
    fn collect_requests_prefers_payload_avatar_then_fallbacks() {
        let daily_raw: serde_json::Value =
            serde_json::from_str(include_str!("kurobbs/fixtures/daily_real.json")).unwrap();
        let daily = ww_launcher::kurobbs::api::parse_daily(&daily_raw["data"]).unwrap();
        let tower_raw: serde_json::Value =
            serde_json::from_str(include_str!("kurobbs/fixtures/tower_detail_real.json")).unwrap();
        let tower = ww_launcher::kurobbs::battle::parse_tower_detail(&tower_raw).unwrap();
        let slash_raw: serde_json::Value =
            serde_json::from_str(include_str!("kurobbs/fixtures/slash_detail_real.json")).unwrap();
        let slash = ww_launcher::kurobbs::battle::parse_slash_detail(&slash_raw).unwrap();
        let matrix_raw: serde_json::Value =
            serde_json::from_str(include_str!("kurobbs/fixtures/matrix_detail_real.json")).unwrap();
        let matrix = ww_launcher::kurobbs::battle::parse_matrix_detail(&matrix_raw).unwrap();
        let role_raw: serde_json::Value =
            serde_json::from_str(include_str!("kurobbs/fixtures/role_data_real.json")).unwrap();
        let role = ww_launcher::kurobbs::battle::parse_role_data(&role_raw).unwrap();

        let requests = collect_icon_requests(&IconSources {
            daily: Some(&daily),
            tower: Some(&tower),
            slash: Some(&slash),
            matrix: Some(&matrix),
            role: Some(&role),
        });
        let role_req = requests
            .iter()
            .find(|request| request.filename == "role_1602.png")
            .unwrap();
        assert_eq!(role_req.urls[0], "https://example.invalid/asset");
        assert_eq!(role_req.urls.len(), 4);
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "floor_asset.png")
        );
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "buff_asset.png")
        );
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "energy.png")
        );
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "liveness.png")
        );
        let unique = requests
            .iter()
            .map(|request| request.filename.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(unique.len(), requests.len());
    }

    #[test]
    fn download_writes_part_then_rename_and_falls_back() {
        let dir = temp_dir("download");
        let now = 1_700_000_000;
        let requests = vec![
            IconRequest {
                filename: "role_1304.png".into(),
                urls: vec![
                    "https://bad.example/a".into(),
                    "https://good.example/b".into(),
                ],
            },
            icon_request("buff_1.png", "https://bad.example/c"),
        ];
        let outcome = sync_icons_with(&dir, &requests, now, |url| {
            if url.contains("good") {
                Ok(b"png".to_vec())
            } else {
                Err("boom".into())
            }
        });
        assert_eq!(outcome.ready, vec!["role_1304.png"]);
        assert_eq!(outcome.failed, vec!["buff_1.png"]);
        assert!(outcome.missing.contains(&"buff_1.png".to_string()));
        assert_eq!(outcome.skipped, 0);
        assert!(outcome.manifest_error.is_none());
        assert_eq!(fs::read(dir.join("role_1304.png")).unwrap(), b"png");
        assert!(!dir.join("role_1304.png.part").exists());
        assert!(!dir.join("buff_1.png").exists());
        let manifest = load_icon_manifest(&dir);
        let entry = &manifest.entries["role_1304.png"];
        assert_eq!(entry.url, "https://bad.example/a");
        assert_eq!(entry.size, 3);
        assert_eq!(entry.fetched_at, now);
        assert!(!manifest.entries.contains_key("buff_1.png"));
        assert_eq!(manifest.failures["buff_1.png"].failed_at, now);

        let retries = Cell::new(0);
        let second = sync_icons_with(&dir, &requests, now + 60, |_| {
            retries.set(retries.get() + 1);
            Err("unexpected".into())
        });
        assert_eq!(retries.get(), 0);
        assert!(second.ready.is_empty());
        assert_eq!(second.skipped, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_hit_skips_download_and_expired_entry_refreshes() {
        let dir = temp_dir("manifest-ttl");
        let now = 1_700_000_000;
        let requests = vec![icon_request("role_1.png", "https://example.com/a")];
        let calls = Cell::new(0);
        let first = sync_icons_with(&dir, &requests, now, |_| {
            calls.set(calls.get() + 1);
            Ok(b"one".to_vec())
        });
        assert_eq!(first.ready, vec!["role_1.png"]);
        assert_eq!(calls.get(), 1);
        let manifest = load_icon_manifest(&dir);
        assert_eq!(manifest.version, ICON_MANIFEST_VERSION);
        assert_eq!(manifest.entries["role_1.png"].url, "https://example.com/a");
        assert_eq!(manifest.entries["role_1.png"].size, 3);
        assert_eq!(manifest.entries["role_1.png"].fetched_at, now);

        let hit = sync_icons_with(&dir, &requests, now + ICON_REFRESH_SECS - 1, |_| {
            calls.set(calls.get() + 1);
            Ok(b"two".to_vec())
        });
        assert!(hit.ready.is_empty());
        assert!(hit.failed.is_empty());
        assert_eq!(hit.skipped, 1);
        assert_eq!(calls.get(), 1);
        assert_eq!(fs::read(dir.join("role_1.png")).unwrap(), b"one");

        let refreshed = sync_icons_with(&dir, &requests, now + ICON_REFRESH_SECS, |_| {
            calls.set(calls.get() + 1);
            Ok(b"two".to_vec())
        });
        assert_eq!(refreshed.ready, vec!["role_1.png"]);
        assert_eq!(calls.get(), 2);
        assert_eq!(fs::read(dir.join("role_1.png")).unwrap(), b"two");
        let manifest = load_icon_manifest(&dir);
        assert_eq!(
            manifest.entries["role_1.png"].fetched_at,
            now + ICON_REFRESH_SECS
        );
        assert_eq!(manifest.entries["role_1.png"].size, 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_url_change_redownloads_same_key() {
        let dir = temp_dir("manifest-url");
        let now = 1_700_000_000;
        let first = icon_request("buff_1.png", "https://example.com/old.png");
        sync_icons_with(&dir, &[first], now, |_| Ok(b"old".to_vec()));

        let second = icon_request("buff_1.png", "https://example.com/new.png");
        let outcome = sync_icons_with(&dir, &[second.clone()], now + 1, |_| Ok(b"new".to_vec()));
        assert_eq!(outcome.ready, vec!["buff_1.png"]);
        assert_eq!(fs::read(dir.join("buff_1.png")).unwrap(), b"new");
        let manifest = load_icon_manifest(&dir);
        assert_eq!(
            manifest.entries["buff_1.png"].url,
            "https://example.com/new.png"
        );
        assert_eq!(manifest.entries["buff_1.png"].fetched_at, now + 1);

        let hit = sync_icons_with(&dir, &[second], now + 2, |_| Err("unexpected".into()));
        assert!(hit.ready.is_empty());
        assert!(hit.failed.is_empty());
        assert_eq!(hit.skipped, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_missing_file_is_redownloaded() {
        let dir = temp_dir("manifest-missing");
        let now = 1_700_000_000;
        let requests = vec![icon_request("floor_1.png", "https://example.com/floor.png")];
        let calls = Cell::new(0);
        sync_icons_with(&dir, &requests, now, |_| {
            calls.set(calls.get() + 1);
            Ok(b"floor".to_vec())
        });
        assert_eq!(calls.get(), 1);
        fs::remove_file(dir.join("floor_1.png")).unwrap();
        let outcome = sync_icons_with(&dir, &requests, now + 1, |_| {
            calls.set(calls.get() + 1);
            Ok(b"again".to_vec())
        });
        assert_eq!(outcome.ready, vec!["floor_1.png"]);
        assert_eq!(calls.get(), 2);
        assert_eq!(fs::read(dir.join("floor_1.png")).unwrap(), b"again");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failure_backoff_skips_until_one_day_passes() {
        let dir = temp_dir("manifest-backoff");
        let now = 1_700_000_000;
        let requests = vec![icon_request("role_2.png", "https://example.com/role.png")];
        let calls = Cell::new(0);
        let first = sync_icons_with(&dir, &requests, now, |_| {
            calls.set(calls.get() + 1);
            Err("404".into())
        });
        assert_eq!(first.failed, vec!["role_2.png"]);
        assert_eq!(first.missing, vec!["role_2.png"]);
        assert_eq!(calls.get(), 1);
        let manifest = load_icon_manifest(&dir);
        let failure = &manifest.failures["role_2.png"];
        assert_eq!(failure.url, "https://example.com/role.png");
        assert_eq!(failure.failed_at, now);

        let backed_off =
            sync_icons_with(&dir, &requests, now + ICON_RETRY_BACKOFF_SECS - 1, |_| {
                calls.set(calls.get() + 1);
                Ok(b"ok".to_vec())
            });
        assert_eq!(calls.get(), 1);
        assert_eq!(backed_off.skipped, 1);
        assert!(backed_off.failed.is_empty());
        assert_eq!(backed_off.missing, vec!["role_2.png"]);
        assert!(!dir.join("role_2.png").exists());

        let retried = sync_icons_with(&dir, &requests, now + ICON_RETRY_BACKOFF_SECS, |_| {
            calls.set(calls.get() + 1);
            Ok(b"ok".to_vec())
        });
        assert_eq!(calls.get(), 2);
        assert_eq!(retried.ready, vec!["role_2.png"]);
        assert_eq!(fs::read(dir.join("role_2.png")).unwrap(), b"ok");
        let manifest = load_icon_manifest(&dir);
        assert!(!manifest.failures.contains_key("role_2.png"));
        assert!(manifest.entries.contains_key("role_2.png"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_removes_only_expired_manifest_entries() {
        let dir = temp_dir("manifest-prune");
        let now = 1_700_000_000;
        fs::write(dir.join("fresh.png"), b"fresh").unwrap();
        fs::write(dir.join("old.png"), b"old").unwrap();
        fs::write(dir.join("untracked.png"), b"keep").unwrap();
        let mut manifest = IconManifest::default();
        manifest.entries.insert(
            "fresh.png".into(),
            IconManifestEntry {
                url: "https://example.com/fresh.png".into(),
                size: 5,
                fetched_at: now,
            },
        );
        manifest.entries.insert(
            "old.png".into(),
            IconManifestEntry {
                url: "https://example.com/old.png".into(),
                size: 3,
                fetched_at: now - ICON_REFRESH_SECS,
            },
        );
        manifest.failures.insert(
            "gone.png".into(),
            IconFailure {
                url: "https://example.com/gone.png".into(),
                failed_at: now - ICON_REFRESH_SECS,
            },
        );
        save_icon_manifest(&dir, &manifest).unwrap();

        let outcome = prune_icons_at(&dir, now);
        assert_eq!(outcome.removed, vec!["old.png"]);
        assert_eq!(outcome.kept, 1);
        assert!(outcome.manifest_error.is_none());
        assert!(dir.join("fresh.png").is_file());
        assert!(!dir.join("old.png").exists());
        assert!(dir.join("untracked.png").is_file());
        let manifest = load_icon_manifest(&dir);
        assert!(manifest.entries.contains_key("fresh.png"));
        assert!(!manifest.entries.contains_key("old.png"));
        assert!(manifest.failures.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_icon_requests_skip_cached_files() {
        let dir = temp_dir("missing");
        fs::write(dir.join("role_1304.png"), b"cached").unwrap();
        let requests = vec![
            IconRequest {
                filename: "role_1304.png".into(),
                urls: vec!["https://example.com/a".into()],
            },
            IconRequest {
                filename: "role_1205.png".into(),
                urls: vec!["https://example.com/b".into()],
            },
        ];
        let missing = missing_icon_requests(&dir, &requests);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].filename, "role_1205.png");
        let _ = fs::remove_dir_all(&dir);
    }
}
