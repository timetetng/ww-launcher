#![allow(dead_code)]
//! 战绩页面图片资源缓存：角色头像、海墟信物、深塔层背景与每日组件图标。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ww_launcher::gacha::cache::GachaCache;
use ww_launcher::kurobbs::battle::{MatrixReport, RoleData, SlashReport, TowerReport};
use ww_launcher::kurobbs::config::{
    config_path, load_config, load_data_snapshot, load_snapshot, snapshot_file, snapshot_path,
    unix_now,
};
use ww_launcher::kurobbs::model::DailyData;

use crate::app::UiMessage;

const ROLE_FALLBACK_HOSTS: [&str; 3] =
    ["ww1.loping151.top", "ww2.loping151.top", "ww3.loping151.cn"];
const ROLE_AVATAR_PATH: &str = "/XutheringWavesUID/resource/avatar";
const XWUID_WEAPON_PATH: &str = "/XutheringWavesUID/resource/weapon";
const XWUID_MAP_PATH: &str = "/XutheringWavesUID/resource/map/id2name.json";
const ICON_MANIFEST_VERSION: u32 = 2;
const ICON_DOWNLOAD_WORKERS: usize = 8;
const ICON_MANIFEST_FILE: &str = "manifest.json";
pub const DAILY_SIGN_ICON: &str = "daily-sign.png";
pub const DAILY_PODCAST_ICON: &str = "daily-podcast.png";
pub const BANNER_ABYSS_ICON: &str = "banner-abyss.jpg";
pub const BANNER_SLASH_ICON: &str = "banner-slash.jpg";
pub const BANNER_MATRIX_ICON: &str = "banner-matrix.png";
const BUILTIN_ICONS: [(&str, &[u8]); 11] = [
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
    (
        DAILY_SIGN_ICON,
        include_bytes!("../assets/daily/daily-sign.png"),
    ),
    (
        DAILY_PODCAST_ICON,
        include_bytes!("../assets/daily/daily-podcast.png"),
    ),
    (
        BANNER_ABYSS_ICON,
        include_bytes!("../assets/banners/banner-abyss.jpg"),
    ),
    (
        BANNER_SLASH_ICON,
        include_bytes!("../assets/banners/banner-slash.jpg"),
    ),
    (
        BANNER_MATRIX_ICON,
        include_bytes!("../assets/banners/banner-matrix.png"),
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XwuidIconIds {
    pub roles: Vec<i64>,
    pub weapons: Vec<u64>,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconCacheSummary {
    pub cached: usize,
    pub missing: usize,
    pub failed: usize,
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
    let manifest: IconManifest = serde_json::from_str(&text).unwrap_or_default();
    if manifest.version != ICON_MANIFEST_VERSION {
        return IconManifest::default();
    }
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

pub fn slash_score_icon(rank: &str) -> Option<&'static str> {
    match rank.trim().to_lowercase().as_str() {
        "s" => Some("score_s.png"),
        "ss" => Some("score_ss.png"),
        "sss" => Some("score_sss.png"),
        _ => None,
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

pub fn weapon_icon_filename(weapon_id: u64) -> String {
    format!("weapon_{weapon_id}.png")
}

pub fn weapon_icon_path(weapon_id: u64) -> PathBuf {
    cache_dir().join(weapon_icon_filename(weapon_id))
}

pub fn weapon_fallback_urls(weapon_id: u64) -> Vec<String> {
    ROLE_FALLBACK_HOSTS
        .iter()
        .map(|host| format!("https://{host}{XWUID_WEAPON_PATH}/weapon_{weapon_id}.png"))
        .collect()
}

fn xwuid_map_urls() -> Vec<String> {
    ROLE_FALLBACK_HOSTS
        .iter()
        .map(|host| format!("https://{host}{XWUID_MAP_PATH}"))
        .collect()
}

fn is_role_resource_id(id: u64) -> bool {
    (1000..=1999).contains(&id)
}

fn is_weapon_resource_id(id: u64) -> bool {
    (21_000_000..22_000_000).contains(&id)
}

pub fn parse_xwuid_icon_ids(json: &str) -> Option<XwuidIconIds> {
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).ok()?;
    let mut roles = Vec::new();
    let mut weapons = Vec::new();
    for key in map.keys() {
        let Ok(id) = key.parse::<u64>() else {
            continue;
        };
        if is_role_resource_id(id) {
            roles.push(id as i64);
        } else if is_weapon_resource_id(id) {
            weapons.push(id);
        }
    }
    roles.sort_unstable();
    roles.dedup();
    weapons.sort_unstable();
    weapons.dedup();
    Some(XwuidIconIds { roles, weapons })
}

fn fetch_xwuid_id2name_with<F>(fetch: &F) -> Option<String>
where
    F: Fn(&str) -> Result<Vec<u8>, String>,
{
    for url in xwuid_map_urls() {
        let Ok(bytes) = fetch(&url) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let Some(ids) = parse_xwuid_icon_ids(&text) else {
            continue;
        };
        if !ids.roles.is_empty() || !ids.weapons.is_empty() {
            return Some(text);
        }
    }
    None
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

pub fn collect_gacha_icon_requests_from(cache: &GachaCache) -> Vec<IconRequest> {
    let mut requests: BTreeMap<String, IconRequest> = BTreeMap::new();
    for record in cache.data.values().flatten() {
        let id = record.resource_id;
        if is_role_resource_id(id) {
            let role_id = id as i64;
            let filename = role_icon_filename(role_id);
            if !requests.contains_key(&filename) {
                insert_request(
                    &mut requests,
                    Some(IconRequest {
                        filename,
                        urls: role_fallback_urls(role_id),
                    }),
                );
            }
        } else if is_weapon_resource_id(id) {
            let filename = weapon_icon_filename(id);
            if !requests.contains_key(&filename) {
                insert_request(
                    &mut requests,
                    Some(IconRequest {
                        filename,
                        urls: weapon_fallback_urls(id),
                    }),
                );
            }
        }
    }
    requests.into_values().collect()
}

fn collect_gacha_icon_requests() -> Vec<IconRequest> {
    let path = crate::runtime::data_home()
        .join("ww-launcher")
        .join("gacha")
        .join("gacha_logs.json.gz");
    match ww_launcher::gacha::cache::load_cache(&path) {
        Ok(cache) => collect_gacha_icon_requests_from(&cache),
        Err(_) => Vec::new(),
    }
}

fn collect_local_icon_requests(role_id: Option<&str>) -> Vec<IconRequest> {
    let mut requests = Vec::new();
    if let Some(role_id) = role_id {
        requests.extend(collect_account_icon_requests(role_id));
    }
    requests.extend(collect_gacha_icon_requests());
    requests
}

fn build_full_icon_requests(
    map_json: Option<&str>,
    base: Vec<IconRequest>,
    cached_entries: &BTreeMap<String, IconManifestEntry>,
) -> Vec<IconRequest> {
    let mut requests: BTreeMap<String, IconRequest> = BTreeMap::new();
    for request in base {
        insert_request(&mut requests, Some(request));
    }
    if let Some(ids) = map_json.and_then(parse_xwuid_icon_ids) {
        for role_id in ids.roles {
            let filename = role_icon_filename(role_id);
            if !requests.contains_key(&filename) {
                insert_request(
                    &mut requests,
                    Some(IconRequest {
                        filename,
                        urls: role_fallback_urls(role_id),
                    }),
                );
            }
        }
        for weapon_id in ids.weapons {
            let filename = weapon_icon_filename(weapon_id);
            if !requests.contains_key(&filename) {
                insert_request(
                    &mut requests,
                    Some(IconRequest {
                        filename,
                        urls: weapon_fallback_urls(weapon_id),
                    }),
                );
            }
        }
    }
    for (filename, entry) in cached_entries {
        let url = entry.url.trim();
        if url.is_empty() || requests.contains_key(filename) {
            continue;
        }
        insert_request(
            &mut requests,
            Some(IconRequest {
                filename: filename.clone(),
                urls: vec![url.to_string()],
            }),
        );
    }
    requests.into_values().collect()
}

fn selected_role_id_from_settings(settings_path: &Path) -> Option<String> {
    let config = load_config(&config_path(settings_path)).ok().flatten()?;
    config
        .selected_account()
        .map(|account| account.role_id.to_string())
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

fn download_request_with<F>(request: &IconRequest, fetch: &F) -> Option<Vec<u8>>
where
    F: Fn(&str) -> Result<Vec<u8>, String> + Sync,
{
    if !is_safe_cache_filename(&request.filename) || request_primary_url(request).is_none() {
        return None;
    }
    for url in &request.urls {
        let url = url.trim();
        if url.is_empty() {
            continue;
        }
        match fetch(url) {
            Ok(bytes) if !bytes.is_empty() => return Some(bytes),
            _ => {}
        }
    }
    None
}

fn sync_icons_with_progress<F, P>(
    cache_dir: &Path,
    requests: &[IconRequest],
    now: i64,
    fetch: F,
    mut on_progress: P,
) -> IconSyncOutcome
where
    F: Fn(&str) -> Result<Vec<u8>, String> + Sync,
    P: FnMut(IconProgress),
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
    let mut pending = Vec::new();
    for request in requests {
        if !needs_icon_update(cache_dir, request, &manifest, now) {
            outcome.skipped += 1;
        } else {
            pending.push(request);
        }
    }
    if !pending.is_empty() {
        let total = pending.len();
        on_progress(IconProgress { done: 0, total });
        let (tx, rx) = mpsc::channel();
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            let workers = total.min(ICON_DOWNLOAD_WORKERS).max(1);
            for _ in 0..workers {
                let tx = tx.clone();
                let pending = &pending;
                let next = &next;
                let fetch = &fetch;
                scope.spawn(move || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= pending.len() {
                            break;
                        }
                        let request = pending[index];
                        let downloaded = download_request_with(request, fetch);
                        if tx.send((index, downloaded)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let mut done = 0;
            for (index, downloaded) in rx {
                let request = pending[index];
                let filename = request.filename.clone();
                let Some(primary_url) = request_primary_url(request).map(str::to_string) else {
                    outcome.failed.push(filename);
                    done += 1;
                    on_progress(IconProgress { done, total });
                    continue;
                };
                if !is_safe_cache_filename(&filename) {
                    manifest.failures.insert(
                        filename.clone(),
                        IconFailure {
                            url: primary_url,
                            failed_at: now,
                        },
                    );
                    outcome.failed.push(filename);
                    done += 1;
                    on_progress(IconProgress { done, total });
                    continue;
                }
                let target = cache_dir.join(&filename);
                let part = cache_dir.join(format!("{filename}.part"));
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
                    let _ = fs::remove_file(&part);
                    None
                };
                match saved {
                    Some(size) => {
                        manifest.entries.insert(
                            filename.clone(),
                            IconManifestEntry {
                                url: primary_url,
                                size,
                                fetched_at: now,
                            },
                        );
                        manifest.failures.remove(&filename);
                        outcome.ready.push(filename);
                    }
                    None => {
                        manifest.failures.insert(
                            filename.clone(),
                            IconFailure {
                                url: primary_url,
                                failed_at: now,
                            },
                        );
                        outcome.failed.push(filename);
                    }
                }
                done += 1;
                on_progress(IconProgress { done, total });
            }
        });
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

fn sync_icons_with<F>(
    cache_dir: &Path,
    requests: &[IconRequest],
    now: i64,
    fetch: F,
) -> IconSyncOutcome
where
    F: Fn(&str) -> Result<Vec<u8>, String> + Sync,
{
    sync_icons_with_progress(cache_dir, requests, now, fetch, |_| {})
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

/// 检查需要更新的图标并并发下载；返回待更新的文件名列表，下载时回调进度，完成后回调 outcome。
pub fn ensure_icons<P, F>(requests: Vec<IconRequest>, on_progress: P, on_done: F) -> Vec<String>
where
    P: FnMut(IconProgress) + Send + 'static,
    F: FnOnce(IconSyncOutcome) + Send + 'static,
{
    ensure_icons_in(&cache_dir(), requests, on_progress, on_done)
}

pub fn ensure_icons_in<P, F>(
    cache_dir: &Path,
    requests: Vec<IconRequest>,
    on_progress: P,
    on_done: F,
) -> Vec<String>
where
    P: FnMut(IconProgress) + Send + 'static,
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
        let outcome = sync_icons_with_progress(&dir, &pending, now, fetch_bytes, on_progress);
        on_done(outcome);
    });
    pending_names
}

/// 供界面调用的钩子：下载过程中发送 UiMessage::IconsProgress，完成后发送 UiMessage::IconsSynced。
pub fn ensure_icons_for_ui(requests: Vec<IconRequest>, tx: Sender<UiMessage>) -> Vec<String> {
    let progress_tx = tx.clone();
    ensure_icons(
        requests,
        move |progress| {
            let _ = progress_tx.send(UiMessage::IconsProgress {
                done: progress.done,
                total: progress.total,
            });
        },
        move |outcome| {
            let _ = tx.send(UiMessage::IconsSynced(outcome));
        },
    )
}

/// 校验全部图标（角色、武器、当前快照、抽卡记录与缓存清单），下载缺失或失效项。
pub fn ensure_all_icons() -> IconSyncOutcome {
    ensure_all_icons_with_progress(|_| {})
}

/// 与 ensure_all_icons 相同，并在整备清单与逐个下载阶段回调进度。
pub fn ensure_all_icons_with_progress<P>(on_progress: P) -> IconSyncOutcome
where
    P: FnMut(IconProgress),
{
    let settings = crate::model::settings_path();
    let role_id = selected_role_id_from_settings(&settings);
    ensure_all_icons_for_role_with_progress(role_id.as_deref(), on_progress)
}

pub fn ensure_all_icons_for_role(role_id: Option<&str>) -> IconSyncOutcome {
    ensure_all_icons_for_role_with_progress(role_id, |_| {})
}

pub fn ensure_all_icons_for_role_with_progress<P>(
    role_id: Option<&str>,
    on_progress: P,
) -> IconSyncOutcome
where
    P: FnMut(IconProgress),
{
    let base = collect_local_icon_requests(role_id);
    ensure_all_icons_in_with(&cache_dir(), base, unix_now(), fetch_bytes, on_progress)
}

fn ensure_all_icons_in_with<F, P>(
    cache_dir: &Path,
    base: Vec<IconRequest>,
    now: i64,
    fetch: F,
    mut on_progress: P,
) -> IconSyncOutcome
where
    F: Fn(&str) -> Result<Vec<u8>, String> + Sync,
    P: FnMut(IconProgress),
{
    on_progress(IconProgress { done: 0, total: 0 });
    let _ = materialize_builtin_icons_in(cache_dir);
    let map_json = fetch_xwuid_id2name_with(&fetch);
    let cached_entries = load_icon_manifest(cache_dir).entries;
    let requests = build_full_icon_requests(map_json.as_deref(), base, &cached_entries);
    sync_icons_with_progress(cache_dir, &requests, now, fetch, on_progress)
}

/// 统计本地已知图标的缓存与缺失数量，不发起网络请求。
pub fn icon_cache_summary() -> IconCacheSummary {
    let settings = crate::model::settings_path();
    let role_id = selected_role_id_from_settings(&settings);
    let requests = collect_local_icon_requests(role_id.as_deref());
    icon_cache_summary_in(&cache_dir(), &requests)
}

fn icon_cache_summary_in(cache_dir: &Path, local_requests: &[IconRequest]) -> IconCacheSummary {
    let manifest = load_icon_manifest(cache_dir);
    let mut expected: BTreeSet<String> = BUILTIN_ICONS
        .iter()
        .map(|(filename, _)| (*filename).to_string())
        .collect();
    for request in local_requests {
        expected.insert(request.filename.clone());
    }
    for key in manifest.entries.keys() {
        expected.insert(key.clone());
    }
    for key in manifest.failures.keys() {
        expected.insert(key.clone());
    }
    let mut cached = 0usize;
    let mut missing = 0usize;
    for filename in &expected {
        if !is_safe_cache_filename(filename) {
            missing += 1;
            continue;
        }
        let present = match manifest.entries.get(filename) {
            Some(entry) => cache_file_matches(cache_dir, filename, entry),
            None => fs::metadata(cache_dir.join(filename))
                .is_ok_and(|meta| meta.is_file() && meta.len() > 0),
        };
        if present {
            cached += 1;
        } else {
            missing += 1;
        }
    }
    IconCacheSummary {
        cached,
        missing,
        failed: manifest.failures.len(),
    }
}

/// 供设置页或首次引导调用：在线程里执行全量检查，进度与结果通过 UiMessage 回传。
pub fn ensure_all_icons_for_ui(tx: Sender<UiMessage>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let progress_tx = tx.clone();
        let outcome = ensure_all_icons_with_progress(move |progress| {
            let _ = progress_tx.send(UiMessage::IconsProgress {
                done: progress.done,
                total: progress.total,
            });
        });
        let _ = tx.send(UiMessage::IconsSynced(outcome));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn badge_names_follow_rank_and_grade() {
        assert_eq!(matrix_rank_icon(6), Some("rank-6.png"));
        assert_eq!(matrix_rank_icon(4), Some("rank-4.png"));
        assert_eq!(matrix_rank_icon(3), Some("rank-3.png"));
        assert_eq!(matrix_rank_icon(5), None);
        assert_eq!(slash_score_icon("S"), Some("score_s.png"));
        assert_eq!(slash_score_icon(" ss "), Some("score_ss.png"));
        assert_eq!(slash_score_icon("SSS"), Some("score_sss.png"));
        assert_eq!(slash_score_icon(""), None);
        assert_eq!(slash_score_icon("A"), None);
    }

    #[test]
    fn daily_stamina_icons_are_materialized() {
        let dir = temp_dir("daily-stamina");
        materialize_builtin_icons_in(&dir).unwrap();
        assert!(dir.join(DAILY_SIGN_ICON).is_file());
        assert!(dir.join(DAILY_PODCAST_ICON).is_file());
        let _ = fs::remove_dir_all(&dir);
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

        let retries = AtomicUsize::new(0);
        let second = sync_icons_with(&dir, &requests, now + 60, |_| {
            retries.fetch_add(1, Ordering::Relaxed);
            Err("unexpected".into())
        });
        assert_eq!(retries.load(Ordering::Relaxed), 0);
        assert!(second.ready.is_empty());
        assert_eq!(second.skipped, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_hit_skips_download_and_expired_entry_refreshes() {
        let dir = temp_dir("manifest-ttl");
        let now = 1_700_000_000;
        let requests = vec![icon_request("role_1.png", "https://example.com/a")];
        let calls = AtomicUsize::new(0);
        let first = sync_icons_with(&dir, &requests, now, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"one".to_vec())
        });
        assert_eq!(first.ready, vec!["role_1.png"]);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let manifest = load_icon_manifest(&dir);
        assert_eq!(manifest.version, ICON_MANIFEST_VERSION);
        assert_eq!(manifest.entries["role_1.png"].url, "https://example.com/a");
        assert_eq!(manifest.entries["role_1.png"].size, 3);
        assert_eq!(manifest.entries["role_1.png"].fetched_at, now);

        let hit = sync_icons_with(&dir, &requests, now + ICON_REFRESH_SECS - 1, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"two".to_vec())
        });
        assert!(hit.ready.is_empty());
        assert!(hit.failed.is_empty());
        assert_eq!(hit.skipped, 1);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(fs::read(dir.join("role_1.png")).unwrap(), b"one");

        let refreshed = sync_icons_with(&dir, &requests, now + ICON_REFRESH_SECS, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"two".to_vec())
        });
        assert_eq!(refreshed.ready, vec!["role_1.png"]);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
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
    fn stale_manifest_version_invalidates_cached_entries() {
        let dir = temp_dir("manifest-version");
        let now = 1_700_000_000;
        let old = r#"{"version":1,"entries":{"role_1.png":{"url":"https://example.com/old-lowres.png","size":3,"fetched_at":1700000000}},"failures":{}}"#;
        fs::write(manifest_path(&dir), old).unwrap();
        let manifest = load_icon_manifest(&dir);
        assert_eq!(manifest.version, ICON_MANIFEST_VERSION);
        assert!(manifest.entries.is_empty());
        assert!(manifest.failures.is_empty());

        let requests = vec![icon_request("role_1.png", "https://example.com/hi.png")];
        let outcome = sync_icons_with(&dir, &requests, now, |_| Ok(b"new".to_vec()));
        assert_eq!(outcome.ready, vec!["role_1.png"]);
        assert_eq!(fs::read(dir.join("role_1.png")).unwrap(), b"new");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_missing_file_is_redownloaded() {
        let dir = temp_dir("manifest-missing");
        let now = 1_700_000_000;
        let requests = vec![icon_request("floor_1.png", "https://example.com/floor.png")];
        let calls = AtomicUsize::new(0);
        sync_icons_with(&dir, &requests, now, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"floor".to_vec())
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        fs::remove_file(dir.join("floor_1.png")).unwrap();
        let outcome = sync_icons_with(&dir, &requests, now + 1, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"again".to_vec())
        });
        assert_eq!(outcome.ready, vec!["floor_1.png"]);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(fs::read(dir.join("floor_1.png")).unwrap(), b"again");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failure_backoff_skips_until_one_day_passes() {
        let dir = temp_dir("manifest-backoff");
        let now = 1_700_000_000;
        let requests = vec![icon_request("role_2.png", "https://example.com/role.png")];
        let calls = AtomicUsize::new(0);
        let first = sync_icons_with(&dir, &requests, now, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Err("404".into())
        });
        assert_eq!(first.failed, vec!["role_2.png"]);
        assert_eq!(first.missing, vec!["role_2.png"]);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let manifest = load_icon_manifest(&dir);
        let failure = &manifest.failures["role_2.png"];
        assert_eq!(failure.url, "https://example.com/role.png");
        assert_eq!(failure.failed_at, now);

        let backed_off =
            sync_icons_with(&dir, &requests, now + ICON_RETRY_BACKOFF_SECS - 1, |_| {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(b"ok".to_vec())
            });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(backed_off.skipped, 1);
        assert!(backed_off.failed.is_empty());
        assert_eq!(backed_off.missing, vec!["role_2.png"]);
        assert!(!dir.join("role_2.png").exists());

        let retried = sync_icons_with(&dir, &requests, now + ICON_RETRY_BACKOFF_SECS, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(b"ok".to_vec())
        });
        assert_eq!(calls.load(Ordering::Relaxed), 2);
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

    #[test]
    fn progress_reports_initial_and_each_completion() {
        let dir = temp_dir("progress");
        let now = 1_700_000_000;
        let requests = vec![
            icon_request("buff_1.png", "https://example.com/1"),
            icon_request("buff_2.png", "https://example.com/2"),
            icon_request("buff_3.png", "https://example.com/3"),
        ];
        let mut updates = Vec::new();
        let outcome = sync_icons_with_progress(
            &dir,
            &requests,
            now,
            |_| Ok(b"png".to_vec()),
            |progress| updates.push(progress),
        );
        assert_eq!(outcome.ready.len(), 3);
        assert_eq!(updates[0], IconProgress { done: 0, total: 3 });
        assert_eq!(updates.len(), 4);
        assert!(updates.iter().all(|progress| progress.total == 3));
        let mut done: Vec<usize> = updates.iter().map(|progress| progress.done).collect();
        assert_eq!(done.remove(0), 0);
        done.sort_unstable();
        assert_eq!(done, vec![1, 2, 3]);
        assert_eq!(updates.last(), Some(&IconProgress { done: 3, total: 3 }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_run_concurrently() {
        let dir = temp_dir("concurrent");
        let now = 1_700_000_000;
        let requests = (0..8)
            .map(|index| {
                icon_request(
                    &format!("buff_{index}.png"),
                    &format!("https://example.com/{index}"),
                )
            })
            .collect::<Vec<_>>();
        let active = std::sync::Arc::new(AtomicUsize::new(0));
        let max_active = std::sync::Arc::new(AtomicUsize::new(0));
        let active_fetch = active.clone();
        let max_fetch = max_active.clone();
        let outcome = sync_icons_with(&dir, &requests, now, move |_| {
            let current = active_fetch.fetch_add(1, Ordering::SeqCst) + 1;
            max_fetch.fetch_max(current, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            active_fetch.fetch_sub(1, Ordering::SeqCst);
            Ok(b"png".to_vec())
        });
        assert_eq!(outcome.ready.len(), 8);
        assert!(max_active.load(Ordering::SeqCst) >= 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xwuid_map_parses_roles_and_weapons() {
        let map =
            r#"{"2":"贝币","1102":"散华","1610":"秧秧·玄翎","21020107":"沉冥","391080007":"怪物"}"#;
        let ids = parse_xwuid_icon_ids(map).unwrap();
        assert_eq!(ids.roles, vec![1102, 1610]);
        assert_eq!(ids.weapons, vec![21020107]);
        assert!(parse_xwuid_icon_ids("not json").is_none());
        assert_eq!(weapon_icon_filename(21020107), "weapon_21020107.png");
        assert_eq!(weapon_fallback_urls(21020107).len(), 3);
        assert!(
            weapon_fallback_urls(21020107)[0]
                .ends_with("/XutheringWavesUID/resource/weapon/weapon_21020107.png")
        );
    }

    #[test]
    fn full_inventory_keeps_snapshot_payload_url_and_adds_cached_entries() {
        let base = vec![IconRequest {
            filename: "role_1102.png".into(),
            urls: vec![
                "https://payload.example/role.png".into(),
                "https://fallback.example/role.png".into(),
            ],
        }];
        let mut cached = BTreeMap::new();
        cached.insert(
            "buff_1.png".into(),
            IconManifestEntry {
                url: "https://cached.example/buff.png".into(),
                size: 10,
                fetched_at: 1,
            },
        );
        let map = r#"{"1102":"散华","1610":"秧秧","21020107":"沉冥"}"#;
        let requests = build_full_icon_requests(Some(map), base.clone(), &cached);
        let role_1102 = requests
            .iter()
            .find(|request| request.filename == "role_1102.png")
            .unwrap();
        assert_eq!(role_1102.urls[0], "https://payload.example/role.png");
        let role_1610 = requests
            .iter()
            .find(|request| request.filename == "role_1610.png")
            .unwrap();
        assert_eq!(role_1610.urls, role_fallback_urls(1610));
        let weapon = requests
            .iter()
            .find(|request| request.filename == "weapon_21020107.png")
            .unwrap();
        assert_eq!(weapon.urls, weapon_fallback_urls(21020107));
        let buff = requests
            .iter()
            .find(|request| request.filename == "buff_1.png")
            .unwrap();
        assert_eq!(buff.urls, vec!["https://cached.example/buff.png"]);

        let fallback = build_full_icon_requests(None, base, &cached);
        assert!(
            fallback
                .iter()
                .any(|request| request.filename == "role_1102.png")
        );
        assert!(
            fallback
                .iter()
                .any(|request| request.filename == "buff_1.png")
        );
        assert!(
            !fallback
                .iter()
                .any(|request| request.filename == "weapon_21020107.png")
        );
    }

    #[test]
    fn full_inventory_downloads_map_roles_weapons_and_snapshot_icons() {
        let dir = temp_dir("full-map");
        let now = 1_700_000_000;
        let base = vec![icon_request("buff_1.png", "https://example.com/buff.png")];
        let map = r#"{"1102":"散华","1610":"秧秧","21020107":"沉冥"}"#.to_string();
        let mut updates = Vec::new();
        let outcome = ensure_all_icons_in_with(
            &dir,
            base,
            now,
            move |url| {
                if url.contains("id2name.json") {
                    Ok(map.as_bytes().to_vec())
                } else if url.contains("weapon") {
                    Ok(b"weapon".to_vec())
                } else if url.contains("role_head") {
                    Ok(b"role".to_vec())
                } else if url.contains("buff.png") {
                    Ok(b"buff".to_vec())
                } else {
                    Err("404".into())
                }
            },
            |progress| updates.push(progress),
        );
        assert_eq!(outcome.ready.len(), 4);
        assert!(outcome.failed.is_empty());
        assert_eq!(outcome.skipped, 0);
        assert!(dir.join("role_1102.png").is_file());
        assert!(dir.join("role_1610.png").is_file());
        assert!(dir.join("weapon_21020107.png").is_file());
        assert!(dir.join("buff_1.png").is_file());
        let manifest = load_icon_manifest(&dir);
        assert_eq!(manifest.entries.len(), 4);
        assert_eq!(updates[0], IconProgress { done: 0, total: 0 });
        assert_eq!(updates[1], IconProgress { done: 0, total: 4 });
        assert_eq!(updates.last(), Some(&IconProgress { done: 4, total: 4 }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_inventory_falls_back_when_map_is_unavailable() {
        let dir = temp_dir("full-fallback");
        let now = 1_700_000_000;
        let base = vec![icon_request(
            "role_1304.png",
            "https://example.com/role.png",
        )];
        let map_attempts = std::sync::Arc::new(AtomicUsize::new(0));
        let attempts = map_attempts.clone();
        let mut updates = Vec::new();
        let outcome = ensure_all_icons_in_with(
            &dir,
            base,
            now,
            move |url| {
                if url.contains("id2name.json") {
                    attempts.fetch_add(1, Ordering::SeqCst);
                    Err("timeout".into())
                } else {
                    Ok(b"png".to_vec())
                }
            },
            |progress| updates.push(progress),
        );
        assert_eq!(map_attempts.load(Ordering::SeqCst), 3);
        assert_eq!(outcome.ready, vec!["role_1304.png"]);
        assert_eq!(updates[1], IconProgress { done: 0, total: 1 });
        assert_eq!(updates.last(), Some(&IconProgress { done: 1, total: 1 }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_summary_counts_present_manifest_and_missing_local_icons() {
        let dir = temp_dir("summary");
        let manifest = IconManifest {
            version: ICON_MANIFEST_VERSION,
            entries: BTreeMap::from([(
                "role_1102.png".to_string(),
                IconManifestEntry {
                    url: "https://example.com/role.png".into(),
                    size: 3,
                    fetched_at: 1_700_000_000,
                },
            )]),
            failures: BTreeMap::from([(
                "weapon_21020107.png".to_string(),
                IconFailure {
                    url: "https://example.com/weapon.png".into(),
                    failed_at: 1_700_000_000,
                },
            )]),
        };
        fs::write(dir.join("role_1102.png"), b"png").unwrap();
        materialize_builtin_icons_in(&dir).unwrap();
        save_icon_manifest(&dir, &manifest).unwrap();
        let local = vec![
            icon_request("role_1102.png", "https://example.com/role.png"),
            icon_request("buff_1.png", "https://example.com/buff.png"),
        ];
        let summary = icon_cache_summary_in(&dir, &local);
        assert_eq!(summary.cached, 1 + BUILTIN_ICONS.len());
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.missing, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gacha_records_enumerate_fallback_role_and_weapon_icons() {
        let mut cache = GachaCache::default();
        let record = |resource_id| ww_launcher::gacha::model::GachaRecord {
            card_pool_type: String::new(),
            resource_id,
            quality_level: 5,
            resource_type: String::new(),
            name: String::new(),
            count: 1,
            time: String::new(),
            history_gap_before: false,
        };
        cache.data.insert(
            "角色精准调谐".into(),
            vec![record(1102), record(21020107), record(999)],
        );
        let requests = collect_gacha_icon_requests_from(&cache);
        assert_eq!(requests.len(), 2);
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "role_1102.png")
        );
        assert!(
            requests
                .iter()
                .any(|request| request.filename == "weapon_21020107.png")
        );
    }
}
