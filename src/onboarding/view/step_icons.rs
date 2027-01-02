use super::*;

impl LauncherView {
    pub(super) fn render_onboarding_icons(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let busy = self.icons_full_busy || self.stats_icons_busy;
        let result = self.icons_result.clone();
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(paragraph(
                t,
                "预下载角色、武器、信物、层背景与每日图标到本地缓存。完成后打开统计页无需等待网络。",
            ))
            .child(hint(
                t,
                "首次全量下载可能需要几分钟，可跳过并稍后在设置中补齐。",
            ));
        if let Some(summary) = self.icons_summary {
            let mut text = format!(
                "当前已缓存 {} 个 · 缺失 {} 个",
                summary.cached, summary.missing
            );
            if summary.failed > 0 {
                text.push_str(&format!(" · 失败 {}", summary.failed));
            }
            section = section.child(
                div()
                    .font_family(crate::app::data_font())
                    .text_size(px(12.5))
                    .text_color(t.text_secondary)
                    .child(text),
            );
        }
        section = section.child(div().flex().flex_row().items_center().gap(px(8.)).child(
            small_button(
                "onboarding-icons-download",
                if busy {
                    "正在下载图标…"
                } else {
                    "预下载图标资源"
                },
                ButtonKind::Filled,
                t,
                busy,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.start_icons_sync(cx);
                }),
            ),
        ));
        if busy {
            section = section.child(
                crate::components::soft_card(t)
                    .px(px(14.))
                    .py(px(11.))
                    .child(crate::components::icon_progress_bar(
                        t,
                        self.icons_progress.unwrap_or_default(),
                        self.wave_phase,
                        self.wave_motion_allowed(),
                        true,
                    )),
            );
        }
        if let Some(result) = result {
            section = section.child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(18.))
                    .text_color(t.text_secondary)
                    .child(result),
            );
        }
        section.into_any_element()
    }
}
