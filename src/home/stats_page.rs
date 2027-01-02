//! 数据统计页面：本地游戏时长、抽卡记录与库街区每日快照概览。

use std::path::PathBuf;
use std::thread;

use super::*;
use crate::app::UiMessage;
use crate::components::{
    ButtonKind, card, icon_text_button, paint_polyline, progress_bar, section_title, soft_card, tag,
};
use crate::stats::{self, Summary, SystemTimeZone};
use ww_launcher::gacha::cache::load_cache;
use ww_launcher::gacha::model::is_character_limited;
use ww_launcher::gacha::stats::{GachaSummary, summarize as summarize_gacha};
use ww_launcher::kurobbs::config::{
    DailySnapshot, config_path as kurobbs_config_path, load_config as load_kurobbs_config,
    load_sign_in_record, load_snapshot, local_date_string, sign_in_path, signed_on, snapshot_path,
};
use ww_launcher::kurobbs::icon::{energy_icon_url, ensure_icon_cached, store_energy_icon_url};
use ww_launcher::kurobbs::model::DailyData;

#[derive(Clone)]
pub struct RecentFive {
    pub name: String,
    pub pool: String,
    pub time: String,
    pub pity: u32,
    pub is_up: bool,
    pub guaranteed: bool,
}

#[derive(Clone)]
pub struct GachaView {
    pub summary: GachaSummary,
    pub recent: Vec<RecentFive>,
    pub path: PathBuf,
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
}

#[derive(Clone)]
pub struct StatsSnapshot {
    pub local: Result<Summary, String>,
    pub gacha: Result<Option<GachaView>, String>,
    pub kurobbs: KurobbsView,
}

fn gacha_cache_path() -> PathBuf {
    crate::runtime::data_home()
        .join("ww-launcher")
        .join("gacha")
        .join("gacha_logs.json.gz")
}

fn load_gacha() -> Result<Option<GachaView>, String> {
    let path = gacha_cache_path();
    if !path.exists() {
        return Ok(None);
    }
    let cache = load_cache(&path).map_err(|error| error.to_string())?;
    let summary = summarize_gacha(&cache.data);
    let mut recent: Vec<RecentFive> = summary
        .pools
        .iter()
        .flat_map(|pool| {
            pool.five_stars.iter().map(|five| RecentFive {
                name: five.name.clone(),
                pool: pool.pool.clone(),
                time: five.time.clone(),
                pity: five.pity,
                is_up: five.is_up,
                guaranteed: five.guaranteed,
            })
        })
        .collect();
    recent.sort_by(|left, right| right.time.cmp(&left.time));
    recent.truncate(10);
    Ok(Some(GachaView {
        summary,
        recent,
        path,
    }))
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
    };
    let role_id = match load_kurobbs_config(&config_path) {
        Ok(Some(config)) => {
            view.logged_in = config.has_token();
            view.role_name = config.role_name.clone();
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
    view
}

fn load_local_summary(now: i64) -> Result<Summary, String> {
    let _ = stats::recover_stale(now);
    let path = stats::sessions_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("无法读取 {}：{error}", path.display())),
    };
    let sessions = stats::parse_sessions_text(&text);
    Ok(stats::summarize(&sessions, now, &SystemTimeZone))
}

fn load_stats_snapshot() -> StatsSnapshot {
    let now = stats::unix_now();
    StatsSnapshot {
        local: load_local_summary(now),
        gacha: load_gacha(),
        kurobbs: load_kurobbs(),
    }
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

pub(super) fn format_date_time(epoch: i64) -> String {
    if epoch <= 0 {
        return "—".into();
    }
    let Ok(utc) = time::OffsetDateTime::from_unix_timestamp(epoch) else {
        return "—".into();
    };
    let offset = time::UtcOffset::local_offset_at(utc).unwrap_or(time::UtcOffset::UTC);
    let local = utc.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    )
}

fn format_percent(rate: f64) -> String {
    format!("{:.2}%", rate * 100.0)
}

fn metric_tile(t: Palette, label: &'static str, value: String, color: Hsla) -> gpui_kit::Div {
    soft_card(t)
        .flex_1()
        .min_w(px(150.))
        .p(px(14.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(label),
        )
        .child(
            div()
                .font_family(data_font())
                .text_size(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(value),
        )
}

fn section_card(
    t: Palette,
    title: &'static str,
    subtitle: impl Into<gpui_kit::SharedString>,
) -> gpui_kit::Div {
    let subtitle: gpui_kit::SharedString = subtitle.into();
    rail_panel(t, t.border_soft)
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(panel_heading().child(panel_title(t).child(title)))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(subtitle),
        )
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

    pub(crate) fn sync_kurobbs_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_sync_busy || self.stats_busy {
            return;
        }
        self.stats_sync_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = run_kurobbs_cli("daily");
            let _ = tx.send(UiMessage::KurobbsSync(result));
        });
        cx.notify();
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

    pub(crate) fn render_stats(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.render_stats_header(t, cx))
            .child(self.render_local_stats(t))
            .child(self.render_gacha_stats(t))
            .child(self.render_kurobbs_stats(t, cx))
    }

    fn render_stats_header(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        card(t)
            .p(px(20.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(section_title(
                t,
                "数据统计",
                "本地游戏时长、抽卡记录与库街区每日数据概览",
            ))
            .child(icon_text_button(
                "stats-refresh",
                if self.stats_busy {
                    "读取中…"
                } else {
                    "刷新"
                },
                AppIcon::Refresh,
                ButtonKind::Outline,
                t,
                self.stats_busy,
                cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_stats(cx)),
            ))
    }

    fn render_local_stats(&self, t: Palette) -> gpui_kit::Div {
        let section = section_card(t, "本地游戏时长", "根据本地会话记录按系统时区聚合");
        let Some(snapshot) = &self.stats else {
            return section.child(div().text_size(px(12.5)).text_color(t.text_muted).child(
                if self.stats_busy {
                    "正在读取本地统计…"
                } else {
                    "尚未读取本地统计，点击上方刷新。"
                },
            ));
        };
        let summary = match &snapshot.local {
            Ok(summary) => summary,
            Err(error) => {
                return section.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.error)
                        .child(format!("时长统计读取失败：{error}")),
                );
            }
        };
        if summary.launches == 0 {
            return section.child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_muted)
                    .child("还没有本地游戏时长记录。通过启动器启动一次游戏后会自动累计。"),
            );
        }
        let mut body = section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(metric_tile(
                        t,
                        "总时长",
                        format_duration(summary.total_secs),
                        t.accent,
                    ))
                    .child(metric_tile(
                        t,
                        "今日",
                        format_duration(summary.today_secs),
                        t.text,
                    ))
                    .child(metric_tile(
                        t,
                        "本周",
                        format_duration(summary.week_secs),
                        t.text,
                    ))
                    .child(metric_tile(
                        t,
                        "本月",
                        format_duration(summary.month_secs),
                        t.text,
                    )),
            )
            .child(
                soft_card(t)
                    .p(px(12.))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(18.))
                    .child(home_fact(
                        t,
                        "连续天数",
                        format!("{} 天", summary.streak_days),
                        t.gold,
                    ))
                    .child(home_fact(
                        t,
                        "启动次数",
                        format!("{} 次", summary.launches),
                        t.text,
                    ))
                    .child(home_fact(
                        t,
                        "平均单次",
                        format_duration(summary.average_secs),
                        t.text,
                    ))
                    .child(home_fact(
                        t,
                        "最长单次",
                        format_duration(summary.longest_secs),
                        t.accent,
                    )),
            );
        if summary.recent.len() >= 2 {
            body = body.child(render_recent_sparkline(t, summary));
        }
        body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child("最近会话"),
                )
                .children(summary.recent.iter().map(|session| {
                    let tier: Option<String> = session.tier.as_deref().map(|tier| {
                        match tier.to_ascii_lowercase().as_str() {
                            "sd" => "SD".to_string(),
                            "hd" => "HD".to_string(),
                            "uhd" => "UHD".to_string(),
                            other => other.to_string(),
                        }
                    });
                    soft_card(t)
                        .px(px(12.))
                        .py(px(9.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            div()
                                .font_family(data_font())
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .child(format_date_time(session.start)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .when_some(tier, |row, tier| row.child(tag(t, tier, t.accent)))
                                .when(session.unclean, |row| {
                                    row.child(tag(t, "未正常结束", t.error))
                                })
                                .child(
                                    div()
                                        .font_family(data_font())
                                        .text_size(px(12.))
                                        .text_color(t.text)
                                        .child(format_duration(session.duration_secs)),
                                ),
                        )
                })),
        )
    }

    fn render_gacha_stats(&self, t: Palette) -> gpui_kit::Div {
        let section = section_card(t, "抽卡统计", "读取本地抽卡缓存并按卡池汇总");
        let Some(snapshot) = &self.stats else {
            return section.child(div().text_size(px(12.5)).text_color(t.text_muted).child(
                if self.stats_busy {
                    "正在读取抽卡缓存…"
                } else {
                    "尚未读取抽卡统计，点击上方刷新。"
                },
            ));
        };
        let view = match &snapshot.gacha {
            Ok(Some(view)) => view,
            Ok(None) => {
                return section.child(div().text_size(px(12.5)).text_color(t.text_muted).child(
                    format!(
                        "暂无本地抽卡缓存（{}）。导入抽卡记录后会在这里显示统计。",
                        gacha_cache_path().display()
                    ),
                ));
            }
            Err(error) => {
                return section.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.error)
                        .child(format!("抽卡缓存读取失败：{error}")),
                );
            }
        };
        if view.summary.total == 0 {
            return section.child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_muted)
                    .child(format!("抽卡缓存为空（{}）。", view.path.display())),
            );
        }
        let summary = &view.summary;
        let loss_rate = summary
            .loss_rate
            .map(format_percent)
            .unwrap_or_else(|| "—".into());
        let mut body = section.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(10.))
                .child(metric_tile(t, "总抽数", summary.total.to_string(), t.text))
                .child(metric_tile(
                    t,
                    "五星数",
                    summary.rank_s_count.to_string(),
                    t.gold,
                ))
                .child(metric_tile(
                    t,
                    "出金率",
                    format_percent(summary.five_star_rate),
                    t.accent,
                ))
                .child(metric_tile(
                    t,
                    "平均出金抽数",
                    format!("{:.2}", summary.avg),
                    t.text,
                ))
                .child(metric_tile(t, "UP 歪率", loss_rate, t.text)),
        );
        let guarantee_rows: Vec<(&str, bool, u32)> = summary
            .pools
            .iter()
            .filter(|pool| is_character_limited(&pool.pool) && pool.total > 0)
            .map(|pool| (pool.pool.as_str(), pool.next_is_guaranteed, pool.remain))
            .collect();
        if !guarantee_rows.is_empty() {
            body =
                body.child(
                    soft_card(t)
                        .p(px(12.))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(18.))
                        .children(guarantee_rows.into_iter().map(
                            |(pool, next_guaranteed, remain)| {
                                home_fact(
                                    t,
                                    pool.to_string(),
                                    format!(
                                        "{} · 已垫 {remain} 抽",
                                        if next_guaranteed {
                                            "大保底"
                                        } else {
                                            "小保底"
                                        }
                                    ),
                                    if next_guaranteed {
                                        t.gold
                                    } else {
                                        t.text_secondary
                                    },
                                )
                            },
                        )),
                );
        }
        if !view.recent.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_secondary)
                            .child("最近出金"),
                    )
                    .children(view.recent.iter().map(|five| {
                        soft_card(t)
                            .px(px(12.))
                            .py(px(9.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_family(data_font())
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child(five.time.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(five.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child(five.pool.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .when(five.guaranteed, |row| {
                                        row.child(tag(t, "大保底", t.gold))
                                    })
                                    .child(if five.is_up {
                                        tag(t, "UP", t.accent)
                                    } else {
                                        tag(t, "歪", t.error)
                                    })
                                    .child(
                                        div()
                                            .font_family(data_font())
                                            .text_size(px(11.5))
                                            .text_color(t.text_secondary)
                                            .child(format!("{} 抽", five.pity)),
                                    ),
                            )
                    })),
            );
        }
        body
    }

    fn render_kurobbs_stats(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let section = section_card(t, "库街区", "读取本地库街区每日快照");
        let Some(snapshot) = &self.stats else {
            return section.child(div().text_size(px(12.5)).text_color(t.text_muted).child(
                if self.stats_busy {
                    "正在读取库街区快照…"
                } else {
                    "尚未读取库街区快照，点击上方刷新。"
                },
            ));
        };
        let view = &snapshot.kurobbs;
        if let Some(error) = &view.config_error {
            return section.child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.error)
                    .child(format!("库街区配置读取失败：{error}")),
            );
        }
        if !view.logged_in {
            return section.child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(20.))
                    .text_color(t.text_muted)
                    .child("尚未登录库街区。请先在终端运行 ww-launcher kurobbs login 完成登录，再回到这里点击刷新。"),
            );
        }
        let sync_button = icon_text_button(
            "stats-kurobbs-sync",
            if self.stats_sync_busy {
                "同步中…"
            } else {
                "同步每日数据"
            },
            AppIcon::Refresh,
            ButtonKind::Outline,
            t,
            self.stats_sync_busy || self.stats_busy,
            cx.listener(|this, _: &ClickEvent, _, cx| this.sync_kurobbs_stats(cx)),
        );
        if let Some(error) = &view.snapshot_error {
            return section
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.error)
                        .child(format!("库街区快照读取失败：{error}")),
                )
                .child(div().flex().child(sync_button));
        }
        let Some(data) = &view.data else {
            return section
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.text_muted)
                        .child("已登录库街区，但还没有每日快照。点击「同步每日数据」拉取。"),
                )
                .child(div().flex().child(sync_button));
        };
        let role_name = if data.role_name.trim().is_empty() {
            if view.role_name.trim().is_empty() {
                "库街区账号".to_string()
            } else {
                view.role_name.clone()
            }
        } else {
            data.role_name.clone()
        };
        let mut body = section.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(18.))
                .child(home_fact(t, "角色", role_name, t.text))
                .child(home_fact(
                    t,
                    "快照时间",
                    format_date_time(view.fetched_at),
                    t.text_secondary,
                ))
                .when(!data.sign_in_txt.trim().is_empty(), |row| {
                    row.child(home_fact(t, "签到", data.sign_in_txt.clone(), t.accent))
                }),
        );
        body = body.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(10.))
                .child(self.daily_progress(
                    t,
                    if data.energy_data.name.trim().is_empty() {
                        "结晶波片"
                    } else {
                        data.energy_data.name.as_str()
                    },
                    data.energy_data.cur,
                    data.energy_data.total,
                    None,
                ))
                .child(self.daily_progress(
                    t,
                    if data.liveness_data.name.trim().is_empty() {
                        "活跃度"
                    } else {
                        data.liveness_data.name.as_str()
                    },
                    data.liveness_data.cur,
                    data.liveness_data.total,
                    None,
                )),
        );
        let mut extra_progress = Vec::new();
        if let Some(store) = &data.store_energy_data {
            extra_progress.push(self.daily_progress(
                t,
                &store.name,
                store.cur,
                store.total,
                store.time_pre_desc.as_deref(),
            ));
        }
        if let Some(tower) = &data.tower_data {
            extra_progress.push(self.daily_progress(
                t,
                &tower.name,
                tower.cur,
                tower.total,
                tower.time_pre_desc.as_deref(),
            ));
        }
        if let Some(slash) = &data.slash_tower_data {
            extra_progress.push(self.daily_progress(
                t,
                &slash.name,
                slash.cur,
                slash.total,
                slash.time_pre_desc.as_deref(),
            ));
        }
        if let Some(weekly) = &data.weekly_data {
            extra_progress.push(self.daily_progress(
                t,
                &weekly.name,
                weekly.cur,
                weekly.total,
                weekly.time_pre_desc.as_deref(),
            ));
        }
        if let Some(rouge) = &data.weekly_rouge_data {
            extra_progress.push(self.daily_progress(
                t,
                rouge.name.as_deref().unwrap_or("千道门扉的异想"),
                rouge.cur.unwrap_or(0),
                rouge.total.unwrap_or(0),
                rouge.time_pre_desc.as_deref(),
            ));
        }
        if let Some(frame) = &data.weekly_frame_data {
            extra_progress.push(self.daily_progress(
                t,
                &frame.name,
                frame.cur,
                frame.total,
                frame.time_pre_desc.as_deref(),
            ));
        }
        if !extra_progress.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(10.))
                    .children(extra_progress),
            );
        }
        if let Some(pass) = data.battle_pass_data.first() {
            body = body.child(
                soft_card(t)
                    .p(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(home_fact(
                        t,
                        pass.name.clone(),
                        format!("{}/{}", pass.cur, pass.total),
                        t.text,
                    )),
            );
        }
        body.child(div().flex().child(sync_button))
    }

    fn daily_progress(
        &self,
        t: Palette,
        label: &str,
        cur: i64,
        total: i64,
        desc: Option<&str>,
    ) -> gpui_kit::Div {
        let view = ProgressView {
            kind: None,
            label: label.to_string(),
            completed: cur as f64,
            total: (total > 0).then_some(total as f64),
            speed: None,
            seq: 0,
            file: None,
            action: None,
            downloading: Some(false),
        };
        soft_card(t)
            .flex_1()
            .min_w(px(220.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.text_secondary)
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .font_family(data_font())
                            .text_size(px(11.5))
                            .text_color(t.text)
                            .child(format!("{cur}/{total}")),
                    ),
            )
            .child(progress_bar(
                t,
                Some(&view),
                self.wave_phase,
                self.progress_style(),
                self.wave_motion_allowed(),
                true,
                false,
            ))
            .when_some(desc.filter(|text| !text.trim().is_empty()), |card, text| {
                card.child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.text_muted)
                        .child(text.to_string()),
                )
            })
    }
}

fn render_recent_sparkline(t: Palette, summary: &Summary) -> gpui_kit::Div {
    let durations: Vec<f32> = summary
        .recent
        .iter()
        .rev()
        .map(|session| session.duration_secs as f32)
        .collect();
    let max = durations.iter().copied().fold(0.0_f32, f32::max).max(1.0);
    let accent = t.accent;
    let track = t.border_soft;
    div()
        .relative()
        .w_full()
        .h(px(56.))
        .rounded(px(10.))
        .bg(t.soft_bg)
        .overflow_hidden()
        .child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let width = bounds.size.width.as_f32();
                    let height = bounds.size.height.as_f32();
                    if width <= 0.0 || height <= 0.0 || durations.len() < 2 {
                        return;
                    }
                    let pad = 8.0;
                    let left = pad;
                    let right = (width - pad).max(left + 1.0);
                    let bottom = (height - pad).max(pad + 1.0);
                    let top = pad;
                    let origin = bounds.origin;
                    let to_point =
                        |x: f32, y: f32| gpui_kit::point(origin.x + px(x), origin.y + px(y));
                    paint_polyline(
                        &[to_point(left, bottom), to_point(right, bottom)],
                        1.0,
                        track,
                        window,
                    );
                    let count = durations.len();
                    let points: Vec<_> = durations
                        .iter()
                        .enumerate()
                        .map(|(index, duration)| {
                            let x = left + (right - left) * index as f32 / (count - 1) as f32;
                            let ratio = (duration / max).clamp(0.0, 1.0);
                            let y = bottom - (bottom - top) * ratio;
                            to_point(x, y)
                        })
                        .collect();
                    paint_polyline(&points, 2.0, accent, window);
                },
            )
            .size_full(),
        )
}
