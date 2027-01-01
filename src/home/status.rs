use super::*;

impl LauncherView {
    pub(crate) fn render_home(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let home_progress = self.effective_progress();
        let show_logs = !self.logs.is_empty();
        let show_activity = show_logs || self.activity_engaged();
        let plan = &self.update_plan;
        let plan_ready = plan.available && plan.ready;
        let show_resume =
            home_progress.is_none() && self.pending_download.is_some() && self.resume_prompt_open;
        let uniform_blocked = self.incremental_busy.is_some()
            || self.game_job.is_some()
            || self.checkout_busy
            || self.tier_busy.is_some()
            || self.resume_busy
            || self.launching
            || self.stopping_game;
        let show_ready = home_progress.is_none()
            && !show_resume
            && plan_ready
            && self.plan_is_predownload()
            && !self.plan_dismissed
            && !uniform_blocked
            && !show_logs;

        let mut rail = div()
            .absolute()
            .left(px(24.))
            .bottom(px(24.))
            .w(px(RAIL_WIDTH))
            .flex()
            .flex_col()
            .gap(px(10.));

        rail = rail.child(self.render_home_stamina(t, cx));

        if let Some(progress) = home_progress {
            rail = rail.child(self.render_home_progress(t, &progress, cx));
        } else if show_resume {
            rail = rail.child(self.render_home_resume(t, cx));
        } else if show_ready {
            rail = rail.child(self.render_home_ready(t, cx));
        } else {
            rail = rail.child(self.render_home_status(t, cx));
            if show_activity {
                rail = rail.child(self.render_home_activity(t, cx));
            }
        }

        div().size_full().relative().child(rail).child(
            div()
                .absolute()
                .right(px(24.))
                .bottom(px(24.))
                .w(px(392.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.render_servers(t, cx))
                .child(self.render_launch_card(t, cx)),
        )
    }

    pub(super) fn render_home_status(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = self.status.as_ref();
        let loading = status.is_none() && self.backend_error.is_none();
        let ok = status.is_some();
        let game_missing = !loading
            && self
                .setup
                .as_ref()
                .is_some_and(|setup| !setup.game_exe_exists);
        let check = self.update_check.as_ref();
        let version = if ok {
            status
                .and_then(|status| status.game_version.clone())
                .filter(|version| !version.trim().is_empty())
                .or_else(|| {
                    self.servers
                        .get(self.selected_server)
                        .map(|server| server.version.clone())
                })
                .unwrap_or_else(|| "—".into())
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
        let active_tier = status
            .and_then(|status| status.active_tier.clone())
            .or_else(|| {
                self.resources.as_ref().and_then(|rows| {
                    rows.iter()
                        .find(|row| row.active)
                        .map(|row| row.tier.clone())
                })
            });
        let (tier_key, tier_name) = TIER_LABELS
            .iter()
            .find(|(key, _)| {
                active_tier
                    .as_deref()
                    .is_some_and(|tier| tier.eq_ignore_ascii_case(key))
            })
            .copied()
            .unwrap_or(("SD", "流畅"));
        let tier_text = if ok {
            format!("{tier_key} · {tier_name}")
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
        let latest_version = check.and_then(|check| check.game_latest_version.clone());
        let latest_known = latest_version
            .clone()
            .filter(|version| !version.trim().is_empty());
        let game_update_available = latest_known.as_deref().is_some_and(|latest| {
            crate::format::version_is_newer_dotted(latest, &version)
                || check.is_some_and(|check| check.game_update_available)
        });
        let version_text = if ok {
            if game_update_available {
                if let Some(latest) = latest_known.as_deref() {
                    format!("{version}→{latest}")
                } else {
                    version.clone()
                }
            } else {
                version.clone()
            }
        } else {
            version.clone()
        };
        let current_server = status
            .and_then(|status| status.server.as_deref())
            .and_then(|key| self.servers.iter().find(|server| server.key == key))
            .map(|server| server.name)
            .unwrap_or("—");
        let selected_name = self
            .servers
            .get(self.selected_server)
            .map(|server| server.name)
            .unwrap_or("未选择服务器");
        let tool_update = status.is_some_and(|status| status.update_available)
            || check.is_some_and(|check| check.tool_update_available);
        let tool_version = status
            .and_then(|status| status.tool_version.clone())
            .filter(|version| !version.trim().is_empty());
        let tool_latest = status
            .and_then(|status| status.latest_tool_version.clone())
            .filter(|version| !version.trim().is_empty())
            .or_else(|| {
                check
                    .and_then(|check| check.latest_tool_version.clone())
                    .filter(|version| !version.trim().is_empty())
            });
        let tool_text = if ok {
            match (&tool_version, &tool_latest) {
                (Some(current), Some(latest)) if tool_update => format!("{current}→{latest}"),
                (Some(current), _) => current.clone(),
                (None, _) => "—".into(),
            }
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
        let latest_text = if let Some(latest) = latest_known.as_deref() {
            latest.to_string()
        } else if self.update_check_busy {
            "检查中…".into()
        } else {
            "版本未知".into()
        };
        let latest_color = if game_update_available {
            t.gold
        } else if latest_known.is_some() {
            t.accent
        } else {
            t.text_muted
        };
        let disk = status
            .and_then(|status| status.disk_free_bytes)
            .map(format_bytes_u64)
            .unwrap_or_else(|| "—".into());
        let cache = status
            .and_then(|status| status.cache_bytes)
            .map(format_bytes_u64)
            .unwrap_or_else(|| "—".into());

        let note = if loading {
            "正在读取当前游戏、档位与工具状态…".to_string()
        } else if game_missing {
            "未检测到游戏本体：选择服务器与画质档位后点击「下载游戏」；Linux 上还需在「启动设置 → Linux 运行环境」安装 dwproton 与 Wine prefix。".to_string()
        } else if let Some(error) = self.backend_error.as_ref().filter(|_| !ok) {
            format!("状态读取失败：{error}")
        } else if !ok {
            "状态读取失败，请检查启动配置。".to_string()
        } else if self.launching {
            "启动游戏中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if self.stopping_game {
            "正在关闭游戏与相关后台进程…".to_string()
        } else if self.checkout_busy {
            let stage = self
                .checkout_target
                .as_deref()
                .and_then(|key| self.servers.iter().find(|server| server.key == key))
                .map(|server| format!("切换到{}", server.name))
                .unwrap_or_else(|| "切换服务器".into());
            format!("{stage}中… 若辅助工具长时间没有进展，会弹出启动保护提示。")
        } else if self.incremental_busy.is_some() {
            "处理游戏更新中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if let Some(tier) = &self.tier_busy {
            format!("处理{tier}画质档位中… 若辅助工具长时间没有进展，会弹出启动保护提示。")
        } else if self.game_job.is_some() {
            "处理中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if self.resume_busy {
            "继续下载中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if selected_name != current_server {
            format!("已选择{selected_name}。按右下按钮切换后进入游戏；当前在航{current_server}。")
        } else if status.is_some_and(|status| !status.incomplete.is_empty()) {
            "当前档位的更新尚未完成，可在工具里运行「校验修复」。".to_string()
        } else if latest_known.is_none() && !self.update_check_busy {
            format!("一切就绪。三服官方最新版本暂不可用，不影响当前{current_server}启动。")
        } else {
            format!("一切就绪。当前{current_server}可直接进入游戏；也可先选择其他服务器。")
        };

        let refresh_spin = self.status_busy;
        let animate = !self.settings.reduce_motion;
        let refresh_disabled = self.status_busy;

        rail_panel(t, t.border_soft)
            .flex()
            .flex_col()
            .child(
                panel_heading()
                    .child(
                        panel_title(t)
                            .child(div().size(px(6.)).rounded_full().bg(t.accent))
                            .child("当前在航"),
                    )
                    .child(
                        div()
                            .id("home-status-refresh")
                            .h(px(26.))
                            .px(px(6.))
                            .rounded(px(7.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .when(!refresh_disabled, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.bg(t.accent.opacity(0.1)).text_color(t.accent)
                                    })
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.refresh_status(cx);
                                        this.check_updates(cx);
                                    }))
                            })
                            .when(refresh_disabled, |button| button.opacity(0.6))
                            .child(panel_icon(
                                AppIcon::Refresh,
                                13.,
                                t.text_muted,
                                refresh_spin,
                                animate,
                            ))
                            .child(div().text_size(px(11.5)).text_color(t.text_muted).child(
                                if refresh_spin {
                                    "刷新中…"
                                } else {
                                    "刷新"
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(data_font())
                            .text_size(px(36.))
                            .line_height(px(37.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if game_update_available {
                                t.gold
                            } else {
                                t.text
                            })
                            .child(version_text),
                    )
                    .child(
                        div()
                            .id("home-tier-menu")
                            .h(px(26.))
                            .px(px(9.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(if ok {
                                t.accent.opacity(0.28)
                            } else {
                                t.border_soft
                            })
                            .bg(t.accent.opacity(if ok { 0.06 } else { 0.0 }))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .when(ok, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.bg(t.chip_hover).border_color(t.accent.opacity(0.7))
                                    })
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.tier_open = !this.tier_open;
                                        if this.tier_open && this.effective_path().is_some() {
                                            this.refresh_resources(cx);
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.accent_hover)
                                    .child(tier_text.clone()),
                            )
                            .when(ok, |button| {
                                button.child(icon(AppIcon::ChevronDown, 12., t.accent_hover))
                            }),
                    ),
            )
            .child(
                div()
                    .mt(px(10.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(t.border_soft)
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(home_fact(
                        t,
                        "当前",
                        current_server.to_string(),
                        t.text_secondary,
                    ))
                    .child(
                        div()
                            .size(px(3.))
                            .rounded_full()
                            .bg(t.text_muted.opacity(0.65)),
                    )
                    .child(home_fact(
                        t,
                        "工具",
                        tool_text,
                        if tool_update && ok {
                            t.gold
                        } else {
                            t.text_secondary
                        },
                    ))
                    .child(
                        div()
                            .size(px(3.))
                            .rounded_full()
                            .bg(t.text_muted.opacity(0.65)),
                    )
                    .child(home_fact(t, "最新", latest_text, latest_color)),
            )
            .child(panel_note(t, note))
            .child(
                div()
                    .mt(px(9.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .child(icon(AppIcon::HardDrive, 12., t.success))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child(disk),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .child(icon(AppIcon::Package, 12., t.gold))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child(cache),
                            ),
                    ),
            )
    }
}
