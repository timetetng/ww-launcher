use super::*;

const NEAR_FULL_PERCENT: i64 = 80;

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

    #[allow(clippy::too_many_arguments)]
    fn stamina_panel(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
        border: Hsla,
        bg: Option<Hsla>,
        accent: Hsla,
        badge: Option<(&'static str, Hsla)>,
        show_sync: bool,
    ) -> gpui_kit::Div {
        let panel = rail_panel(t, border).flex().flex_col();
        let panel = if let Some(bg) = bg {
            panel.bg(bg)
        } else {
            panel
        };
        let mut title = panel_title(t)
            .child(icon(AppIcon::Timer, 15., accent))
            .child("体力");
        if let Some((label, color)) = badge {
            title = title.child(
                div()
                    .px(px(7.))
                    .py(px(1.))
                    .rounded_full()
                    .border_1()
                    .border_color(color.opacity(0.42))
                    .bg(color.opacity(0.14))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(label),
            );
        }
        let heading = panel_heading().child(title).when(show_sync, |heading| {
            heading.child(self.stamina_sync_button(t, cx))
        });
        panel.child(heading)
    }

    pub(super) fn render_home_stamina(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(stats) = &self.stats else {
            return self
                .stamina_panel(t, cx, t.border_soft, None, t.accent, None, false)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child("正在读取体力数据…"),
                );
        };
        let view = &stats.kurobbs;
        if let Some(error) = &view.config_error {
            return self
                .stamina_panel(t, cx, t.error.opacity(0.4), None, t.error, None, false)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .line_height(px(19.))
                        .text_color(t.error)
                        .child(format!("库街区配置异常：{error}")),
                )
                .child(panel_note(t, "前往「数据统计」页查看登录与同步说明。"));
        }
        if !view.logged_in {
            return self
                .stamina_panel(t, cx, t.border_soft, None, t.accent, None, false)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .line_height(px(19.))
                        .text_color(t.text_muted)
                        .child("尚未绑定库街区账号。前往「数据统计」页查看登录与同步方式。"),
                );
        }
        if let Some(error) = &view.snapshot_error {
            return self
                .stamina_panel(t, cx, t.error.opacity(0.4), None, t.error, None, true)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .line_height(px(19.))
                        .text_color(t.error)
                        .child(format!("库街区快照读取失败：{error}")),
                );
        }
        let Some(data) = &view.data else {
            return self
                .stamina_panel(t, cx, t.border_soft, None, t.accent, None, true)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .line_height(px(19.))
                        .text_color(t.text_muted)
                        .child("已登录库街区，但还没有每日快照。点击「同步」拉取。"),
                );
        };
        let energy = &data.energy_data;
        let cur = energy.cur.max(0);
        let total = energy.total.max(0);
        if total <= 0 {
            return self
                .stamina_panel(t, cx, t.border_soft, None, t.accent, None, true)
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .line_height(px(19.))
                        .text_color(t.text_muted)
                        .child("快照里没有结晶波片数据，请稍后同步。"),
                );
        }
        let level = energy_level(cur, total);
        let alert = level.is_alert();
        let now = crate::stats::unix_now();
        let countdown = countdown_label(cur, total, energy.refresh_time_stamp, now);
        let ratio = (cur as f32 / total as f32).clamp(0.0, 1.0);
        let bar_width = RAIL_INNER_WIDTH * ratio;
        let title = if energy.name.trim().is_empty() {
            "结晶波片"
        } else {
            energy.name.trim()
        };
        let highlight = t.gold;
        let border = if alert {
            highlight.opacity(if level == EnergyLevel::Full {
                0.62
            } else {
                0.42
            })
        } else {
            t.border_soft
        };
        let bg = match level {
            EnergyLevel::Full => Some(highlight.opacity(0.12)),
            EnergyLevel::NearFull => Some(highlight.opacity(0.06)),
            EnergyLevel::Normal => None,
        };
        let badge = match level {
            EnergyLevel::Full => Some(("已满", highlight)),
            EnergyLevel::NearFull => Some(("将满", highlight)),
            EnergyLevel::Normal => None,
        };
        let value_color = if alert { highlight } else { t.text };
        let countdown_color = if alert { highlight } else { t.text_secondary };
        let bar_color = if alert { highlight } else { t.accent };
        let role_name = if !data.role_name.trim().is_empty() {
            data.role_name.trim()
        } else {
            view.role_name.trim()
        };
        let mut panel = self
            .stamina_panel(
                t,
                cx,
                border,
                bg,
                if alert { highlight } else { t.accent },
                badge,
                true,
            )
            .child(
                div()
                    .mt(px(10.))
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
                                    .text_size(px(32.))
                                    .line_height(px(32.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(value_color)
                                    .child(cur.to_string()),
                            )
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(13.))
                                    .line_height(px(22.))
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
                                    .text_size(px(11.5))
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
                    .mt(px(8.))
                    .h(px(5.))
                    .w_full()
                    .rounded_full()
                    .bg(bar_color.opacity(0.16))
                    .child(
                        div()
                            .h(px(5.))
                            .w(px(bar_width))
                            .rounded_full()
                            .bg(bar_color),
                    ),
            );
        if alert {
            let message = if level == EnergyLevel::Full {
                format!("{title}已满，记得清体力")
            } else {
                format!("{title}快满了（{cur}/{total}），记得清体力")
            };
            panel = panel.child(
                div()
                    .mt(px(9.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(icon(AppIcon::Warning, 13., highlight))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(highlight)
                            .child(message),
                    ),
            );
        }
        let mut facts = div()
            .mt(px(9.))
            .pt(px(8.))
            .border_t_1()
            .border_color(t.border_soft)
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(px(8.));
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
                "结晶单质".to_string()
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
        panel.child(facts)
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
}
