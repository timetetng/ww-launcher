//! 战绩档案风格的统计页：抽卡、体力、深塔、海墟、矩阵与本地时长。

use std::path::PathBuf;
use std::thread;

use gpui_kit::{
    ClickEvent, FontWeight, Hsla, ObjectFit, div, img, linear_color_stop, linear_gradient, rgba,
};
use time::{Date, Duration, OffsetDateTime, UtcOffset, Weekday};
use ww_launcher::gacha::cache::load_cache;
use ww_launcher::gacha::model::is_character_limited;
use ww_launcher::gacha::service::{
    SyncOutcome, default_cache_path, import_file, sync_url, sync_url_if_new,
};
use ww_launcher::gacha::stats::{GachaSummary, PoolStat, summarize as summarize_gacha};
use ww_launcher::kurobbs::battle::{
    MatrixMode, MatrixReport, MatrixTeam, RoleData, SlashDifficulty, SlashHalf, SlashReport,
    TowerDifficulty, TowerReport,
};
use ww_launcher::kurobbs::config::{
    DailySnapshot, Snapshot, auto_sync_allowed, config_path as kurobbs_config_path,
    load_config as load_kurobbs_config, load_data_snapshot, load_sign_in_record, load_snapshot,
    load_sync_state, local_date_string, sign_in_path, signed_on, snapshot_file, snapshot_path,
    sync_state_path,
};
use ww_launcher::kurobbs::derive::{RoleIndex, select_abyss_difficulty};
use ww_launcher::kurobbs::icon::{energy_icon_url, ensure_icon_cached, store_energy_icon_url};
use ww_launcher::kurobbs::model::DailyData;

use super::*;
use crate::app::{Modal, Page, SettingsTab, UiMessage};
use crate::fonts::{MONO, NUM, SERIF};
use crate::stats::{self, Session, Summary, SystemTimeZone};
use crate::ui_assets::{
    BANNER_ABYSS_ICON, BANNER_MATRIX_ICON, BANNER_SLASH_ICON, IconRequest, IconSources,
    collect_icon_requests, widget_icon_filename,
};

const STATS_BASE_WIDTH: f32 = 1200.0;
const STATS_BASE_HEIGHT: f32 = 800.0;
const STATS_SCALE_MIN: f32 = 0.85;
const STATS_SCALE_MAX: f32 = 1.8;

thread_local! {
    static STATS_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

pub(crate) fn stats_scale(width: f32, height: f32) -> f32 {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    let ratio = (width / STATS_BASE_WIDTH).min(height / STATS_BASE_HEIGHT);
    ratio.clamp(STATS_SCALE_MIN, STATS_SCALE_MAX)
}

fn set_stats_scale(scale: f32) {
    STATS_SCALE.with(|cell| cell.set(scale));
}

fn px(value: f32) -> gpui_kit::Pixels {
    let scale = STATS_SCALE.with(|cell| cell.get());
    gpui_kit::px(value * scale)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatsTab {
    Gacha,
    Stamina,
    Abyss,
    Slash,
    Matrix,
    Hours,
}

impl StatsTab {
    const ALL: [StatsTab; 6] = [
        StatsTab::Gacha,
        StatsTab::Stamina,
        StatsTab::Abyss,
        StatsTab::Slash,
        StatsTab::Matrix,
        StatsTab::Hours,
    ];

    fn index(self) -> &'static str {
        match self {
            StatsTab::Gacha => "01",
            StatsTab::Stamina => "02",
            StatsTab::Abyss => "03",
            StatsTab::Slash => "04",
            StatsTab::Matrix => "05",
            StatsTab::Hours => "06",
        }
    }

    fn label(self) -> &'static str {
        match self {
            StatsTab::Gacha => "抽卡统计",
            StatsTab::Stamina => "体力看板",
            StatsTab::Abyss => "逆境深塔",
            StatsTab::Slash => "冥歌海墟",
            StatsTab::Matrix => "终焉矩阵",
            StatsTab::Hours => "本地时长",
        }
    }
}

#[derive(Clone)]
pub struct GachaView {
    pub summary: GachaSummary,
    pub path: PathBuf,
}

#[derive(Clone)]
pub struct LocalView {
    pub summary: Summary,
    pub days: Vec<DayTotal>,
    pub now: i64,
}

#[derive(Clone)]
pub struct DayTotal {
    pub label: String,
    pub weekday: String,
    pub secs: u64,
    pub today: bool,
}

#[derive(Clone)]
pub struct KurobbsView {
    pub logged_in: bool,
    pub config_error: Option<String>,
    pub snapshot_error: Option<String>,
    pub role_name: String,
    pub role_id: String,
    pub signed_today: bool,
    pub fetched_at: i64,
    pub data: Option<DailyData>,
    pub icon_path: Option<PathBuf>,
    pub store_icon_path: Option<PathBuf>,
    pub tower: Result<Option<Snapshot<TowerReport>>, String>,
    pub slash: Result<Option<Snapshot<SlashReport>>, String>,
    pub matrix: Result<Option<Snapshot<MatrixReport>>, String>,
    pub role: Result<Option<Snapshot<RoleData>>, String>,
    pub role_index: Option<RoleIndex>,
}

#[derive(Clone)]
pub struct StatsSnapshot {
    pub local: Result<LocalView, String>,
    pub gacha: Result<Option<GachaView>, String>,
    pub kurobbs: KurobbsView,
}

fn gacha_cache_path() -> PathBuf {
    default_cache_path()
}

fn load_gacha() -> Result<Option<GachaView>, String> {
    let path = gacha_cache_path();
    if !path.exists() {
        return Ok(None);
    }
    let cache = load_cache(&path).map_err(|error| error.to_string())?;
    let summary = summarize_gacha(&cache.data);
    Ok(Some(GachaView { summary, path }))
}

fn load_kurobbs() -> KurobbsView {
    let config_path = kurobbs_config_path(&crate::model::settings_path());
    let mut view = KurobbsView {
        logged_in: false,
        config_error: None,
        snapshot_error: None,
        role_name: String::new(),
        role_id: String::new(),
        signed_today: false,
        fetched_at: 0,
        data: None,
        icon_path: None,
        store_icon_path: None,
        tower: Ok(None),
        slash: Ok(None),
        matrix: Ok(None),
        role: Ok(None),
        role_index: None,
    };
    let role_id = match load_kurobbs_config(&config_path) {
        Ok(Some(config)) => {
            view.logged_in = config.has_token();
            view.role_name = config.role_name.clone();
            view.role_id = config.role_id.clone();
            config
                .selected_account()
                .map(|account| account.role_id.to_string())
        }
        Ok(None) => None,
        Err(error) => {
            view.config_error = Some(error);
            None
        }
    };
    let Some(role_id) = role_id else {
        return view;
    };
    view.role_id = role_id.clone();
    view.signed_today = load_sign_in_record(&sign_in_path(&role_id))
        .ok()
        .flatten()
        .is_some_and(|record| signed_on(&record, &local_date_string(stats::unix_now())));
    match load_snapshot(&snapshot_path(&role_id)) {
        Ok(Some(DailySnapshot {
            fetched_at, data, ..
        })) => {
            view.icon_path = energy_icon_url(&data).and_then(ensure_icon_cached);
            view.store_icon_path = store_energy_icon_url(&data).and_then(ensure_icon_cached);
            view.fetched_at = fetched_at;
            if view.role_name.trim().is_empty() {
                view.role_name = data.role_name.clone();
            }
            view.data = Some(data);
        }
        Ok(None) => {}
        Err(error) => view.snapshot_error = Some(error),
    }
    view.tower = load_data_snapshot::<TowerReport>(&snapshot_file(&role_id, "tower"));
    view.slash = load_data_snapshot::<SlashReport>(&snapshot_file(&role_id, "slash"));
    view.matrix = load_data_snapshot::<MatrixReport>(&snapshot_file(&role_id, "matrix"));
    view.role = load_data_snapshot::<RoleData>(&snapshot_file(&role_id, "role"));
    view.role_index = view
        .role
        .as_ref()
        .ok()
        .and_then(|item| item.as_ref())
        .map(|snapshot| RoleIndex::from_role_data(&snapshot.data));
    view
}

fn load_local_summary(now: i64) -> Result<LocalView, String> {
    let _ = stats::recover_stale(now);
    let path = stats::sessions_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("无法读取 {}：{error}", path.display())),
    };
    let sessions = stats::parse_sessions_text(&text);
    let summary = stats::summarize(&sessions, now, &SystemTimeZone);
    let days = derive_days(&sessions, now);
    Ok(LocalView { summary, days, now })
}

fn local_offset(epoch: i64) -> Option<OffsetDateTime> {
    let utc = OffsetDateTime::from_unix_timestamp(epoch).ok()?;
    let offset = UtcOffset::local_offset_at(utc).unwrap_or(UtcOffset::UTC);
    Some(utc.to_offset(offset))
}

fn derive_days(sessions: &[Session], now: i64) -> Vec<DayTotal> {
    let Some(local) = local_offset(now) else {
        return Vec::new();
    };
    let offset = local.offset();
    let today = local.date();
    let mut totals: std::collections::BTreeMap<Date, u64> = std::collections::BTreeMap::new();
    for session in sessions {
        if let Ok(utc) = OffsetDateTime::from_unix_timestamp(session.start) {
            let date = utc.to_offset(offset).date();
            *totals.entry(date).or_default() += session.duration_secs;
        }
    }
    (0..7)
        .rev()
        .map(|back| {
            let date = today - Duration::days(back);
            DayTotal {
                label: format!("{:02}-{:02}", u8::from(date.month()), date.day()),
                weekday: weekday_label(date.weekday()).to_string(),
                secs: totals.get(&date).copied().unwrap_or(0),
                today: date == today,
            }
        })
        .collect()
}

fn weekday_label(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "周一",
        Weekday::Tuesday => "周二",
        Weekday::Wednesday => "周三",
        Weekday::Thursday => "周四",
        Weekday::Friday => "周五",
        Weekday::Saturday => "周六",
        Weekday::Sunday => "周日",
    }
}

fn sync_gacha_from_log(
    client: ww_launcher::backend::BackendClient,
    path: PathBuf,
    force: bool,
) -> Result<Option<SyncOutcome>, String> {
    let value = client
        .log(&path)
        .map_err(|error| crate::model::friendly_error(&error))?;
    let lookup = crate::model::LogLookup::from_value(&value)?;
    let url = lookup.url.unwrap_or_default();
    if !lookup.found || url.trim().is_empty() {
        if force {
            let reason = lookup
                .reason
                .as_deref()
                .unwrap_or("未找到日志链接")
                .to_string();
            return Err(format!("未在游戏日志中找到抽卡记录链接：{reason}"));
        }
        return Ok(None);
    }
    let cache = default_cache_path();
    if force {
        sync_url(&cache, &url)
            .map(Some)
            .map_err(|error| error.to_string())
    } else {
        sync_url_if_new(&cache, &url).map_err(|error| error.to_string())
    }
}

fn load_stats_snapshot() -> StatsSnapshot {
    crate::ui_assets::materialize_builtin_icons();
    let now = stats::unix_now();
    StatsSnapshot {
        local: load_local_summary(now),
        gacha: load_gacha(),
        kurobbs: load_kurobbs(),
    }
}

pub(crate) fn icon_requests_for_snapshot(snapshot: &StatsSnapshot) -> Vec<IconRequest> {
    let kurobbs = &snapshot.kurobbs;
    let mut requests = collect_icon_requests(&IconSources {
        daily: kurobbs.data.as_ref(),
        tower: kurobbs
            .tower
            .as_ref()
            .ok()
            .and_then(|item| item.as_ref())
            .map(|item| &item.data),
        slash: kurobbs
            .slash
            .as_ref()
            .ok()
            .and_then(|item| item.as_ref())
            .map(|item| &item.data),
        matrix: kurobbs
            .matrix
            .as_ref()
            .ok()
            .and_then(|item| item.as_ref())
            .map(|item| &item.data),
        role: kurobbs
            .role
            .as_ref()
            .ok()
            .and_then(|item| item.as_ref())
            .map(|item| &item.data),
    });
    if let Ok(Some(gacha)) = &snapshot.gacha
        && let Some(pool) = gacha
            .summary
            .pools
            .iter()
            .find(|pool| pool.pool == "角色精准调谐")
    {
        let mut seen = std::collections::BTreeSet::new();
        for five in &pool.five_stars {
            let role_id = five.resource_id as i64;
            if !seen.insert(role_id) {
                continue;
            }
            let filename = crate::ui_assets::role_icon_filename(role_id);
            if requests.iter().any(|request| request.filename == filename) {
                continue;
            }
            let mut urls = Vec::new();
            if let Some(url) = kurobbs
                .role
                .as_ref()
                .ok()
                .and_then(|item| item.as_ref())
                .and_then(|snapshot| {
                    snapshot
                        .data
                        .role_list
                        .iter()
                        .find(|role| role.role_id == role_id)
                        .and_then(|role| role.role_icon_url.clone())
                })
            {
                urls.push(url);
            }
            urls.extend(crate::ui_assets::role_fallback_urls(role_id));
            requests.push(IconRequest { filename, urls });
        }
    }
    requests
}

fn format_duration(secs: u64) -> String {
    if secs == 0 {
        return "0 分钟".into();
    }
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        if minutes > 0 {
            format!("{hours} 小时 {minutes} 分")
        } else {
            format!("{hours} 小时")
        }
    } else if minutes > 0 {
        if seconds > 0 && minutes < 10 {
            format!("{minutes} 分 {seconds} 秒")
        } else {
            format!("{minutes} 分钟")
        }
    } else {
        format!("{secs} 秒")
    }
}

fn duration_parts(secs: u64) -> (String, String) {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    if hours > 0 {
        let unit = if minutes > 0 {
            format!("小时 {minutes} 分")
        } else {
            "小时".to_string()
        };
        (hours.to_string(), unit)
    } else if secs >= 60 {
        (minutes.to_string(), "分钟".to_string())
    } else {
        (secs.to_string(), "秒".to_string())
    }
}

pub(super) fn format_date_time(epoch: i64) -> String {
    if epoch <= 0 {
        return "—".into();
    }
    let Some(local) = local_offset(epoch) else {
        return "—".into();
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    )
}

fn format_short(epoch: i64) -> String {
    if epoch <= 0 {
        return "—".into();
    }
    let Some(local) = local_offset(epoch) else {
        return "—".into();
    };
    format!(
        "{:02}-{:02} {:02}:{:02}",
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    )
}

fn format_time(epoch: i64) -> String {
    let Some(local) = local_offset(epoch) else {
        return "—".into();
    };
    format!("{:02}:{:02}", local.hour(), local.minute())
}

fn format_avg(value: f64) -> String {
    if (value * 100.0).round() as i64 % 10 == 0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

fn tower_difficulties(report: &TowerReport) -> Vec<&TowerDifficulty> {
    let mut list: Vec<&TowerDifficulty> = report
        .difficulty_list
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .collect();
    list.sort_by_key(|difficulty| difficulty.difficulty);
    list
}

fn selected_tower_difficulty<'a>(
    report: &'a TowerReport,
    selected: &str,
) -> Option<&'a TowerDifficulty> {
    let list = report.difficulty_list.as_deref().unwrap_or(&[]);
    let preferred = selected.trim();
    if !preferred.is_empty()
        && let Some(item) = list
            .iter()
            .find(|item| item.difficulty_name.trim() == preferred)
    {
        return Some(item);
    }
    select_abyss_difficulty(report).or_else(|| list.iter().min_by_key(|item| item.difficulty))
}

fn floor_name(floor: i64) -> String {
    match floor {
        1 => "第一层".into(),
        2 => "第二层".into(),
        3 => "第三层".into(),
        4 => "第四层".into(),
        other => format!("第{other}层"),
    }
}

fn matrix_mode_name(mode_id: i64) -> &'static str {
    match mode_id {
        1 => "奇点扩张",
        _ => "稳态协议",
    }
}

fn score_tier(score: i64) -> u8 {
    if score >= 20_000 {
        4
    } else if score >= 10_000 {
        3
    } else if score >= 8_000 {
        2
    } else {
        1
    }
}

fn score_color(t: Palette, score: i64) -> Hsla {
    match score_tier(score) {
        4 => t.error,
        3 => t.gold,
        2 => t.accent,
        _ => t.text,
    }
}

fn score_size(score: i64) -> f32 {
    match score_tier(score) {
        4 => 27.,
        3 => 24.,
        2 => 22.,
        _ => 21.,
    }
}

const MATRIX_APEX_SCORE: i64 = 100_000;

fn total_score_tier(score: i64) -> u8 {
    if score >= MATRIX_APEX_SCORE {
        5
    } else {
        score_tier(score)
    }
}

fn total_score_color(t: Palette, score: i64) -> Hsla {
    if total_score_tier(score) == 5 {
        t.accent_hover
    } else {
        score_color(t, score)
    }
}

fn total_score_size(score: i64) -> f32 {
    if total_score_tier(score) == 5 {
        46.
    } else {
        42.
    }
}

fn quality_color(quality: i64) -> Option<Hsla> {
    match quality {
        2 => Some(Hsla::from(rgba(0x9DDFA0FF))),
        3 => Some(Hsla::from(rgba(0x7FB8E6FF))),
        4 => Some(Hsla::from(rgba(0xB59BE8FF))),
        5 => Some(Hsla::from(rgba(0xE7CB97FF))),
        _ => None,
    }
}

fn icon_path(filename: &str) -> Option<PathBuf> {
    let path = crate::ui_assets::cache_dir().join(filename);
    path.is_file().then_some(path)
}

fn url_icon_path(url: Option<&str>) -> Option<PathBuf> {
    let filename = widget_icon_filename(url?)?;
    icon_path(&filename)
}

fn role_icon(role_id: i64) -> Option<PathBuf> {
    icon_path(&crate::ui_assets::role_icon_filename(role_id))
}

fn run_kurobbs_cli(subcommand: &str) -> Result<(), String> {
    let executable =
        std::env::current_exe().map_err(|error| format!("无法定位可执行文件：{error}"))?;
    let config = crate::model::settings_path();
    let output = std::process::Command::new(executable)
        .arg("--config")
        .arg(&config)
        .arg("kurobbs")
        .arg(subcommand)
        .output()
        .map_err(|error| format!("无法启动命令：{error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(200).collect::<String>())
        .unwrap_or_else(|| format!("退出码 {:?}", output.status.code().unwrap_or(-1)));
    Err(detail)
}

impl LauncherView {
    pub(crate) fn refresh_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_busy {
            self.stats_reload_pending = true;
            cx.notify();
            return;
        }
        self.stats_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let snapshot = load_stats_snapshot();
            let _ = tx.send(UiMessage::Stats(snapshot));
        });
        cx.notify();
    }

    pub(crate) fn set_gacha_message(&mut self, ok: bool, message: String) {
        self.gacha_message = Some((ok, message));
    }

    pub(crate) fn open_gacha_url_modal(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        self.text_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::GachaUrl, cx);
    }

    pub(crate) fn submit_gacha_url(&mut self, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.set_gacha_message(false, "请输入抽卡记录链接".into());
            cx.notify();
            return;
        }
        if self.gacha_sync_busy || self.gacha_pick_busy {
            return;
        }
        self.gacha_sync_busy = true;
        self.modal = Modal::None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let cache = default_cache_path();
            let result = sync_url(&cache, &raw)
                .map(Some)
                .map_err(|error| error.to_string());
            let _ = tx.send(UiMessage::GachaSync {
                manual: true,
                result,
            });
        });
        cx.notify();
    }

    pub(crate) fn pick_gacha_file(&mut self, cx: &mut Context<Self>) {
        if self.gacha_pick_busy || self.gacha_sync_busy {
            return;
        }
        self.gacha_pick_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = match crate::wallpaper::pick_dialog_with_title("gacha", "选择抽卡记录文件")
            {
                Ok(Some(path)) => import_file(&path, &default_cache_path())
                    .map(Some)
                    .map_err(|error| error.to_string()),
                Ok(None) => Ok(None),
                Err(error) => Err(error),
            };
            let _ = tx.send(UiMessage::GachaImport(result));
        });
        cx.notify();
    }

    pub(crate) fn manual_sync_gacha(&mut self, cx: &mut Context<Self>) {
        if self.gacha_sync_busy || self.gacha_pick_busy {
            return;
        }
        let Some(path) = self.effective_path() else {
            self.set_gacha_message(false, "请先在设置或安装引导中选择游戏目录".into());
            cx.notify();
            return;
        };
        let Some(client) = self.backend.clone() else {
            self.set_gacha_message(false, "后端 ww-manager 尚未就绪".into());
            cx.notify();
            return;
        };
        self.gacha_sync_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = sync_gacha_from_log(client, path, true);
            let _ = tx.send(UiMessage::GachaSync {
                manual: true,
                result,
            });
        });
        cx.notify();
    }

    pub(crate) fn auto_sync_gacha(&mut self, cx: &mut Context<Self>) {
        if self.gacha_sync_busy || self.gacha_pick_busy {
            return;
        }
        let Some(path) = self.effective_path() else {
            return;
        };
        let Some(client) = self.backend.clone() else {
            return;
        };
        self.gacha_sync_busy = true;
        self.last_gacha_auto_sync = Some(std::time::Instant::now());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = sync_gacha_from_log(client, path, false);
            let _ = tx.send(UiMessage::GachaSync {
                manual: false,
                result,
            });
        });
        cx.notify();
    }

    pub(crate) fn sync_kurobbs_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_sync_busy || self.stats_busy {
            return;
        }
        self.start_kurobbs_sync(true, cx);
    }

    fn start_kurobbs_sync(&mut self, manual: bool, cx: &mut Context<Self>) {
        self.stats_sync_busy = true;
        self.last_kurobbs_sync_attempt = Some(std::time::Instant::now());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = run_kurobbs_cli("sync");
            let _ = tx.send(UiMessage::KurobbsSync { manual, result });
        });
        cx.notify();
    }

    pub(crate) fn auto_sync_kurobbs_on_startup(&mut self, cx: &mut Context<Self>) {
        self.maybe_auto_sync_kurobbs(cx);
    }

    pub(crate) fn maybe_auto_sync_kurobbs(&mut self, cx: &mut Context<Self>) {
        if self.stats_sync_busy {
            return;
        }
        let config_path = kurobbs_config_path(&crate::model::settings_path());
        let Ok(Some(config)) = load_kurobbs_config(&config_path) else {
            return;
        };
        if !config.has_token() {
            return;
        }
        let now = stats::unix_now();
        let last_success = config
            .selected_account()
            .and_then(|account| {
                load_sync_state(&sync_state_path(account.role_id))
                    .ok()
                    .flatten()
            })
            .map(|state| state.last_success_at);
        let since_attempt = self.last_kurobbs_sync_attempt.map(|at| at.elapsed());
        if !auto_sync_allowed(now, last_success, self.stats_sync_busy, since_attempt) {
            return;
        }
        if self.stats_sign_in_busy {
            self.pending_kurobbs_auto_sync = true;
            return;
        }
        self.pending_kurobbs_auto_sync = false;
        self.start_kurobbs_sync(false, cx);
    }

    pub(crate) fn flush_pending_kurobbs_auto_sync(&mut self, cx: &mut Context<Self>) {
        if self.pending_kurobbs_auto_sync {
            self.pending_kurobbs_auto_sync = false;
            self.maybe_auto_sync_kurobbs(cx);
        }
    }

    pub(crate) fn manual_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.stats_sign_in_busy {
            return;
        }
        self.stats_sign_in_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = run_kurobbs_cli("signin");
            let _ = tx.send(UiMessage::KurobbsSignIn {
                manual: true,
                result,
            });
        });
        cx.notify();
    }

    pub(crate) fn auto_sign_in_on_startup(&mut self, cx: &mut Context<Self>) {
        let config_path = kurobbs_config_path(&crate::model::settings_path());
        let Ok(Some(config)) = load_kurobbs_config(&config_path) else {
            return;
        };
        if !config.has_token() {
            return;
        }
        if let Some(account) = config.selected_account() {
            let today = local_date_string(stats::unix_now());
            if let Ok(Some(record)) = load_sign_in_record(&sign_in_path(account.role_id))
                && signed_on(&record, &today)
            {
                return;
            }
        }
        if self.stats_sign_in_busy {
            return;
        }
        self.stats_sign_in_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = run_kurobbs_cli("signin");
            let _ = tx.send(UiMessage::KurobbsSignIn {
                manual: false,
                result,
            });
        });
        let _ = cx;
    }

    pub(crate) fn render_stats(
        &self,
        t: Palette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        set_stats_scale(scale);
        let header = self.render_stats_header(t, cx);
        let tabs = self.render_stats_tabs(t, cx);
        let body = match self.stats_tab {
            StatsTab::Gacha => self.render_gacha(t, cx),
            StatsTab::Stamina => self.render_stamina(t),
            StatsTab::Abyss => self.render_abyss(t, cx),
            StatsTab::Slash => self.render_slash(t),
            StatsTab::Matrix => self.render_matrix(t),
            StatsTab::Hours => self.render_hours(t),
        };
        let icons_busy = self.stats_icons_busy || self.icons_full_busy;
        div()
            .w_full()
            .min_h(px(520.))
            .bg(t.ink)
            .px(px(34.))
            .pt(px(18.))
            .pb(px(22.))
            .flex()
            .flex_col()
            .child(header)
            .child(tabs)
            .child(div().pt(px(16.)).child(body))
            .when(icons_busy, |el| {
                el.child(
                    div()
                        .mt(px(16.))
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(t.border_soft)
                        .child(crate::components::icon_progress_bar(
                            t,
                            self.icons_progress.unwrap_or_default(),
                            self.wave_phase,
                            self.wave_motion_allowed(),
                            true,
                        )),
                )
            })
    }

    fn role_display_name(&self) -> String {
        let from_stats = self
            .stats
            .as_ref()
            .map(|snapshot| snapshot.kurobbs.role_name.trim().to_string())
            .filter(|name| !name.is_empty());
        from_stats.unwrap_or_else(|| {
            if self.stats_busy {
                "读取中…".into()
            } else {
                "战绩档案".into()
            }
        })
    }

    fn role_id_text(&self) -> String {
        let from_stats = self
            .stats
            .as_ref()
            .map(|snapshot| snapshot.kurobbs.role_id.trim().to_string())
            .filter(|id| !id.is_empty());
        from_stats.unwrap_or_default()
    }

    fn tab_meta(&self, tab: StatsTab) -> (String, String) {
        let Some(snapshot) = &self.stats else {
            return ("尚未读取".into(), "点击刷新读取本地数据".into());
        };
        let kurobbs = &snapshot.kurobbs;
        match tab {
            StatsTab::Gacha => {
                let detail = snapshot.gacha.as_ref().ok().and_then(|item| item.as_ref());
                let (title, meta) = match detail {
                    Some(view) => {
                        let pool = view
                            .summary
                            .pools
                            .iter()
                            .find(|pool| pool.pool == "角色精准调谐");
                        let gold = pool
                            .map(|pool| pool.rank_s_count)
                            .unwrap_or(view.summary.char_gold);
                        let up = pool.map(|pool| pool.up_count).unwrap_or(0);
                        let first = view
                            .summary
                            .pools
                            .iter()
                            .filter_map(|pool| pool.time_range.as_ref())
                            .map(|range| range.0.as_str())
                            .min()
                            .map(|date| date.chars().take(10).collect::<String>())
                            .unwrap_or_default();
                        (
                            format!("角色池 {gold} 金 / UP {up}"),
                            if first.is_empty() {
                                "本地抽卡记录".into()
                            } else {
                                format!("{first} 起")
                            },
                        )
                    }
                    None => ("本地抽卡记录".into(), "尚未导入抽卡缓存".into()),
                };
                (title, meta)
            }
            StatsTab::Stamina => (
                "库街区 · 每日数据".into(),
                format!("抓取于 {}", format_date_time(kurobbs.fetched_at)),
            ),
            StatsTab::Abyss => {
                let detail = kurobbs.tower.as_ref().ok().and_then(|item| item.as_ref());
                if let Some(snapshot) = detail {
                    let name =
                        selected_tower_difficulty(&snapshot.data, &self.stats_abyss_difficulty)
                            .map(|difficulty| difficulty.difficulty_name.clone())
                            .unwrap_or_else(|| "深境区".into());
                    let stars =
                        selected_tower_difficulty(&snapshot.data, &self.stats_abyss_difficulty)
                            .map(|difficulty| {
                                let got: i64 = difficulty
                                    .tower_area_list
                                    .iter()
                                    .map(|area| area.star)
                                    .sum();
                                let max: i64 = difficulty
                                    .tower_area_list
                                    .iter()
                                    .map(|area| area.max_star)
                                    .sum();
                                format!("{got}/{max} 星")
                            })
                            .unwrap_or_default();
                    (name, stars)
                } else {
                    ("深境区".into(), String::new())
                }
            }
            StatsTab::Slash => {
                let fetched = kurobbs
                    .slash
                    .as_ref()
                    .ok()
                    .and_then(|item| item.as_ref())
                    .map(|snapshot| snapshot.fetched_at)
                    .unwrap_or(0);
                ("海墟".into(), format!("记录 {}", format_short(fetched)))
            }
            StatsTab::Matrix => {
                let fetched = kurobbs
                    .matrix
                    .as_ref()
                    .ok()
                    .and_then(|item| item.as_ref())
                    .map(|snapshot| snapshot.fetched_at)
                    .unwrap_or(0);
                (
                    "战绩接口 · 矩阵".into(),
                    format!("记录 {}", format_short(fetched)),
                )
            }
            StatsTab::Hours => match &snapshot.local {
                Ok(view) => (
                    format!(
                        "连续 {} 天 · 累计启动 {} 次",
                        view.summary.streak_days, view.summary.launches
                    ),
                    format!("{} 已记录", format_short(view.now)),
                ),
                Err(_) => ("本机会话记录".into(), "读取失败".into()),
            },
        }
    }

    fn render_stats_header(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let name = self.role_display_name();
        let role_id = self.role_id_text();
        let (meta_top, meta_bottom) = self.tab_meta(self.stats_tab);
        let logged_in = self
            .stats
            .as_ref()
            .map(|snapshot| snapshot.kurobbs.logged_in)
            .unwrap_or(false);
        let sync_disabled = !logged_in || self.stats_sync_busy || self.stats_busy;
        let refresh_label = if self.stats_busy {
            "读取中…"
        } else {
            "刷新"
        };
        let sync_label = if self.stats_sync_busy {
            "同步中…"
        } else {
            "同步"
        };
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .pb(px(9.))
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .font_family(SERIF)
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(name),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child("特征码")
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(if role_id.is_empty() {
                                        "—".to_string()
                                    } else {
                                        role_id
                                    }),
                            ),
                    )
                    .when(!logged_in, |bar| {
                        bar.child(div().ml(px(6.)).child(archive_button(
                            "stats-kurobbs-login",
                            "登录",
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.navigate(Page::Settings, cx);
                                this.select_settings_tab(SettingsTab::Kurobbs, cx);
                                this.refresh_kurobbs_config(cx);
                            }),
                        )))
                    })
                    .when(logged_in, |bar| {
                        let account = self
                            .stats
                            .as_ref()
                            .map(|snapshot| snapshot.kurobbs.role_name.trim().to_string())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| "已登录".to_string());
                        bar.child(
                            div()
                                .ml(px(6.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(t.text_muted)
                                                .child("账号"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(t.text_secondary)
                                                .child(account),
                                        ),
                                )
                                .child(archive_button(
                                    "stats-kurobbs-logout",
                                    "登出",
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.open_kurobbs_account_menu(cx)
                                    }),
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(18.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(meta_top),
                            )
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child(meta_bottom),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(archive_button(
                                "stats-refresh",
                                refresh_label,
                                t,
                                self.stats_busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_stats(cx)),
                            ))
                            .when(logged_in, |row| {
                                row.child(archive_button(
                                    "stats-kurobbs-sync",
                                    sync_label,
                                    t,
                                    sync_disabled,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.sync_kurobbs_stats(cx)
                                    }),
                                ))
                            }),
                    ),
            )
    }

    fn render_stats_tabs(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        div().flex().flex_row().items_center().mt(px(10.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.))
                .flex_1()
                .children(StatsTab::ALL.into_iter().map(|tab| {
                    let active = self.stats_tab == tab;
                    div()
                        .id(("stats-tab", tab as usize))
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(7.))
                        .px(px(11.))
                        .py(px(7.))
                        .border_b_2()
                        .border_color(if active {
                            t.accent
                        } else {
                            Hsla::from(rgba(0x00000000))
                        })
                        .bg(if active {
                            t.selected
                        } else {
                            Hsla::from(rgba(0x00000000))
                        })
                        .cursor_pointer()
                        .hover(move |style| style.bg(t.selected))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.stats_tab = tab;
                            this.stats_abyss_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .font_family(MONO)
                                .text_size(px(10.))
                                .text_color(if active { t.accent_hover } else { t.text_muted })
                                .child(tab.index()),
                        )
                        .child(
                            div()
                                .font_family(SERIF)
                                .text_size(px(15.))
                                .text_color(if active {
                                    t.accent_hover
                                } else {
                                    t.text_secondary
                                })
                                .child(tab.label()),
                        )
                })),
        )
    }

    fn screen_title(
        &self,
        t: Palette,
        title: &'static str,
        subtitle: impl Into<gpui_kit::SharedString>,
        right: Option<gpui_kit::AnyElement>,
    ) -> impl IntoElement {
        let subtitle: gpui_kit::SharedString = subtitle.into();
        let mut row = div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(px(14.))
                    .child(
                        div()
                            .font_family(SERIF)
                            .text_size(px(38.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(42.))
                            .text_color(t.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(subtitle),
                    ),
            );
        if let Some(right) = right {
            row = row.child(right);
        }
        row
    }

    fn screen_banner(
        &self,
        t: Palette,
        art: &str,
        title: &'static str,
        subtitle: impl Into<gpui_kit::SharedString>,
        right: Option<gpui_kit::AnyElement>,
    ) -> gpui_kit::Div {
        let subtitle: gpui_kit::SharedString = subtitle.into();
        let mut banner = div()
            .relative()
            .w_full()
            .h(px(150.))
            .flex_none()
            .rounded(px(2.))
            .overflow_hidden()
            .border_1()
            .border_color(t.border)
            .bg(t.panel_strong);
        if let Some(path) = icon_path(art) {
            banner = banner.child(
                img(path)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            );
        }
        let mut content = div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .px(px(24.))
            .pt(px(14.))
            .pb(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_family(SERIF)
                            .text_size(px(37.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(40.))
                            .text_color(t.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(subtitle),
                    ),
            );
        if let Some(right) = right {
            content = content.child(right);
        }
        banner
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(t.ink.opacity(0.92), 0.0),
                linear_color_stop(t.ink.opacity(0.18), 1.0),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(Hsla::from(rgba(0x00000000)), 0.0),
                linear_color_stop(t.ink.opacity(0.82), 1.0),
            )))
            .child(content)
    }

    fn empty_state(
        &self,
        t: Palette,
        error: bool,
        text: impl Into<gpui_kit::SharedString>,
    ) -> gpui_kit::Div {
        div()
            .pt(px(28.))
            .text_size(px(12.5))
            .line_height(px(22.))
            .text_color(if error { t.error } else { t.text_muted })
            .child(text.into())
    }

    fn kurobbs_state(&self, t: Palette, _label: &str) -> Option<gpui_kit::Div> {
        let Some(snapshot) = &self.stats else {
            return Some(self.empty_state(
                t,
                false,
                if self.stats_busy {
                    "正在读取本地统计…".to_string()
                } else {
                    "尚未读取统计，点击右上角「刷新」。".to_string()
                },
            ));
        };
        let kurobbs = &snapshot.kurobbs;
        if let Some(error) = &kurobbs.config_error {
            return Some(self.empty_state(t, true, format!("库街区配置读取失败：{error}")));
        }
        if !kurobbs.logged_in {
            return Some(self.empty_state(
                t,
                false,
                "尚未登录库街区。请先在终端运行 ww-launcher kurobbs login 完成登录，再回到这里点击「同步」。",
            ));
        }
        None
    }

    fn render_gacha_toolbar(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let busy = self.gacha_sync_busy || self.gacha_pick_busy;
        let sync_label = if self.gacha_sync_busy {
            "同步中…"
        } else {
            "立即同步"
        };
        let import_label = if self.gacha_pick_busy {
            "导入中…"
        } else {
            "导入文件"
        };
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .pb(px(10.))
            .border_b_1()
            .border_color(t.border_soft)
            .child(archive_button(
                "gacha-import-file",
                import_label,
                t,
                busy,
                cx.listener(|this, _: &ClickEvent, _, cx| this.pick_gacha_file(cx)),
            ))
            .child(archive_button(
                "gacha-import-url",
                "粘贴 URL 导入",
                t,
                busy,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_gacha_url_modal(window, cx)
                }),
            ))
            .child(archive_button(
                "gacha-sync-now",
                sync_label,
                t,
                busy,
                cx.listener(|this, _: &ClickEvent, _, cx| this.manual_sync_gacha(cx)),
            ));
        if let Some((ok, message)) = &self.gacha_message {
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(11.))
                    .text_color(if *ok { t.success } else { t.error })
                    .text_ellipsis()
                    .child(message.clone()),
            );
        }
        row
    }

    fn render_gacha(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        div()
            .flex()
            .flex_col()
            .child(self.render_gacha_toolbar(t, cx))
            .child(self.render_gacha_body(t))
    }

    fn render_gacha_body(&self, t: Palette) -> gpui_kit::Div {
        let Some(snapshot) = &self.stats else {
            return div().child(self.empty_state(
                t,
                false,
                if self.stats_busy {
                    "正在读取抽卡缓存…"
                } else {
                    "尚未读取抽卡统计，点击右上角「刷新」。"
                },
            ));
        };
        let view = match &snapshot.gacha {
            Ok(Some(view)) => view,
            Ok(None) => {
                return div().child(self.empty_state(
                    t,
                    false,
                    format!(
                        "暂无本地抽卡缓存（{}）。导入抽卡记录后会在这里显示统计。",
                        gacha_cache_path().display()
                    ),
                ));
            }
            Err(error) => {
                return div().child(self.empty_state(
                    t,
                    true,
                    format!("抽卡缓存读取失败：{error}"),
                ));
            }
        };
        let summary = &view.summary;
        if summary.total == 0 {
            return div().child(self.empty_state(
                t,
                false,
                format!("抽卡缓存为空（{}）。", view.path.display()),
            ));
        }
        let role_pool = summary
            .pools
            .iter()
            .find(|pool| pool.pool == "角色精准调谐");
        let role_avg = role_pool.map(|pool| pool.avg).unwrap_or(summary.avg);
        let role_avg_up = role_pool.map(|pool| pool.avg_up).unwrap_or(summary.avg_up);
        let top = self.screen_title(
            t,
            "抽卡统计",
            format!("共 {} 抽 · 五星 {}", summary.total, summary.rank_s_count),
            None,
        );
        let stat_row = div()
            .flex()
            .flex_row()
            .mt(px(14.))
            .border_t_1()
            .border_b_1()
            .border_color(t.border)
            .child(stat_cell(
                t,
                summary.total.to_string(),
                None,
                "总抽数",
                t.text,
                false,
            ))
            .child(stat_cell(
                t,
                summary.rank_s_count.to_string(),
                None,
                "五星",
                t.gold,
                true,
            ))
            .child(stat_cell(
                t,
                format!("{role_avg:.1}"),
                None,
                "角色池平均出金",
                t.error,
                true,
            ))
            .child(stat_cell(
                t,
                format!("{role_avg_up:.1}"),
                None,
                "角色池平均 UP",
                t.error,
                true,
            ));

        let table = div()
            .flex()
            .flex_col()
            .mt(px(13.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .pb(px(7.))
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(div().flex_1().child("唤取"))
                    .child(table_head("抽数", 96.))
                    .child(table_head("五星", 84.))
                    .child(table_head("平均出金", 112.))
                    .child(table_head("平均 UP", 112.)),
            )
            .children(
                summary
                    .pools
                    .iter()
                    .filter(|pool| pool.total > 0)
                    .map(|pool| self.pool_row(t, pool, summary)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .py(px(5.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex_1()
                            .font_family(SERIF)
                            .text_size(px(15.5))
                            .text_color(t.text)
                            .child("全部唤取"),
                    )
                    .child(table_num(t, summary.total.to_string(), 18., t.text, 96.))
                    .child(table_num(
                        t,
                        summary.rank_s_count.to_string(),
                        18.,
                        t.text,
                        84.,
                    ))
                    .child(table_num(
                        t,
                        format!("{:.2}", summary.avg),
                        15.,
                        t.text_secondary,
                        112.,
                    ))
                    .child(table_num(t, format_avg(summary.avg_up), 18., t.error, 112.)),
            );

        let wall_pool = role_pool;
        let mut wall = div()
            .mt(px(14.))
            .pt(px(8.))
            .border_t_1()
            .border_color(t.border);
        if let Some(pool) = wall_pool {
            wall = wall
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(10.))
                        .child(
                            div()
                                .font_family(SERIF)
                                .text_size(px(14.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text)
                                .child(format!("{} · 五星", pool.pool)),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{} 金 · 自旧到新 · 下方数字为垫数",
                                    pool.five_stars.len()
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(0.))
                        .pt(px(6.))
                        .children(pool.five_stars.iter().map(|five| {
                            let path = role_icon(five.resource_id as i64);
                            div()
                                .w(px(67.))
                                .mb(px(6.))
                                .flex()
                                .flex_col()
                                .child(avatar_box(t, path, 64., None))
                                .child(
                                    div()
                                        .mt(px(3.))
                                        .font_family(MONO)
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .child(five.pity.to_string()),
                                )
                        })),
                );
        }
        div()
            .flex()
            .flex_col()
            .child(top)
            .child(stat_row)
            .child(table)
            .child(wall)
    }

    fn pool_row(&self, t: Palette, pool: &PoolStat, _summary: &GachaSummary) -> gpui_kit::Div {
        let avg_up = if is_character_limited(&pool.pool) && pool.up_count > 0 {
            format_avg(pool.avg_up)
        } else if pool.up_count > 0 {
            format_avg(pool.avg_up)
        } else {
            "—".into()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .py(px(4.5))
            .border_t_1()
            .border_color(t.border_soft)
            .child(
                div()
                    .flex_1()
                    .font_family(SERIF)
                    .text_size(px(15.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(pool.pool.clone()),
            )
            .child(table_num(t, pool.total.to_string(), 18., t.text, 96.))
            .child(table_num(
                t,
                pool.rank_s_count.to_string(),
                18.,
                t.text,
                84.,
            ))
            .child(
                div().w(px(112.)).flex().justify_end().child(
                    div()
                        .font_family(NUM)
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_secondary)
                        .child(format!("{:.2}", pool.avg)),
                ),
            )
            .child(if avg_up == "—" {
                table_num(t, "—".to_string(), 13., t.text_muted, 112.)
            } else {
                table_num(t, avg_up, 18., t.error, 112.)
            })
    }

    fn render_stamina(&self, t: Palette) -> gpui_kit::Div {
        if let Some(state) = self.kurobbs_state(t, "每日数据") {
            return div().child(state);
        }
        let Some(snapshot) = &self.stats else {
            return div();
        };
        let view = &snapshot.kurobbs;
        if let Some(error) = &view.snapshot_error {
            return div().child(self.empty_state(t, true, format!("库街区快照读取失败：{error}")));
        }
        let Some(data) = &view.data else {
            return div().child(self.empty_state(
                t,
                false,
                "已登录库街区，但还没有每日快照。点击右上角「同步」拉取。",
            ));
        };
        let energy = &data.energy_data;
        let title = self.screen_title(
            t,
            "体力看板",
            format!("抓取于 {}", format_date_time(view.fetched_at)),
            None,
        );
        let filled = if energy.total > 0 {
            ((energy.cur.max(0) as f32 / energy.total as f32) * 24.0).round() as usize
        } else {
            0
        }
        .min(24);
        let now = stats::unix_now();
        let refill_text = if energy.refresh_time_stamp > now {
            let remaining = (energy.refresh_time_stamp - now) as u64;
            let hours = remaining / 3600;
            let minutes = (remaining % 3600) / 60;
            let remaining_text = if hours > 0 {
                format!("{hours} 小时 {minutes:02} 分")
            } else {
                format!("{minutes} 分钟")
            };
            format!(
                "距离回满 {remaining_text}（{}）",
                format_time(energy.refresh_time_stamp)
            )
        } else if energy.total > 0 && energy.cur >= energy.total {
            "结晶波片已回满".to_string()
        } else {
            "刷新时间未知".to_string()
        };
        let energy_name = if energy.name.trim().is_empty() {
            "结晶波片"
        } else {
            energy.name.as_str()
        };
        let signed = view.signed_today || data.has_sign_in;
        let pass_level = data
            .battle_pass_data
            .iter()
            .find(|item| item.total <= 0 || item.name.contains("等级"));
        let pass_exp = data
            .battle_pass_data
            .iter()
            .find(|item| item.total > 0 && item.name.contains("经验"))
            .or_else(|| data.battle_pass_data.iter().find(|item| item.total > 0));
        let pass_hint = pass_exp.map(|exp| {
            let name = if exp.name.trim().is_empty() {
                "本周经验"
            } else {
                exp.name.as_str()
            };
            format!("{name} {} / {}", exp.cur, exp.total)
        });
        let side_stats = div()
            .mt(px(18.))
            .flex()
            .flex_row()
            .gap(px(10.))
            .child(stamina_side_card(
                t,
                crate::ui_assets::DAILY_SIGN_ICON,
                "签到",
                if signed { "已完成" } else { "未完成" },
                if signed { t.gold } else { t.text_secondary },
                Some(if signed {
                    "今日已签到"
                } else {
                    "今日未签到"
                }),
                false,
            ))
            .child(stamina_side_card(
                t,
                crate::ui_assets::DAILY_PODCAST_ICON,
                "先约电台",
                &pass_level
                    .map(|pass| format!("{} 级", pass.cur))
                    .unwrap_or_else(|| "—".into()),
                t.text,
                pass_hint.as_deref(),
                true,
            ));
        let lead = div()
            .w(px(412.))
            .flex_none()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_family(SERIF)
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .mb(px(8.))
                    .child(energy_name.to_string()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(22.))
                    .child(
                        div()
                            .size(px(176.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(url_icon_path(Some(&energy.img)), |slot, path| {
                                slot.child(img(path).size_full().object_fit(ObjectFit::Contain))
                            })
                            .when(
                                widget_icon_filename(&energy.img).is_some()
                                    && url_icon_path(Some(&energy.img)).is_none(),
                                |slot| {
                                    slot.bg(t.panel_strong)
                                        .border_1()
                                        .border_color(t.border_soft)
                                },
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(118.))
                                    .font_weight(FontWeight::BOLD)
                                    .line_height(px(112.))
                                    .text_color(t.text)
                                    .child(energy.cur.to_string()),
                            )
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(36.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_muted)
                                    .ml(px(4.))
                                    .child(format!("/{}", energy.total)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(4.))
                    .mt(px(20.))
                    .h(px(20.))
                    .children((0..24).map(move |index| {
                        div().flex_1().h(px(20.)).bg(if index < filled {
                            t.accent
                        } else {
                            t.border_soft
                        })
                    })),
            )
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .text_size(px(11.))
                    .line_height(px(18.))
                    .text_color(t.text_muted)
                    .child(refill_text)
                    .child("每 6 分钟恢复 1 点，溢出不再累积"),
            )
            .child(side_stats);

        let rows = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(t.border)
            .children(stamina_rows(t, data));

        div().flex().flex_col().child(title).child(
            div()
                .flex()
                .flex_row()
                .gap(px(44.))
                .pt(px(30.))
                .child(lead)
                .child(rows),
        )
    }

    fn render_abyss(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        if let Some(state) = self.kurobbs_state(t, "深塔") {
            return div().child(state);
        }
        let Some(snapshot) = &self.stats else {
            return div();
        };
        let view = &snapshot.kurobbs;
        let stored = match &view.tower {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                return div().child(self.empty_state(
                    t,
                    false,
                    "还没有逆境深塔战绩快照，点击右上角「同步」拉取。",
                ));
            }
            Err(error) => {
                return div().child(self.empty_state(
                    t,
                    true,
                    format!("深塔快照读取失败：{error}"),
                ));
            }
        };
        let difficulties = tower_difficulties(&stored.data);
        let Some(difficulty) =
            selected_tower_difficulty(&stored.data, &self.stats_abyss_difficulty)
        else {
            return div().child(self.empty_state(t, false, "深塔快照里没有难度数据。"));
        };
        let total_stars: i64 = difficulty
            .tower_area_list
            .iter()
            .map(|area| area.star)
            .sum();
        let max_stars: i64 = difficulty
            .tower_area_list
            .iter()
            .map(|area| area.max_star)
            .sum();
        let difficulty_name = if difficulty.difficulty_name.trim().is_empty() {
            format!("难度 {}", difficulty.difficulty)
        } else {
            difficulty.difficulty_name.trim().to_string()
        };
        let stars_right = div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(6.))
            .child(
                div()
                    .font_family(NUM)
                    .text_size(px(34.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.error)
                    .child(total_stars.to_string()),
            )
            .child(
                div()
                    .font_family(NUM)
                    .text_size(px(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_muted)
                    .child(format!("/ {max_stars} 星")),
            )
            .into_any_element();
        let title = self.screen_banner(
            t,
            BANNER_ABYSS_ICON,
            "逆境深塔",
            format!("{difficulty_name} · 三座塔 十二层 · 每层队伍"),
            Some(stars_right),
        );
        let difficulty_cards =
            div()
                .mt(px(16.))
                .flex()
                .flex_row()
                .gap(px(12.))
                .children(difficulties.iter().map(|item| {
                    let active = item.difficulty == difficulty.difficulty;
                    let name = if item.difficulty_name.trim().is_empty() {
                        format!("难度 {}", item.difficulty)
                    } else {
                        item.difficulty_name.trim().to_string()
                    };
                    let click_name = item.difficulty_name.trim().to_string();
                    let stars: i64 = item.tower_area_list.iter().map(|area| area.star).sum();
                    let card_max: i64 = item.tower_area_list.iter().map(|area| area.max_star).sum();
                    div()
                        .id(("stats-abyss-card", item.difficulty as usize))
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .px(px(16.))
                        .py(px(12.))
                        .bg(if active { t.selected } else { t.panel })
                        .border_1()
                        .border_color(if active { t.accent } else { t.border_soft })
                        .cursor_pointer()
                        .hover(move |style| style.border_color(t.accent))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.stats_abyss_difficulty = click_name.clone();
                            this.stats_abyss_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_baseline()
                                .justify_between()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .font_family(SERIF)
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(if active { t.accent_hover } else { t.text })
                                        .child(name),
                                )
                                .when(active, |row| {
                                    row.child(
                                        div().text_size(px(9.5)).text_color(t.accent).child("当前"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_baseline()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .font_family(NUM)
                                        .text_size(px(18.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(if active { t.gold } else { t.text_muted })
                                        .child(stars.to_string()),
                                )
                                .child(
                                    div()
                                        .font_family(NUM)
                                        .text_size(px(11.5))
                                        .text_color(t.text_muted)
                                        .child(format!("/ {card_max} 星")),
                                ),
                        )
                }));
        let content = div().flex().flex_col().child(title).child(difficulty_cards);
        let role_index = view.role_index.as_ref();
        let body = div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(18.))
            .pt(px(18.))
            .children(difficulty.tower_area_list.iter().map(|area| {
                let mut column = div().flex_1().min_w(px(0.)).flex().flex_col().child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(8.))
                        .pb(px(6.))
                        .border_b_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .font_family(SERIF)
                                .text_size(px(18.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text)
                                .child(area.area_name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_baseline()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .font_family(NUM)
                                        .text_size(px(18.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.gold)
                                        .child(area.star.to_string()),
                                )
                                .child(
                                    div()
                                        .font_family(NUM)
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text_muted)
                                        .child(format!("/{}", area.max_star)),
                                )
                                .child(div().text_size(px(16.)).text_color(t.gold).child("▲")),
                        ),
                );
                for (floor_index, floor) in area
                    .floor_list
                    .as_ref()
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .enumerate()
                {
                    let empty = floor.star <= 0;
                    let bg = icon_path(
                        &crate::ui_assets::floor_icon_filename(&floor.pic_url).unwrap_or_default(),
                    );
                    let mut row = div()
                        .relative()
                        .h(px(72.))
                        .when(floor_index > 0, |row| row.mt(px(5.)))
                        .px(px(16.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(14.))
                        .border_b_1()
                        .border_color(t.border_soft)
                        .overflow_hidden();
                    if let Some(path) = bg {
                        row = row.child(
                            img(path)
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .opacity(if empty { 0.42 } else { 0.78 }),
                        );
                    } else {
                        row = row.child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(t.panel_strong)
                                .opacity(if empty { 0.4 } else { 0.7 }),
                        );
                    }
                    row = row
                        .child(div().absolute().inset_0().bg(linear_gradient(
                            90.,
                            linear_color_stop(t.ink.opacity(0.92), 0.0),
                            linear_color_stop(t.ink.opacity(if empty { 0.74 } else { 0.38 }), 1.0),
                        )))
                        .child(
                            div()
                                .relative()
                                .font_family(SERIF)
                                .text_size(px(17.))
                                .font_weight(FontWeight::BOLD)
                                .w(px(66.))
                                .flex_none()
                                .text_color(if empty { t.text_muted } else { t.text })
                                .child(floor_name(floor.floor)),
                        )
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_row()
                                .items_center()
                                .flex_none()
                                .children((0..3).map(|index| {
                                    let earned = index < floor.star;
                                    div()
                                        .w(px(24.))
                                        .text_size(px(17.))
                                        .line_height(px(28.))
                                        .flex()
                                        .justify_center()
                                        .text_color(if earned {
                                            Hsla::from(rgba(0xFFD66EFF))
                                        } else {
                                            t.text_muted.opacity(0.42)
                                        })
                                        .child("▲")
                                })),
                        );
                    let roles = floor.role_list.as_ref().map(Vec::as_slice).unwrap_or(&[]);
                    if !roles.is_empty() {
                        row = row.child(
                            div()
                                .relative()
                                .ml_auto()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .children(roles.iter().map(|role| {
                                    let chain = role_index
                                        .and_then(|index| index.chain_count(role.role_id));
                                    avatar_box(t, role_icon(role.role_id), 46., chain)
                                })),
                        );
                    }
                    column = column.child(row);
                }
                column
            }));
        content.child(body)
    }

    fn render_slash(&self, t: Palette) -> gpui_kit::Div {
        if let Some(state) = self.kurobbs_state(t, "海墟") {
            return div().child(state);
        }
        let Some(snapshot) = &self.stats else {
            return div();
        };
        let view = &snapshot.kurobbs;
        let stored = match &view.slash {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                return div().child(self.empty_state(
                    t,
                    false,
                    "还没有冥歌海墟战绩快照，点击右上角「同步」拉取。",
                ));
            }
            Err(error) => {
                return div().child(self.empty_state(
                    t,
                    true,
                    format!("海墟快照读取失败：{error}"),
                ));
            }
        };
        let report = &stored.data;
        let role_index = view.role_index.as_ref();
        let title = self.screen_banner(
            t,
            BANNER_SLASH_ICON,
            "冥歌海墟",
            "无尽湍渊 + 7–11 层队伍",
            None,
        );
        let mut difficulties: Vec<&SlashDifficulty> = report.difficulty_list.iter().collect();
        difficulties.sort_by_key(|difficulty| std::cmp::Reverse(difficulty.difficulty));
        let seas = div()
            .flex()
            .flex_row()
            .mt(px(14.))
            .border_t_1()
            .border_b_1()
            .border_color(t.border)
            .children(difficulties.iter().enumerate().map(|(index, difficulty)| {
                let active = index == 0;
                let difficulty_name = difficulty.difficulty_name.trim();
                let difficulty_label = if difficulty_name.is_empty() {
                    format!("难度 {}", difficulty.difficulty)
                } else {
                    difficulty_name.to_string()
                };
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .py(px(11.))
                    .when(index > 0, |cell| {
                        cell.pl(px(18.)).border_l_1().border_color(t.border_soft)
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .gap(px(10.))
                            .pb(px(5.))
                            .child(
                                div()
                                    .font_family(SERIF)
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if active { t.text } else { t.text_secondary })
                                    .child(difficulty_label),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(10.))
                                    .text_color(t.text_muted)
                                    .child("已得 / 上限"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(27.))
                                    .font_weight(FontWeight::BOLD)
                                    .line_height(px(30.))
                                    .text_color(if active { t.error } else { t.text })
                                    .child(difficulty.all_score.to_string()),
                            )
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_muted)
                                    .child(format!("/{}", difficulty.max_score)),
                            ),
                    )
            }));

        let turbulent = report
            .difficulty_list
            .iter()
            .find(|difficulty| difficulty.difficulty == 2)
            .or_else(|| report.difficulty_list.iter().max_by_key(|d| d.difficulty));
        let gap = report
            .difficulty_list
            .iter()
            .find(|difficulty| difficulty.difficulty == 1);

        let mut body = div().flex().flex_row().gap(px(32.)).pt(px(16.));
        if let Some(difficulty) = turbulent
            && let Some(challenge) = difficulty.challenge_list.first()
        {
            let challenge_name = if challenge.challenge_name.trim().is_empty() {
                difficulty.difficulty_name.trim().to_string()
            } else {
                challenge.challenge_name.trim().to_string()
            };
            let rank = challenge.rank_grade().to_uppercase();
            body = body.child(
                div()
                    .w(px(398.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .gap(px(12.))
                            .pb(px(8.))
                            .child(
                                div()
                                    .font_family(SERIF)
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(challenge_name),
                            )
                            .when(!rank.is_empty(), |row| {
                                row.child(
                                    div()
                                        .font_family(SERIF)
                                        .text_size(px(22.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.gold)
                                        .child(rank),
                                )
                            }),
                    )
                    .child(
                        div()
                            .font_family(NUM)
                            .text_size(px(44.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(48.))
                            .text_color(t.error)
                            .child(challenge.score.to_string()),
                    )
                    .children(challenge.half_list.iter().enumerate().map(|(index, half)| {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .py(px(13.))
                            .when(index + 1 < challenge.half_list.len(), |row| {
                                row.border_b_1().border_color(t.border_soft)
                            })
                            .child(half_group(t, role_index, half))
                            .child(
                                div()
                                    .ml_auto()
                                    .font_family(NUM)
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(half.score.to_string()),
                            )
                    })),
            );
        }
        if let Some(difficulty) = gap {
            let mut challenges: Vec<_> = difficulty.challenge_list.iter().collect();
            challenges.sort_by_key(|challenge| challenge.challenge_id);
            body = body.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .border_t_1()
                    .border_color(t.border)
                    .children(challenges.into_iter().map(|challenge| {
                        let half_a = challenge.half_list.first();
                        let half_b = challenge.half_list.get(1);
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .py(px(14.))
                            .border_b_1()
                            .border_color(t.border_soft)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap(px(2.))
                                    .w(px(44.))
                                    .flex_none()
                                    .child(
                                        div()
                                            .font_family(NUM)
                                            .text_size(px(24.))
                                            .font_weight(FontWeight::BOLD)
                                            .line_height(px(26.))
                                            .text_color(t.text)
                                            .child(challenge.challenge_id.to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(t.text_muted)
                                            .child("层"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .when_some(half_a, |cell, half| {
                                        cell.child(half_group(t, role_index, half))
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .when_some(half_b, |cell, half| {
                                        cell.child(half_group(t, role_index, half))
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(challenge.score.to_string()),
                            )
                    })),
            );
        }
        div().flex().flex_col().child(title).child(seas).child(body)
    }

    fn render_matrix(&self, t: Palette) -> gpui_kit::Div {
        if let Some(state) = self.kurobbs_state(t, "矩阵") {
            return div().child(state);
        }
        let Some(snapshot) = &self.stats else {
            return div();
        };
        let view = &snapshot.kurobbs;
        let stored = match &view.matrix {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                return div().child(self.empty_state(
                    t,
                    false,
                    "还没有终焉矩阵战绩快照，点击右上角「同步」拉取。",
                ));
            }
            Err(error) => {
                return div().child(self.empty_state(
                    t,
                    true,
                    format!("矩阵快照读取失败：{error}"),
                ));
            }
        };
        let report = &stored.data;
        let role_index = view.role_index.as_ref();
        let title = self.screen_banner(
            t,
            BANNER_MATRIX_ICON,
            "终焉矩阵",
            "奇点扩张 · 稳态协议 · 限定角色金数",
            None,
        );
        let mut modes: Vec<&MatrixMode> = report.mode_details.iter().collect();
        modes.sort_by_key(|mode| std::cmp::Reverse(mode.mode_id));

        let mut modes_col = div().flex_1().min_w(px(0.)).flex().flex_col();
        for (index, mode) in modes.iter().enumerate() {
            let mode_gold = mode_gold(mode, role_index);
            let total_color = total_score_color(t, mode.score);
            let total_size = total_score_size(mode.score);
            modes_col = modes_col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.))
                    .py(px(7.))
                    .border_t_1()
                    .border_color(if index == 0 { t.border } else { t.border_soft })
                    .child(rank_badge(t, mode.rank))
                    .child(
                        div()
                            .font_family(SERIF)
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(matrix_mode_name(mode.mode_id)),
                    )
                    .child(
                        div()
                            .font_family(NUM)
                            .text_size(px(total_size))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(total_size + 2.))
                            .text_color(total_color)
                            .ml_auto()
                            .child(mode.score.to_string()),
                    )
                    .child(
                        div()
                            .w(px(118.))
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("上场限定"),
                            )
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(format!("{mode_gold} 金")),
                            ),
                    )
                    .child(
                        div()
                            .w(px(80.))
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child("奖励"),
                            )
                            .child(
                                div()
                                    .font_family(NUM)
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(format!("{} / {}", report.reward, report.total_reward)),
                            ),
                    ),
            );
        }

        let mut body = div()
            .flex()
            .flex_col()
            .child(title)
            .child(div().mt(px(14.)).child(modes_col));

        for mode in modes {
            let mode_name = matrix_mode_name(mode.mode_id);
            let mode_gold = mode_gold(mode, role_index);
            let mut teams: Vec<&MatrixTeam> = mode.teams.iter().collect();
            teams.sort_by_key(|team| (team.round, team.pass_boss));
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .mt(px(12.))
                    .pb(px(7.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .font_family(SERIF)
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(format!("{mode_name} · {} 支队伍（按轮次）", teams.len())),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .ml(px(8.))
                            .child(format!("总金数 {mode_gold}")),
                    ),
            );
            if teams.is_empty() {
                body = body.child(self.empty_state(t, false, "该模式暂无队伍记录。"));
                continue;
            }
            let rounds: Vec<i64> = {
                let mut values: Vec<i64> = teams.iter().map(|team| team.round).collect();
                values.sort();
                values.dedup();
                values
            };
            for round in rounds {
                let round_teams: Vec<&MatrixTeam> = teams
                    .iter()
                    .copied()
                    .filter(|team| team.round == round)
                    .collect();
                let rows = div().flex_1().min_w(px(0.)).flex().flex_col().children(
                    round_teams.into_iter().enumerate().map(|(index, team)| {
                        let buff = team.buffs.first();
                        let buff_name = buff.map(|buff| buff.buff_icon.as_str()).unwrap_or("");
                        let buff_path = icon_path(
                            &crate::ui_assets::buff_icon_filename(buff_name).unwrap_or_default(),
                        );
                        let score_icon = icon_path(crate::ui_assets::matrix_score_icon(team.score));
                        let team_roles_gold = role_index
                            .map(|index| {
                                index.team_limited_gold(
                                    &team
                                        .role_list
                                        .iter()
                                        .map(|role| role.role_id)
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .unwrap_or(0);
                        let _ = team_roles_gold;
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(16.))
                            .py(px(4.))
                            .when(index > 0, |row| {
                                row.border_t_1().border_color(t.border_soft)
                            })
                            .child(buff_box(t, buff_path, 0))
                            .child(div().flex().flex_row().items_center().gap(px(8.)).children(
                                team.role_list.iter().map(|role| {
                                    let chain = role_index
                                        .and_then(|index| index.chain_count(role.role_id));
                                    avatar_box(t, role_icon(role.role_id), 46., chain)
                                }),
                            ))
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(11.))
                                    .text_color(t.text_muted)
                                    .ml_auto()
                                    .child(format!("{}/{}", team.pass_boss, team.boss_count)),
                            )
                            .child(
                                div()
                                    .w(px(126.))
                                    .flex_none()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_end()
                                    .gap(px(5.))
                                    .when_some(score_icon, |row, path| {
                                        row.child(
                                            img(path)
                                                .w(px(28.))
                                                .h(px(28.))
                                                .object_fit(ObjectFit::Contain),
                                        )
                                    })
                                    .child(
                                        div()
                                            .font_family(NUM)
                                            .text_size(px(score_size(team.score)))
                                            .font_weight(FontWeight::BOLD)
                                            .line_height(px(score_size(team.score) + 2.))
                                            .text_color(score_color(t, team.score))
                                            .child(team.score.to_string()),
                                    ),
                            )
                    }),
                );
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(18.))
                        .pt(px(4.))
                        .border_t_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .w(px(38.))
                                .flex_none()
                                .pt(px(10.))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_family(NUM)
                                        .text_size(px(23.))
                                        .font_weight(FontWeight::BOLD)
                                        .line_height(px(24.))
                                        .text_color(t.accent_hover)
                                        .child(format!("r{round}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .mt(px(3.))
                                        .child(format!(
                                            "{} 队",
                                            round_teams_len(&mode.teams, round)
                                        )),
                                ),
                        )
                        .child(rows),
                );
            }
        }
        body
    }

    fn render_hours(&self, t: Palette) -> gpui_kit::Div {
        let Some(snapshot) = &self.stats else {
            return div().child(self.empty_state(
                t,
                false,
                if self.stats_busy {
                    "正在读取本地统计…"
                } else {
                    "尚未读取本地统计，点击右上角「刷新」。"
                },
            ));
        };
        let view = match &snapshot.local {
            Ok(view) => view,
            Err(error) => {
                return div().child(self.empty_state(
                    t,
                    true,
                    format!("时长统计读取失败：{error}"),
                ));
            }
        };
        let summary = &view.summary;
        let title = self.screen_title(t, "本地时长", "按本机时区聚合", None);
        if summary.launches == 0 {
            return div().flex().flex_col().child(title).child(self.empty_state(
                t,
                false,
                "还没有本地游戏时长记录。通过启动器启动一次游戏后会自动累计。",
            ));
        }
        let total = duration_parts(summary.total_secs);
        let today = duration_parts(summary.today_secs);
        let week = duration_parts(summary.week_secs);
        let month = duration_parts(summary.month_secs);
        let stat_row = div()
            .flex()
            .flex_row()
            .mt(px(14.))
            .border_t_1()
            .border_b_1()
            .border_color(t.border)
            .child(stat_cell(t, total.0, Some(total.1), "总时长", t.text, true))
            .child(stat_cell(t, today.0, Some(today.1), "今日", t.text, true))
            .child(stat_cell(t, week.0, Some(week.1), "本周", t.text, true))
            .child(stat_cell(t, month.0, Some(month.1), "本月", t.text, true));

        let max_secs = view
            .days
            .iter()
            .map(|day| day.secs)
            .max()
            .unwrap_or(0)
            .max(1);
        let chart = div()
            .flex()
            .flex_row()
            .items_end()
            .mt(px(22.))
            .h(px(148.))
            .border_t_1()
            .border_b_1()
            .border_color(t.border)
            .children(view.days.iter().map(|day| {
                let ratio = (day.secs as f32 / max_secs as f32).clamp(0.0, 1.0);
                let bar_height = if day.secs == 0 {
                    0.0
                } else {
                    (ratio * 116.0).max(2.0)
                };
                let hours_text = if day.secs == 0 {
                    "0".to_string()
                } else {
                    format!("{:.1}", day.secs as f32 / 3600.0)
                };
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .items_center()
                    .px(px(14.))
                    .child(
                        div()
                            .font_family(NUM)
                            .text_size(px(if day.secs == 0 { 12. } else { 15. }))
                            .font_weight(if day.secs == 0 {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::BOLD
                            })
                            .text_color(if day.secs == 0 { t.text_muted } else { t.text })
                            .mb(px(5.))
                            .child(hours_text),
                    )
                    .child(div().w_full().h(px(bar_height)).bg(if day.today {
                        t.accent
                    } else {
                        t.text_muted.opacity(0.32)
                    }))
            }));
        let days_row = div()
            .flex()
            .flex_row()
            .mt(px(6.))
            .children(view.days.iter().map(|day| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(day.weekday.clone()),
                    )
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(10.))
                            .text_color(if day.today { t.text } else { t.text_muted })
                            .child(day.label.clone()),
                    )
            }));
        let sessions = div()
            .mt(px(20.))
            .border_t_1()
            .border_color(t.border)
            .children(summary.recent.iter().map(|session| {
                let tier = match session.tier.as_deref() {
                    Some(value) if value.eq_ignore_ascii_case("sd") => "SD",
                    Some(value) if value.eq_ignore_ascii_case("hd") => "HD",
                    Some(value) if value.eq_ignore_ascii_case("uhd") => "UHD",
                    _ => "未知档位",
                };
                let status = if session.unclean {
                    "进程被结束"
                } else {
                    "正常退出"
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.))
                    .py(px(16.))
                    .border_b_1()
                    .border_color(t.border_soft)
                    .child(
                        div()
                            .w(px(118.))
                            .flex_none()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .child(format_short(session.start)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .gap(px(6.))
                            .flex_1()
                            .child(
                                div()
                                    .font_family(SERIF)
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(format_duration(session.duration_secs)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(format!("{tier} · {status}")),
                            ),
                    )
                    .child(
                        div()
                            .font_family(NUM)
                            .text_size(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_secondary)
                            .child(format!(
                                "{} – {}",
                                format_time(session.start),
                                format_time(session.end)
                            )),
                    )
            }));
        div()
            .flex()
            .flex_col()
            .child(title)
            .child(stat_row)
            .child(chart)
            .child(days_row)
            .child(sessions)
    }
}

fn archive_button(
    id: &'static str,
    label: &'static str,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .rounded(px(2.))
        .border_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(t.selected).border_color(t.accent))
                .on_click(on_click)
        })
        .when(disabled, |button| button.opacity(0.42))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .child(label),
        )
}

fn stat_cell(
    t: Palette,
    value: String,
    unit: Option<String>,
    label: &'static str,
    color: Hsla,
    first: bool,
) -> gpui_kit::Div {
    div()
        .flex_1()
        .min_w(px(0.))
        .py(px(9.))
        .when(!first, |cell| {
            cell.pl(px(18.)).border_l_1().border_color(t.border_soft)
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .child(
                    div()
                        .font_family(NUM)
                        .text_size(px(33.))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(34.))
                        .text_color(color)
                        .child(value),
                )
                .when_some(unit, |row, unit| {
                    row.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .ml(px(4.))
                            .child(unit),
                    )
                }),
        )
        .child(
            div()
                .mt(px(6.))
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(label),
        )
}

fn table_head(label: &'static str, width: f32) -> gpui_kit::Div {
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .justify_end()
        .child(label)
}

fn table_num(t: Palette, value: String, size: f32, color: Hsla, width: f32) -> gpui_kit::Div {
    let _ = t;
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .justify_end()
        .font_family(NUM)
        .text_size(px(size))
        .font_weight(FontWeight::BOLD)
        .line_height(px(size + 2.))
        .text_color(color)
        .child(value)
}

fn avatar_box(t: Palette, image: Option<PathBuf>, size: f32, chain: Option<u8>) -> gpui_kit::Div {
    let box_el = div()
        .size(px(size))
        .rounded(px(3.))
        .overflow_hidden()
        .relative()
        .bg(t.panel_strong)
        .border_1()
        .border_color(t.border_soft)
        .when_some(image, |container, path| {
            container
                .child(img(path).size_full().object_fit(ObjectFit::Cover))
                .child(div().absolute().inset_0().bg(Hsla::from(rgba(0x06131F10))))
        });
    let mut wrapper = div()
        .relative()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .child(box_el);
    if let Some(chain) = chain {
        let full = chain >= 6;
        wrapper = wrapper.child(
            div()
                .absolute()
                .right(px(-5.))
                .bottom(px(-5.))
                .min_w(px(22.))
                .h(px(22.))
                .px(px(3.))
                .rounded(px(3.))
                .bg(if full { t.gold } else { t.ink })
                .border_1()
                .border_color(if full {
                    t.gold
                } else {
                    t.accent_hover.opacity(0.32)
                })
                .flex()
                .items_center()
                .justify_center()
                .font_family(MONO)
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(if full { t.ink } else { t.text_secondary })
                .child(chain.min(6).to_string()),
        );
    }
    wrapper
}

fn buff_box(t: Palette, image: Option<PathBuf>, quality: i64) -> gpui_kit::Div {
    let accent = quality_color(quality);
    let mut box_el = div()
        .size(px(34.))
        .flex_none()
        .rounded(px(2.))
        .overflow_hidden()
        .relative()
        .bg(t.panel_strong)
        .border_1()
        .border_color(accent.unwrap_or(t.border_soft))
        .when_some(image, |container, path| {
            container.child(img(path).size_full().object_fit(ObjectFit::Cover))
        });
    if let Some(color) = accent {
        box_el = box_el.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(3.))
                .bg(color),
        );
    }
    box_el
}

fn rank_badge(t: Palette, rank: i64) -> gpui_kit::Div {
    if let Some(filename) = crate::ui_assets::matrix_rank_icon(rank)
        && let Some(path) = icon_path(filename)
    {
        return div()
            .size(px(86.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(img(path).size_full().object_fit(ObjectFit::Contain));
    }
    div()
        .size(px(86.))
        .flex_none()
        .rounded(px(2.))
        .border_1()
        .border_color(t.border)
        .bg(t.panel_strong)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .font_family(NUM)
                .text_size(px(38.))
                .font_weight(FontWeight::BOLD)
                .line_height(px(38.))
                .text_color(t.gold)
                .child(rank.to_string()),
        )
        .child(
            div()
                .font_family(MONO)
                .text_size(px(9.))
                .text_color(t.text_muted)
                .child("RANK"),
        )
}

fn half_group<'a>(
    t: Palette,
    role_index: Option<&RoleIndex>,
    half: &'a SlashHalf,
) -> gpui_kit::Div {
    let buff_path =
        icon_path(&crate::ui_assets::buff_icon_filename(&half.buff_icon).unwrap_or_default());
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .child(div().flex().flex_row().items_center().gap(px(8.)).children(
            half.role_list.iter().map(|role| {
                let chain = role_index.and_then(|index| index.chain_count(role.role_id));
                avatar_box(t, role_icon(role.role_id), 46., chain)
            }),
        ))
        .child(buff_box(t, buff_path, half.buff_quality))
}

fn mode_gold(mode: &MatrixMode, role_index: Option<&RoleIndex>) -> u32 {
    let Some(role_index) = role_index else {
        return 0;
    };
    let ids: Vec<i64> = mode
        .teams
        .iter()
        .flat_map(|team| team.role_list.iter().map(|role| role.role_id))
        .collect();
    role_index.team_limited_gold(&ids)
}

fn round_teams_len(teams: &[MatrixTeam], round: i64) -> usize {
    teams.iter().filter(|team| team.round == round).count()
}

fn stamina_rows(t: Palette, data: &DailyData) -> Vec<gpui_kit::Div> {
    let mut rows = Vec::new();
    if let Some(store) = &data.store_energy_data {
        rows.push(stamina_row(
            t,
            store.img.as_deref(),
            if store.name.trim().is_empty() {
                "结晶单质"
            } else {
                store.name.as_str()
            },
            Some("存量"),
            format!("{}", store.cur),
            Some(format!("/{}", store.total)),
            None,
        ));
    }
    rows.push(stamina_row(
        t,
        Some(&data.liveness_data.img),
        if data.liveness_data.name.trim().is_empty() {
            "活跃度"
        } else {
            data.liveness_data.name.as_str()
        },
        Some("今日"),
        format!("{}", data.liveness_data.cur),
        Some(format!("/{}", data.liveness_data.total)),
        None,
    ));
    if let Some(weekly) = &data.weekly_data {
        rows.push(stamina_row(
            t,
            weekly.img.as_deref(),
            &weekly.name,
            None,
            format!("{}", weekly.cur),
            Some(format!("/{}", weekly.total)),
            None,
        ));
    }
    if let Some(tower) = &data.tower_data {
        rows.push(stamina_row(
            t,
            tower.img.as_deref(),
            &tower.name,
            tower.time_pre_desc.as_deref(),
            format!("{}", tower.cur),
            Some(format!("/{}", tower.total)),
            None,
        ));
    }
    if let Some(slash) = &data.slash_tower_data {
        rows.push(stamina_row(
            t,
            slash.img.as_deref(),
            &slash.name,
            slash.time_pre_desc.as_deref(),
            format!("{}", slash.cur),
            Some(format!("/{}", slash.total)),
            None,
        ));
    }
    if let Some(rouge) = &data.weekly_rouge_data {
        let name = rouge
            .name
            .clone()
            .unwrap_or_else(|| "千道门扉的异想".into());
        rows.push(stamina_row(
            t,
            rouge.img.as_deref(),
            &name,
            rouge.time_pre_desc.as_deref(),
            format!("{}", rouge.cur.unwrap_or(0)),
            Some(format!("/{}", rouge.total.unwrap_or(0))),
            None,
        ));
    }
    if let Some(frame) = &data.weekly_frame_data {
        rows.push(stamina_row(
            t,
            frame.img.as_deref(),
            &frame.name,
            frame.time_pre_desc.as_deref(),
            format!("{}", frame.cur),
            Some(format!("/{}", frame.total)),
            None,
        ));
    }
    if let Some(new_tower) = &data.new_tower_data {
        rows.push(stamina_row(
            t,
            new_tower.img.as_deref(),
            &new_tower.name,
            new_tower.time_pre_desc.as_deref(),
            format!("{}", new_tower.cur),
            (new_tower.total > 0).then(|| format!("/{}", new_tower.total)),
            None,
        ));
    }
    rows
}

#[allow(clippy::too_many_arguments)]
fn stamina_side_card(
    t: Palette,
    icon_filename: &str,
    label: &str,
    value: &str,
    value_color: Hsla,
    hint: Option<&str>,
    numeric: bool,
) -> gpui_kit::Div {
    let icon = icon_path(icon_filename);
    let has_icon = icon.is_some();
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .px(px(12.))
        .py(px(11.))
        .bg(t.panel)
        .border_1()
        .border_color(t.border_soft)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .when_some(icon, |row, path| {
                    row.child(
                        img(path)
                            .w(px(34.))
                            .h(px(34.))
                            .flex_none()
                            .object_fit(ObjectFit::Contain),
                    )
                })
                .when(!has_icon, |row| {
                    row.child(div().size(px(34.)).flex_none().bg(t.panel_strong))
                })
                .child(
                    div()
                        .font_family(SERIF)
                        .text_size(px(13.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_secondary)
                        .child(label.to_string()),
                ),
        )
        .child(
            div()
                .font_family(if numeric { NUM } else { SERIF })
                .text_size(px(22.))
                .font_weight(FontWeight::BOLD)
                .line_height(px(26.))
                .text_color(value_color)
                .child(value.to_string()),
        )
        .when_some(hint, |card, hint| {
            card.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(hint.to_string()),
            )
        })
}

fn stamina_row(
    t: Palette,
    image_url: Option<&str>,
    name: &str,
    hint: Option<&str>,
    value: String,
    suffix: Option<String>,
    plain: Option<&str>,
) -> gpui_kit::Div {
    let plain_text = plain.is_some();
    let image = url_icon_path(image_url);
    let has_icon = image.is_some();
    let expects_icon = image_url.and_then(widget_icon_filename).is_some();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(13.))
        .py(px(16.))
        .border_b_1()
        .border_color(t.border_soft)
        .child(
            div()
                .size(px(38.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .when_some(image, |slot, path| {
                    slot.child(img(path).size_full().object_fit(ObjectFit::Contain))
                })
                .when(expects_icon && !has_icon, |slot| {
                    slot.bg(t.panel_strong)
                        .border_1()
                        .border_color(t.border_soft)
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(6.))
                .child(
                    div()
                        .font_family(SERIF)
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child(name.to_string()),
                )
                .when_some(hint, |row, hint| {
                    row.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(hint.to_string()),
                    )
                }),
        )
        .child(
            div()
                .ml_auto()
                .flex()
                .flex_row()
                .items_baseline()
                .when(plain_text, |val| {
                    val.text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_secondary)
                })
                .when(!plain_text, |val| {
                    val.font_family(NUM)
                        .text_size(px(24.))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(26.))
                        .text_color(t.text)
                })
                .child(value)
                .when_some(suffix, |val, suffix| {
                    val.child(
                        div()
                            .font_family(NUM)
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_muted)
                            .child(suffix),
                    )
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_scale_follows_window_size_with_clamps() {
        assert_eq!(stats_scale(1200.0, 800.0), 1.0);
        assert!((stats_scale(1800.0, 1100.0) - 1.375).abs() < 1e-6);
        assert_eq!(stats_scale(1020.0, 720.0), 0.85);
        assert_eq!(stats_scale(4000.0, 3000.0), 1.8);
        assert_eq!(stats_scale(0.0, 800.0), 1.0);
        assert_eq!(stats_scale(f32::NAN, 800.0), 1.0);
    }

    #[test]
    fn matrix_score_tiers_follow_thresholds() {
        assert_eq!(score_tier(20_000), 4);
        assert_eq!(score_tier(19_999), 3);
        assert_eq!(score_tier(10_000), 3);
        assert_eq!(score_tier(9_999), 2);
        assert_eq!(score_tier(8_000), 2);
        assert_eq!(score_tier(7_999), 1);
    }

    #[test]
    fn total_score_tiers_add_an_apex_tier_at_100k() {
        assert_eq!(total_score_tier(100_000), 5);
        assert_eq!(total_score_tier(99_999), 4);
        assert_eq!(total_score_tier(61_961), 4);
        assert_eq!(total_score_tier(10_823), 3);
        assert_eq!(total_score_tier(8_000), 2);
        assert_eq!(total_score_tier(7_999), 1);
        assert_eq!(total_score_size(100_000), 46.);
        assert_eq!(total_score_size(61_961), 42.);
    }

    #[test]
    fn durations_split_into_value_and_unit() {
        assert_eq!(duration_parts(3600), ("1".into(), "小时".into()));
        assert_eq!(
            duration_parts(3600 + 35 * 60),
            ("1".into(), "小时 35 分".into())
        );
        assert_eq!(duration_parts(90), ("1".into(), "分钟".into()));
        assert_eq!(duration_parts(30), ("30".into(), "秒".into()));
    }

    #[test]
    fn averaging_keeps_one_decimal_when_exact() {
        assert_eq!(format_avg(84.8), "84.8");
        assert_eq!(format_avg(50.0), "50.0");
        assert_eq!(format_avg(55.07), "55.07");
    }

    #[test]
    fn matrix_mode_names_map_ids() {
        assert_eq!(matrix_mode_name(1), "奇点扩张");
        assert_eq!(matrix_mode_name(0), "稳态协议");
        assert_eq!(matrix_mode_name(2), "稳态协议");
    }

    #[test]
    fn floor_names_use_chinese_numerals_for_four_floors() {
        assert_eq!(floor_name(1), "第一层");
        assert_eq!(floor_name(4), "第四层");
        assert_eq!(floor_name(5), "第5层");
    }

    #[test]
    fn buff_quality_colors_only_known_tiers() {
        assert!(quality_color(2).is_some());
        assert!(quality_color(3).is_some());
        assert!(quality_color(4).is_some());
        assert!(quality_color(5).is_some());
        assert!(quality_color(0).is_none());
        assert!(quality_color(1).is_none());
    }

    #[test]
    fn weekday_labels_cover_all_days() {
        assert_eq!(weekday_label(Weekday::Monday), "周一");
        assert_eq!(weekday_label(Weekday::Sunday), "周日");
    }

    #[test]
    fn tower_difficulty_selection_defaults_to_abyss_and_honors_choice() {
        let report = TowerReport {
            difficulty_list: Some(vec![
                TowerDifficulty {
                    difficulty: 4,
                    difficulty_name: "超载区".into(),
                    ..Default::default()
                },
                TowerDifficulty {
                    difficulty: 1,
                    difficulty_name: "稳定区".into(),
                    ..Default::default()
                },
                TowerDifficulty {
                    difficulty: 3,
                    difficulty_name: "深境区".into(),
                    ..Default::default()
                },
                TowerDifficulty {
                    difficulty: 2,
                    difficulty_name: "实验区".into(),
                    ..Default::default()
                },
            ]),
            ..Default::default()
        };
        let names: Vec<&str> = tower_difficulties(&report)
            .iter()
            .map(|item| item.difficulty_name.as_str())
            .collect();
        assert_eq!(names, vec!["稳定区", "实验区", "深境区", "超载区"]);
        assert_eq!(
            selected_tower_difficulty(&report, "").map(|item| item.difficulty_name.as_str()),
            Some("深境区")
        );
        assert_eq!(
            selected_tower_difficulty(&report, "超载区").map(|item| item.difficulty_name.as_str()),
            Some("超载区")
        );
        assert_eq!(
            selected_tower_difficulty(&report, "不存在").map(|item| item.difficulty_name.as_str()),
            Some("深境区")
        );
    }

    #[test]
    fn matrix_gold_counts_unique_roles_through_role_index() {
        let raw: serde_json::Value =
            serde_json::from_str(include_str!("../kurobbs/fixtures/role_data_real.json")).unwrap();
        let data = ww_launcher::kurobbs::battle::parse_role_data(&raw).unwrap();
        let index = RoleIndex::from_role_data(&data);
        let mode = MatrixMode {
            teams: vec![
                MatrixTeam {
                    role_list: vec![ww_launcher::kurobbs::battle::MatrixRole {
                        role_id: 1304,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                MatrixTeam {
                    role_list: vec![ww_launcher::kurobbs::battle::MatrixRole {
                        role_id: 1304,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(mode_gold(&mode, Some(&index)), 0);
        let empty = MatrixMode::default();
        assert_eq!(mode_gold(&empty, None), 0);
    }
}
