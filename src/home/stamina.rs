use super::stats_page::format_date_time;
use super::*;
use crate::app::Modal;
use crate::components::{ButtonKind, card, small_button, soft_card, tag};
use gpui_kit::{ObjectFit, img};
use ww_launcher::kurobbs::config::local_offset;
use ww_launcher::kurobbs::model::DailyData;

const NEAR_FULL_PERCENT: i64 = 80;
const SNAPSHOT_STALE_SECS: i64 = 24 * 3600;
const MODAL_PROGRESS_WIDTH: f32 = 388.0;
const MODAL_MINI_WIDTH: f32 = 194.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnergyLevel {
    Normal,
    NearFull,
    Full,
}

impl EnergyLevel {
    fn is_alert(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StaminaState {
    Loading,
    ConfigError,
    NotLoggedIn,
    SnapshotError,
    NoData,
    NoEnergy,
    Expired,
    Ready,
}

fn badge_visible(state: StaminaState) -> bool {
    matches!(state, StaminaState::Ready | StaminaState::Expired)
}

fn energy_level(cur: i64, total: i64) -> EnergyLevel {
    if total <= 0 {
        return EnergyLevel::Normal;
    }
    if cur >= total {
        return EnergyLevel::Full;
    }
    if cur.saturating_mul(100) >= total.saturating_mul(NEAR_FULL_PERCENT) {
        return EnergyLevel::NearFull;
    }
    EnergyLevel::Normal
}

fn tick_needed(cur: i64, total: i64, refresh_time_stamp: i64, now: i64) -> bool {
    if total <= 0 || cur >= total || refresh_time_stamp <= 0 {
        return false;
    }
    // 过期后保留两秒重绘窗口，确保截止时刻至少触发一次最终状态更新。
    now <= refresh_time_stamp.saturating_add(2)
}

fn energy_stale(cur: i64, total: i64, refresh_time_stamp: i64, fetched_at: i64, now: i64) -> bool {
    if total > 0 && cur < total && refresh_time_stamp > 0 && now > refresh_time_stamp {
        return true;
    }
    fetched_at > 0 && now.saturating_sub(fetched_at) > SNAPSHOT_STALE_SECS
}

struct StaminaMiniItem {
    label: String,
    value: String,
    remaining: Option<String>,
}

fn format_clock(local: &time::OffsetDateTime) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        local.hour(),
        local.minute(),
        local.second()
    )
}

fn refresh_time_text(target: i64, now: i64) -> String {
    if target <= 0 {
        return "回满时间：待同步".into();
    }
    if target <= now {
        return "回满时间：待刷新".into();
    }
    let (Some(target_local), Some(now_local)) = (local_offset(target), local_offset(now)) else {
        return "回满时间：—".into();
    };
    let day_diff = target_local.date().to_julian_day() - now_local.date().to_julian_day();
    let clock = format_clock(&target_local);
    match day_diff {
        0 => format!("回满时间：今天 {clock}"),
        1 => format!("回满时间：明天 {clock}"),
        _ => format!(
            "回满时间：{:02}-{:02} {clock}",
            u8::from(target_local.month()),
            target_local.day()
        ),
    }
}

fn remaining_text(target: i64, now: i64) -> Option<String> {
    if target <= 0 {
        return None;
    }
    let remaining = target.saturating_sub(now);
    if remaining <= 0 {
        return Some("待刷新".into());
    }
    let days = remaining / 86_400;
    if days >= 1 {
        return Some(format!("余 {days} 天"));
    }
    let hours = (remaining + 3_599) / 3_600;
    Some(format!("余 {hours} 时"))
}

fn stamina_mini_items(data: &DailyData, now: i64) -> Vec<StaminaMiniItem> {
    let mut items = Vec::new();
    if let Some(weekly) = &data.weekly_data {
        items.push(StaminaMiniItem {
            label: if weekly.name.trim().is_empty() {
                "战歌重奏".to_string()
            } else {
                weekly.name.trim().to_string()
            },
            value: format!("{}/{}", weekly.cur.max(0), weekly.total.max(0)),
            remaining: remaining_text(weekly.refresh_time_stamp, now),
        });
    }
    if let Some(pass) = data.battle_pass_data.first() {
        items.push(StaminaMiniItem {
            label: "先约电台".to_string(),
            value: format!("等级 {}", pass.cur.max(0)),
            remaining: None,
        });
    }
    if let Some(frame) = &data.weekly_frame_data {
        items.push(StaminaMiniItem {
            label: if frame.name.trim().is_empty() {
                "周度游历".to_string()
            } else {
                frame.name.trim().to_string()
            },
            value: format!("{}/{}", frame.cur.max(0), frame.total.max(0)),
            remaining: remaining_text(frame.refresh_time_stamp, now),
        });
    }
    if let Some(tower) = &data.tower_data {
        items.push(StaminaMiniItem {
            label: if tower.name.trim().is_empty() {
                "逆境深塔".to_string()
            } else {
                tower.name.trim().to_string()
            },
            value: format!("{}/{}", tower.cur.max(0), tower.total.max(0)),
            remaining: remaining_text(tower.refresh_time_stamp, now),
        });
    }
    if let Some(tower) = &data.slash_tower_data {
        items.push(StaminaMiniItem {
            label: if tower.name.trim().is_empty() {
                "冥歌海墟".to_string()
            } else {
                tower.name.trim().to_string()
            },
            value: format!("{}/{}", tower.cur.max(0), tower.total.max(0)),
            remaining: remaining_text(tower.refresh_time_stamp, now),
        });
    }
    if let Some(rouge) = &data.weekly_rouge_data {
        let label = rouge
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("千道门扉")
            .to_string();
        let value = match (rouge.cur, rouge.total) {
            (Some(cur), Some(total)) => format!("{}/{}", cur.max(0), total.max(0)),
            _ => rouge.value.clone().unwrap_or_else(|| "—".into()),
        };
        items.push(StaminaMiniItem {
            label,
            value,
            remaining: remaining_text(rouge.refresh_time_stamp.unwrap_or(0), now),
        });
    }
    if let Some(tower) = &data.new_tower_data {
        items.push(StaminaMiniItem {
            label: if tower.name.trim().is_empty() {
                "终焉矩阵".to_string()
            } else {
                tower.name.trim().to_string()
            },
            value: if tower.total > 0 {
                format!("{}/{}", tower.cur.max(0), tower.total)
            } else {
                tower.cur.max(0).to_string()
            },
            remaining: remaining_text(tower.refresh_time_stamp, now),
        });
    }
    items
}

fn stamina_mini_card(t: Palette, item: &StaminaMiniItem) -> gpui_kit::Div {
    soft_card(t)
        .w(px(MODAL_MINI_WIDTH))
        .p(px(9.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(item.label.clone()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .font_family(data_font())
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(item.value.clone()),
                )
                .when_some(item.remaining.clone(), |row, remaining| {
                    row.child(div().text_size(px(10.)).text_color(t.gold).child(remaining))
                }),
        )
}

impl LauncherView {
    fn stamina_state(&self, now: i64) -> StaminaState {
        let Some(stats) = &self.stats else {
            return StaminaState::Loading;
        };
        let view = &stats.kurobbs;
        if view.config_error.is_some() {
            return StaminaState::ConfigError;
        }
        if !view.logged_in {
            return StaminaState::NotLoggedIn;
        }
        if view.snapshot_error.is_some() {
            return StaminaState::SnapshotError;
        }
        let Some(data) = &view.data else {
            return StaminaState::NoData;
        };
        let energy = &data.energy_data;
        let cur = energy.cur.max(0);
        let total = energy.total.max(0);
        if total <= 0 {
            return StaminaState::NoEnergy;
        }
        if energy_stale(cur, total, energy.refresh_time_stamp, view.fetched_at, now) {
            return StaminaState::Expired;
        }
        StaminaState::Ready
    }

    pub(crate) fn home_stamina_tick_needed(&self) -> bool {
        let now = crate::stats::unix_now();
        self.stats.as_ref().is_some_and(|stats| {
            let Some(data) = &stats.kurobbs.data else {
                return false;
            };
            let energy = &data.energy_data;
            tick_needed(energy.cur, energy.total, energy.refresh_time_stamp, now)
        })
    }

    fn stamina_sync_button(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let busy = self.stats_sync_busy || self.stats_busy;
        let animate = !self.settings.reduce_motion;
        div()
            .id("home-stamina-sync")
            .h(px(26.))
            .px(px(6.))
            .rounded(px(7.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.))
            .when(!busy, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(t.accent.opacity(0.1)).text_color(t.accent))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.sync_kurobbs_stats(cx);
                    }))
            })
            .when(busy, |button| button.opacity(0.6))
            .child(panel_icon(
                AppIcon::Refresh,
                13.,
                t.text_muted,
                self.stats_sync_busy,
                animate,
            ))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child(if busy { "同步中…" } else { "同步" }),
            )
    }

    fn energy_icon(&self, size: f32) -> Option<gpui_kit::AnyElement> {
        let path = self.stats.as_ref()?.kurobbs.icon_path.as_ref()?.clone();
        Some(
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        )
    }

    fn store_icon(&self, size: f32) -> Option<gpui_kit::AnyElement> {
        let path = self
            .stats
            .as_ref()?
            .kurobbs
            .store_icon_path
            .as_ref()?
            .clone();
        Some(
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        )
    }

    fn stamina_signin_button(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let busy = self.stats_sign_in_busy;
        div()
            .id("home-stamina-signin")
            .h(px(26.))
            .px(px(6.))
            .rounded(px(7.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.))
            .when(!busy, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(t.accent.opacity(0.1)).text_color(t.accent))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.manual_sign_in(cx);
                    }))
            })
            .when(busy, |button| button.opacity(0.6))
            .child(panel_icon(AppIcon::Check, 13., t.text_muted, false, false))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child(if busy { "签到中…" } else { "签到" }),
            )
    }

    pub(crate) fn render_home_stamina_badge(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let now = crate::stats::unix_now();
        let state = self.stamina_state(now);
        if !badge_visible(state) {
            return None;
        }
        let icon = self.energy_icon(13.);
        let (label, color, border, bg, dot) = if state == StaminaState::Expired {
            (
                "--".to_string(),
                t.text_muted,
                t.border_soft,
                t.panel,
                false,
            )
        } else {
            let stats = self.stats.as_ref().expect("stamina state requires stats");
            let energy = &stats
                .kurobbs
                .data
                .as_ref()
                .expect("ready state has data")
                .energy_data;
            let cur = energy.cur.max(0);
            let total = energy.total.max(0);
            let level = energy_level(cur, total);
            let label = format!("{cur}/{total}");
            match level {
                EnergyLevel::Normal => (label, t.accent, t.border, t.panel, false),
                EnergyLevel::NearFull => (
                    label,
                    t.gold,
                    t.gold.opacity(0.55),
                    t.gold.opacity(0.12),
                    false,
                ),
                EnergyLevel::Full => (
                    label,
                    t.gold,
                    t.gold.opacity(0.75),
                    t.gold.opacity(0.18),
                    true,
                ),
            }
        };
        let text_color = if color == t.accent {
            t.text_secondary
        } else {
            color
        };
        Some(
            div()
                .id("home-stamina-badge")
                .h(px(30.))
                .px(px(11.))
                .rounded_full()
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .hover(move |style| style.bg(t.chip_hover).border_color(t.accent.opacity(0.6)))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.open_modal(Modal::Stamina, cx);
                }))
                .when_some(icon, |badge, icon| badge.child(icon))
                .child(
                    div()
                        .font_family(data_font())
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text_color)
                        .child(label),
                )
                .when(dot, |badge| {
                    badge.child(div().size(px(6.)).rounded_full().bg(color))
                })
                .into_any_element(),
        )
    }

    fn stamina_modal_actions(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        div().flex().flex_row().justify_end().child(small_button(
            "stamina-close",
            "关闭",
            ButtonKind::Outline,
            t,
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
        ))
    }

    fn stamina_progress_row(
        &self,
        t: Palette,
        label: &str,
        note: Option<&str>,
        cur: i64,
        total: i64,
        color: Hsla,
        icon: Option<gpui_kit::AnyElement>,
    ) -> gpui_kit::Div {
        let cur = cur.max(0);
        let total = total.max(0);
        let ratio = if total > 0 {
            (cur as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let value = if total > 0 {
            format!("{cur}/{total}")
        } else {
            cur.to_string()
        };
        let mut head = div().flex().flex_row().items_center().gap(px(8.));
        if let Some(icon) = icon {
            head = head.child(icon);
        }
        let mut label_box = div().flex().flex_col().child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(label.to_string()),
        );
        if let Some(note) = note {
            label_box = label_box.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(note.to_string()),
            );
        }
        head = head.child(label_box).child(div().flex_1()).child(
            div()
                .font_family(data_font())
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(value),
        );
        soft_card(t)
            .w_full()
            .p(px(11.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(head)
            .child(
                div()
                    .h(px(6.))
                    .w_full()
                    .rounded_full()
                    .bg(color.opacity(0.16))
                    .child(
                        div()
                            .h(px(6.))
                            .w(px(MODAL_PROGRESS_WIDTH * ratio))
                            .rounded_full()
                            .bg(color),
                    ),
            )
    }

    fn stamina_detail_body(
        &self,
        t: Palette,
        data: &DailyData,
        view: &super::stats_page::KurobbsView,
        stale: bool,
        now: i64,
    ) -> gpui_kit::Div {
        let energy = &data.energy_data;
        let cur = energy.cur.max(0);
        let total = energy.total.max(0);
        let level = energy_level(cur, total);
        let alert = level.is_alert();
        let title = if energy.name.trim().is_empty() {
            "结晶波片"
        } else {
            energy.name.trim()
        };
        let highlight = t.gold;
        let bar_color = if alert { highlight } else { t.accent };
        let role_name = if !data.role_name.trim().is_empty() {
            data.role_name.trim()
        } else {
            view.role_name.trim()
        };
        let uid = if !data.role_id.trim().is_empty() {
            data.role_id.trim()
        } else {
            view.role_id.trim()
        };
        let mut body = div().w_full().flex().flex_col().gap(px(10.));
        if !role_name.is_empty() || !uid.is_empty() {
            let mut identity = div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.));
            if !role_name.is_empty() {
                identity = identity.child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(role_name.to_string()),
                );
            }
            if !uid.is_empty() {
                identity = identity.child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.text_muted)
                        .child(format!("UID {uid}")),
                );
            }
            body = body.child(identity);
        }
        let liveness = &data.liveness_data;
        let sign_done = data.has_sign_in || view.signed_today;
        let liveness_full = liveness.total > 0 && liveness.cur >= liveness.total;
        body = body.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(8.))
                .child(tag(
                    t,
                    if sign_done {
                        "签到已完成"
                    } else {
                        "签到未完成"
                    },
                    if sign_done { t.success } else { t.gold },
                ))
                .child(tag(
                    t,
                    if liveness_full {
                        "活跃度已满"
                    } else {
                        "活跃度未满"
                    },
                    if liveness_full { t.success } else { t.gold },
                )),
        );
        if alert && !stale {
            let message = if level == EnergyLevel::Full {
                format!("{title}已满，记得清体力")
            } else {
                format!("{title}快满了（{cur}/{total}），记得清体力")
            };
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(icon(AppIcon::Warning, 13., highlight))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(highlight)
                            .child(message),
                    ),
            );
        }
        body = body.child(self.stamina_progress_row(
            t,
            title,
            None,
            cur,
            total,
            bar_color,
            self.energy_icon(20.),
        ));
        if let Some(store) = data
            .store_energy_data
            .as_ref()
            .filter(|store| store.total > 0)
        {
            let label = if store.name.trim().is_empty() {
                "结晶单质"
            } else {
                store.name.trim()
            };
            body = body.child(self.stamina_progress_row(
                t,
                label,
                Some("备用体力"),
                store.cur,
                store.total,
                t.success,
                self.store_icon(20.),
            ));
        }
        let liveness_label = if liveness.name.trim().is_empty() {
            "活跃度"
        } else {
            liveness.name.trim()
        };
        body = body.child(self.stamina_progress_row(
            t,
            liveness_label,
            None,
            liveness.cur,
            liveness.total,
            t.accent,
            None,
        ));
        let refresh_label = if total > 0 && cur >= total {
            "回满时间：已满".to_string()
        } else {
            refresh_time_text(energy.refresh_time_stamp, now)
        };
        let refresh_color = if alert { highlight } else { t.text_secondary };
        body = body.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .child(icon(AppIcon::Timer, 12., refresh_color))
                .child(
                    div()
                        .font_family(data_font())
                        .text_size(px(12.))
                        .font_weight(if alert {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(refresh_color)
                        .child(refresh_label),
                ),
        );
        if stale {
            body = body.child(
                div()
                    .rounded(px(10.))
                    .bg(t.gold.opacity(0.1))
                    .border_1()
                    .border_color(t.gold.opacity(0.35))
                    .px(px(10.))
                    .py(px(7.))
                    .text_size(px(11.5))
                    .line_height(px(18.))
                    .text_color(t.gold)
                    .child("体力数据已过期，请点击「同步」更新。"),
            );
        }
        let items = stamina_mini_items(data, now);
        if !items.is_empty() {
            body = body.child(
                div()
                    .pt(px(9.))
                    .border_t_1()
                    .border_color(t.border_soft)
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(items.iter().map(|item| stamina_mini_card(t, item))),
            );
        }
        if view.fetched_at > 0 {
            body = body.child(
                div()
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .child(format!("快照时间 {}", format_date_time(view.fetched_at))),
            );
        }
        body
    }

    pub(crate) fn render_modal_stamina(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let now = crate::stats::unix_now();
        let state = self.stamina_state(now);
        let view = self.stats.as_ref().map(|stats| &stats.kurobbs);
        let show_actions = matches!(
            state,
            StaminaState::Ready
                | StaminaState::Expired
                | StaminaState::NoData
                | StaminaState::NoEnergy
                | StaminaState::SnapshotError
        );
        let mut heading = panel_heading().child(
            panel_title(t)
                .when_some(self.energy_icon(15.), |title, icon| title.child(icon))
                .child("体力"),
        );
        if show_actions {
            heading = heading.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .child(self.stamina_signin_button(t, cx))
                    .child(self.stamina_sync_button(t, cx)),
            );
        }
        let mut content = div().w_full().flex().flex_col().gap(px(12.)).child(heading);
        match state {
            StaminaState::Loading => {
                content = content.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.text_muted)
                        .child("正在读取体力数据…"),
                );
            }
            StaminaState::ConfigError => {
                let error = view
                    .and_then(|view| view.config_error.clone())
                    .unwrap_or_default();
                content = content
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(20.))
                            .text_color(t.error)
                            .child(format!("库街区配置异常：{error}")),
                    )
                    .child(self.stamina_modal_actions(t, cx));
            }
            StaminaState::NotLoggedIn => {
                content = content
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(20.))
                            .text_color(t.text_muted)
                            .child("尚未登录库街区。"),
                    )
                    .child(self.stamina_modal_actions(t, cx));
            }
            StaminaState::SnapshotError => {
                let error = view
                    .and_then(|view| view.snapshot_error.clone())
                    .unwrap_or_default();
                content = content
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(20.))
                            .text_color(t.error)
                            .child(format!("库街区快照读取失败：{error}")),
                    )
                    .child(self.stamina_modal_actions(t, cx));
            }
            StaminaState::NoData => {
                content = content
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(20.))
                            .text_color(t.text_muted)
                            .child("已登录库街区，但还没有每日快照。点击「同步」拉取。"),
                    )
                    .child(self.stamina_modal_actions(t, cx));
            }
            StaminaState::NoEnergy => {
                content = content
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(20.))
                            .text_color(t.text_muted)
                            .child("快照里没有结晶波片数据，请稍后同步。"),
                    )
                    .child(self.stamina_modal_actions(t, cx));
            }
            StaminaState::Ready | StaminaState::Expired => {
                let stats = self.stats.as_ref().expect("stamina state requires stats");
                let view = &stats.kurobbs;
                if let Some(data) = &view.data {
                    content = content.child(self.stamina_detail_body(
                        t,
                        data,
                        view,
                        state == StaminaState::Expired,
                        now,
                    ));
                }
                content = content.child(self.stamina_modal_actions(t, cx));
            }
        }
        card(t)
            .w(px(460.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("体力详情"),
            )
            .child(content)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_time_reports_missing_and_expired_states() {
        assert_eq!(refresh_time_text(0, 1_000), "回满时间：待同步");
        assert_eq!(refresh_time_text(1_000, 1_000), "回满时间：待刷新");
        assert!(refresh_time_text(1_000 + 3_600, 1_000).starts_with("回满时间："));
    }

    #[test]
    fn remaining_text_marks_days_and_hours() {
        let now = 1_000_000;
        assert_eq!(
            remaining_text(now + 2 * 86_400 + 5, now),
            Some("余 2 天".into())
        );
        assert_eq!(remaining_text(now + 3 * 3_600, now), Some("余 3 时".into()));
        assert_eq!(remaining_text(now, now), Some("待刷新".into()));
        assert_eq!(remaining_text(0, now), None);
    }

    #[test]
    fn mini_items_cover_daily_widgets() {
        let data: DailyData =
            serde_json::from_str(include_str!("../kurobbs/fixtures/daily.json")).unwrap();
        let now = 1_767_225_600 - 2 * 86_400;
        let items = stamina_mini_items(&data, now);
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert!(labels.contains(&"周本"));
        assert!(labels.contains(&"先约电台"));
        assert!(labels.contains(&"周度游历"));
        assert!(labels.contains(&"逆境深塔"));
        assert!(labels.contains(&"冥歌海墟"));
        assert!(labels.iter().any(|label| label.starts_with("千道门扉")));
        let tower = items
            .iter()
            .find(|item| item.label == "逆境深塔")
            .expect("tower item");
        assert_eq!(tower.value, "24/30");
        assert_eq!(tower.remaining.as_deref(), Some("余 2 天"));
        let battle = items
            .iter()
            .find(|item| item.label == "先约电台")
            .expect("battle pass item");
        assert_eq!(battle.value, "等级 12");
    }

    #[test]
    fn tick_covers_the_expiry_boundary() {
        assert!(tick_needed(210, 240, 1_000, 999));
        assert!(tick_needed(210, 240, 1_000, 1_000));
        assert!(tick_needed(210, 240, 1_000, 1_002));
        assert!(!tick_needed(210, 240, 1_000, 1_003));
        assert!(!tick_needed(240, 240, 1_000, 1_000));
        assert!(!tick_needed(210, 240, 0, 1_000));
    }

    #[test]
    fn energy_level_marks_full_and_near_full() {
        assert_eq!(energy_level(240, 240), EnergyLevel::Full);
        assert_eq!(energy_level(192, 240), EnergyLevel::NearFull);
        assert_eq!(energy_level(191, 240), EnergyLevel::Normal);
        assert_eq!(energy_level(0, 0), EnergyLevel::Normal);
    }

    #[test]
    fn badge_hidden_without_login_or_ready_data() {
        assert!(!badge_visible(StaminaState::Loading));
        assert!(!badge_visible(StaminaState::ConfigError));
        assert!(!badge_visible(StaminaState::NotLoggedIn));
        assert!(!badge_visible(StaminaState::SnapshotError));
        assert!(!badge_visible(StaminaState::NoData));
        assert!(!badge_visible(StaminaState::NoEnergy));
        assert!(badge_visible(StaminaState::Ready));
        assert!(badge_visible(StaminaState::Expired));
    }

    #[test]
    fn stale_marks_expired_refresh_and_old_snapshot() {
        let day = SNAPSHOT_STALE_SECS;
        assert!(!energy_stale(210, 240, 1_000, 100, 999));
        assert!(energy_stale(210, 240, 1_000, 100, 1_003));
        assert!(!energy_stale(240, 240, 1_000, 100, 5_000));
        assert!(energy_stale(240, 240, 0, 100, 100 + day + 1));
        assert!(!energy_stale(240, 240, 0, 0, 1_000_000));
    }
}
