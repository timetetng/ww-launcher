use gpui_kit::prelude::*;
use gpui_kit::{
    ClickEvent, FontWeight, Hsla, div, px, rgba,
};

use crate::app::LauncherView;
use crate::components::{
    ButtonKind, button, card, glass, icon_text_button, section_title, soft_card, tag,
};
use crate::icons::{AppIcon, icon};
use crate::model::{CleanTarget, format_bytes};
use crate::theme::Palette;

impl LauncherView {
    pub(crate) fn render_clean(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(categories) = &self.clean_categories else {
            return div().size_full().flex().flex_col().gap(px(16.)).child(
                card(t)
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(t, "残留清理", "读取 ww-manager clean list"))
                    .child(div().text_size(px(13.)).text_color(t.text_muted).child(
                        if self.clean_busy {
                            "正在读取可清理项目…"
                        } else if self.effective_path().is_none() {
                            "请先设置游戏目录，再查看可清理内容。"
                        } else {
                            "暂无可展示的清理项，点击刷新重试。"
                        },
                    ))
                    .child(div().flex().child(icon_text_button(
                        "clean-refresh",
                        if self.clean_busy {
                            "读取中…"
                        } else {
                            "读取清理项"
                        },
                        AppIcon::Refresh,
                        ButtonKind::Tonal,
                        t,
                        self.clean_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_clean(cx)),
                    ))),
            );
        };
        let selected_count = categories
            .iter()
            .flat_map(|category| category.targets.iter())
            .filter(|target| self.selected_clean.contains(&target.key))
            .count();
        let selected_bytes: u64 = categories
            .iter()
            .flat_map(|category| category.targets.iter())
            .filter(|target| self.selected_clean.contains(&target.key))
            .map(|target| target.usage.exclusive)
            .sum();

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .id("clean-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(
                                card(t)
                                    .p(px(20.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.))
                                    .child(section_title(
                                        t,
                                        "清理概览",
                                        "清理选定缓存与残留；卸载游戏本体将在确认框中单独警告",
                                    ))
                                    .child(
                                        div().flex().flex_row().items_center().gap(px(18.)).child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(t.text_muted)
                                                .child(format!(
                                                    "共 {} 个分类，{} 个可清理项",
                                                    categories.len(),
                                                    categories
                                                        .iter()
                                                        .map(|c| c.targets.len())
                                                        .sum::<usize>()
                                                )),
                                        ),
                                    ),
                            )
                            .children(categories.iter().map(|category| {
                                card(t)
                                    .p(px(18.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.))
                                            .child(
                                                div()
                                                    .text_size(px(15.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text)
                                                    .child(category.label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(t.text_faint)
                                                    .child(category.description.clone()),
                                            ),
                                    )
                                    .when(category.targets.is_empty(), |body| {
                                        body.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(t.text_faint)
                                                .child("该分类下没有可清理项目。"),
                                        )
                                    })
                                    .children(
                                        category
                                            .targets
                                            .iter()
                                            .map(|target| self.clean_target_row(t, target, cx)),
                                    )
                            })),
                    ),
            )
            .child(self.render_clean_bottom(t, selected_count, selected_bytes, cx))
    }

    fn render_clean_bottom(
        &self,
        t: Palette,
        selected_count: usize,
        selected_bytes: u64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        glass(t)
            .id("clean-bottom-bar")
            .px(px(18.))
            .py(px(12.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("已选 {selected_count} 项")),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(format!("预计释放 {}", format_bytes(selected_bytes))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(icon_text_button(
                        "clean-refresh",
                        "刷新",
                        AppIcon::Refresh,
                        ButtonKind::Outline,
                        t,
                        self.clean_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_clean(cx)),
                    ))
                    .child(button(
                        "clean-delete",
                        if self.clean_busy {
                            "处理中…"
                        } else {
                            "清理所选"
                        },
                        ButtonKind::Danger,
                        t,
                        self.clean_busy || selected_count == 0,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.ask_clean_selected(cx);
                        }),
                    )),
            )
    }

    pub(crate) fn clean_target_row(
        &self,
        t: Palette,
        target: &CleanTarget,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let selectable = !target.empty && target.blocked.is_none();
        let selected = self.selected_clean.contains(&target.key);
        let key = target.key.clone();
        let detail = if target.detail.is_empty() {
            format!(
                "逻辑占用 {} · 可释放 {}",
                format_bytes(target.usage.logical),
                format_bytes(target.usage.exclusive)
            )
        } else {
            target.detail.clone()
        };
        soft_card(t)
            .px(px(14.))
            .py(px(11.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .when(!selectable, |row| row.opacity(0.55))
            .child(
                div()
                    .id(format!("clean-check-{}", target.key))
                    .size(px(22.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border })
                    .bg(if selected {
                        t.accent
                    } else {
                        Hsla::from(rgba(0x00000000))
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selectable, |checkbox| {
                        checkbox
                            .cursor_pointer()
                            .hover(move |style| {
                                let style = style.border_color(t.accent.opacity(0.7));
                                if selected {
                                    style.bg(t.accent_hover)
                                } else {
                                    style.bg(t.row_hover)
                                }
                            })
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    if let Some(index) =
                                        this.selected_clean.iter().position(|item| item == &key)
                                    {
                                        this.selected_clean.remove(index);
                                    } else {
                                        this.selected_clean.push(key.clone());
                                    }
                                    cx.notify();
                                },
                            ))
                    })
                    .when(selected, |checkbox| {
                        checkbox.child(icon(AppIcon::Check, 14., t.on_accent))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(target.label.clone()),
                            )
                            .when(target.active, |row| row.child(tag(t, "使用中", t.accent)))
                            .when(target.cleanup == "uninstall", |row| {
                                row.child(tag(t, "会卸载游戏本体", t.error))
                            })
                            .when_some(target.blocked.clone(), |row, reason| {
                                row.child(tag(t, reason, t.error))
                            })
                            .when(target.empty, |row| {
                                row.child(tag(t, "无缓存", t.text_faint))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(detail),
                    )
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child(target.key.clone()),
                    ),
            )
    }
}
