use super::stats_page::format_date_time;
use super::*;
use crate::app::Modal;
use crate::components::{ButtonKind, card, small_button};
use gpui_kit::{ObjectFit, img};

const NEAR_FULL_PERCENT: i64 = 80;
const SNAPSHOT_STALE_SECS: i64 = 24 * 3600;
const MODAL_INNER_WIDTH: f32 = 412.0;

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

fn countdown_label(cur: i64, total: i64, refresh_time_stamp: i64, now: i64) -> String {
    if total > 0 && cur >= total {
        return "已满".into();
    }
    if refresh_time_stamp <= 0 {
        return "待同步".into();
    }
    let remaining = refresh_time_stamp.saturating_sub(now);
    if remaining <= 0 {
        return "待刷新".into();
    }
    let minutes = (remaining + 59) / 60;
    let hours = minutes / 60;
    let mins = minutes % 60;
    format!("回满 {hours:02}:{mins:02}")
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

    fn stamina_detail_body(
        &self,
        t: Palette,
        data: &ww_launcher::kurobbs::model::DailyData,
        view: &super::stats_page::KurobbsView,
        stale: bool,
        now: i64,
    ) -> gpui_kit::Div {
        let energy = &data.energy_data;
        let cur = energy.cur.max(0);
        let total = energy.total.max(0);
        let level = energy_level(cur, total);
        let alert = level.is_alert();
        let countdown = countdown_label(cur, total, energy.refresh_time_stamp, now);
        let ratio = (cur as f32 / total as f32).clamp(0.0, 1.0);
        let title = if energy.name.trim().is_empty() {
            "结晶波片"
        } else {
            energy.name.trim()
        };
        let highlight = t.gold;
        let value_color = if alert { highlight } else { t.text };
        let countdown_color = if alert { highlight } else { t.text_secondary };
        let bar_color = if alert { highlight } else { t.accent };
        let role_name = if !data.role_name.trim().is_empty() {
            data.role_name.trim()
        } else {
            view.role_name.trim()
        };
        let mut body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_end()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(36.))
                                    .line_height(px(36.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(value_color)
                                    .child(cur.to_string()),
                            )
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(14.))
                                    .line_height(px(24.))
                                    .text_color(t.text_muted)
                                    .child(format!("/{total}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .pb(px(4.))
                            .child(icon(AppIcon::Timer, 12., countdown_color))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(12.))
                                    .font_weight(if alert {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(countdown_color)
                                    .child(countdown),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(5.))
                    .w_full()
                    .rounded_full()
                    .bg(bar_color.opacity(0.16))
                    .child(
                        div()
                            .h(px(5.))
                            .w(px(MODAL_INNER_WIDTH * ratio))
                            .rounded_full()
                            .bg(bar_color),
                    ),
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
        let mut facts = div()
            .pt(px(9.))
            .border_t_1()
            .border_color(t.border_soft)
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(px(10.));
        if !role_name.is_empty() {
            facts = facts.child(home_fact(
                t,
                "角色",
                role_name.to_string(),
                t.text_secondary,
            ));
        }
        let liveness = &data.liveness_data;
        if liveness.total > 0 {
            let label = if liveness.name.trim().is_empty() {
                "活跃度".to_string()
            } else {
                liveness.name.trim().to_string()
            };
            facts = facts.child(home_fact(
                t,
                label,
                format!("{}/{}", liveness.cur, liveness.total),
                t.text_secondary,
            ));
        }
        if let Some(store) = data
            .store_energy_data
            .as_ref()
            .filter(|store| store.total > 0)
        {
            let label = if store.name.trim().is_empty() {
                "备用体力（结晶单质）".to_string()
            } else {
                store.name.trim().to_string()
            };
            facts = facts.child(home_fact(
                t,
                label,
                format!("{}/{}", store.cur, store.total),
                t.text_secondary,
            ));
        }
        body = body.child(facts);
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
        let show_sync = matches!(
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
        if show_sync {
            heading = heading.child(self.stamina_sync_button(t, cx));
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
    fn countdown_reports_full_and_remaining_time() {
        assert_eq!(countdown_label(240, 240, 0, 1_000), "已满");
        assert_eq!(
            countdown_label(210, 240, 1_000 + 3_600, 1_000),
            "回满 01:00"
        );
        assert_eq!(countdown_label(210, 240, 1_000 + 59, 1_000), "回满 00:01");
        assert_eq!(countdown_label(210, 240, 1_000, 1_000), "待刷新");
        assert_eq!(countdown_label(210, 240, 0, 1_000), "待同步");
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
