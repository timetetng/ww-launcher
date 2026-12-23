use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::icons::{AppIcon, icon};
use crate::theme::{Palette, extract_palette};

const SANS: &str = "Noto Sans CJK SC";
const DATA_FONT: &str = "JetBrainsMono NF";
const ROTATE_INTERVAL: Duration = Duration::from_secs(15);
const TIER_POPOVER_BOTTOM: f32 = 252.;

struct Wallpaper {
    title: &'static str,
    subtitle: &'static str,
    path: PathBuf,
    palette: Palette,
}

struct Server {
    name: &'static str,
    version: &'static str,
    color: Hsla,
}

struct Tier {
    key: &'static str,
    name: &'static str,
    feel: &'static str,
    size: &'static str,
}

fn asset(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(relative)
}

pub struct LauncherView {
    wallpapers: Vec<Wallpaper>,
    order: Vec<usize>,
    order_pos: usize,
    current: usize,
    paused: bool,
    servers: Vec<Server>,
    selected_server: usize,
    tiers: Vec<Tier>,
    tier_index: usize,
    tier_open: bool,
    note: String,
}

impl LauncherView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let specs = [
            ("夜潮", "原创默认 · 月升", "wallpapers/night.png"),
            ("翠潮", "原创默认 · 汐林", "wallpapers/jade.png"),
            ("余晖", "原创默认 · 熔金", "wallpapers/amber.png"),
        ];
        let wallpapers: Vec<Wallpaper> = specs
            .iter()
            .map(|(title, subtitle, rel)| {
                let path = asset(rel);
                let palette = extract_palette(&path);
                Wallpaper {
                    title,
                    subtitle,
                    path,
                    palette,
                }
            })
            .collect();

        let order: Vec<usize> = (0..wallpapers.len()).collect();

        let view = Self {
            wallpapers,
            order,
            order_pos: 0,
            current: 0,
            paused: false,
            servers: vec![
                Server {
                    name: "官服",
                    version: "3.8.0",
                    color: Hsla::from(rgba(0x8ED2FFFF)),
                },
                Server {
                    name: "B 服",
                    version: "3.8.0",
                    color: Hsla::from(rgba(0xFFA6BAFF)),
                },
                Server {
                    name: "国际服",
                    version: "3.8.0",
                    color: Hsla::from(rgba(0x75E4DCFF)),
                },
            ],
            selected_server: 0,
            tiers: vec![
                Tier {
                    key: "SD",
                    name: "标清",
                    feel: "流畅",
                    size: "预计 26.4 GB",
                },
                Tier {
                    key: "HD",
                    name: "高清",
                    feel: "均衡",
                    size: "预计 42.8 GB",
                },
                Tier {
                    key: "UHD",
                    name: "极致",
                    feel: "精细",
                    size: "预计 68.2 GB",
                },
            ],
            tier_index: 0,
            tier_open: false,
            note: "一切就绪。当前官服可直接进入游戏，也可先选择其他服务器。".into(),
        };

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(ROTATE_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    if !this.paused {
                        this.step_wallpaper(1);
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    fn step_wallpaper(&mut self, step: isize) {
        let len = self.order.len() as isize;
        if len == 0 {
            return;
        }
        let previous = self.current;
        self.order_pos = (self.order_pos as isize + step).rem_euclid(len) as usize;
        if self.order_pos == 0 {
            shuffle(&mut self.order);
            if self.order.len() > 1 && self.order[0] == previous {
                self.order.swap(0, 1);
            }
        }
        self.current = self.order[self.order_pos];
    }

    fn palette(&self) -> Palette {
        self.wallpapers[self.current].palette
    }

    fn select_server(&mut self, index: usize) {
        self.selected_server = index;
        let name = self.servers[index].name;
        self.note = format!("已选择{name}。视觉原型阶段尚未接入 ww-manager。");
    }

    fn select_tier(&mut self, index: usize) {
        self.tier_index = index;
        self.tier_open = false;
        let tier = &self.tiers[index];
        self.note = format!("已选择 {} · {} 画质档位。", tier.key, tier.name);
    }
}

fn shuffle(order: &mut [usize]) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    for i in (1..order.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
}

fn icon_button(
    id: &'static str,
    kind: AppIcon,
    icon_size: f32,
    palette: Palette,
    hover_bg: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .size(px(26.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(on_click)
        .child(icon(kind, icon_size, palette.text_secondary))
}

impl Render for LauncherView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.palette();
        let wallpaper = &self.wallpapers[self.current];
        let title = wallpaper.title;
        let subtitle = wallpaper.subtitle;
        let path = wallpaper.path.clone();
        let total = self.wallpapers.len();
        let position = self.current + 1;

        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.ink)
            .font_family(SANS)
            .text_color(t.text)
            .child(
                img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(rgba(0x00000000), 0.35),
                linear_color_stop(rgba(0x00000055), 1.0),
            )))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .px(px(26.))
                    .pt(px(20.))
                    .pb(px(22.))
                    .child(self.render_topbar(t, title, subtitle, total, position, cx))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_end()
                            .justify_between()
                            .gap(px(32.))
                            .child(self.render_status_card(t, cx))
                            .child(self.render_dock(t, cx)),
                    ),
            )
            .when(self.tier_open, |root| {
                root.child(
                    div()
                        .id("tier-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.tier_open = false;
                            cx.notify();
                        })),
                )
                .child(self.render_tier_popover(t, cx))
            })
    }
}

impl LauncherView {
    fn render_topbar(
        &self,
        t: Palette,
        title: &'static str,
        subtitle: &'static str,
        total: usize,
        position: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .h(px(52.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .relative()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(AppIcon::Orbit, 30., t.accent).absolute().inset_0())
                            .child(icon(AppIcon::Star, 22., t.gold)),
                    )
                    .child(
                        img(asset("brand/wuthering-waves-logo.png"))
                            .h(px(25.))
                            .w(px(38.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(div().w(px(1.)).h(px(15.)).bg(t.border))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_secondary)
                            .child("潮汐驾驶台"),
                    ),
            )
            .child(
                div()
                    .h(px(36.))
                    .px(px(6.))
                    .rounded_full()
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .child(icon_button(
                        "wp-prev",
                        AppIcon::ChevronLeft,
                        15.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.step_wallpaper(-1);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .px(px(4.))
                            .child(icon(AppIcon::Moon, 13., t.text_secondary))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.text_secondary)
                                    .child(format!("{title}  {subtitle}")),
                            )
                            .child(
                                div()
                                    .font_family(DATA_FONT)
                                    .text_size(px(12.))
                                    .text_color(t.text_muted)
                                    .child(format!("{position:02} / {total:02}")),
                            ),
                    )
                    .child(icon_button(
                        "wp-pause",
                        if self.paused {
                            AppIcon::Play
                        } else {
                            AppIcon::Pause
                        },
                        13.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.paused = !this.paused;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        "wp-next",
                        AppIcon::ChevronRight,
                        15.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.step_wallpaper(1);
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(10.))
                    .child(
                        div()
                            .h(px(30.))
                            .px(px(12.))
                            .rounded_full()
                            .bg(t.panel)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .child(div().size(px(6.)).rounded_full().bg(t.accent))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(t.text_secondary)
                                    .child("界面预览 · 模拟数据"),
                            ),
                    )
                    .child(
                        div()
                            .h(px(32.))
                            .rounded(px(12.))
                            .bg(t.panel)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(2.))
                            .child(
                                div()
                                    .id("win-min")
                                    .h(px(26.))
                                    .w(px(30.))
                                    .rounded(px(9.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.chip_hover))
                                    .on_click(|_: &ClickEvent, window, _| window.minimize_window())
                                    .child(icon(AppIcon::Minus, 14., t.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("win-close")
                                    .h(px(26.))
                                    .w(px(30.))
                                    .rounded(px(9.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgba(0x7B3631AA)))
                                    .on_click(|_: &ClickEvent, window, _| window.remove_window())
                                    .child(icon(AppIcon::Close, 14., t.text_secondary)),
                            ),
                    ),
            )
    }

    fn render_status_card(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tier = &self.tiers[self.tier_index];
        let server = &self.servers[self.selected_server];
        let version = server.version;
        div()
            .w(px(360.))
            .rounded(px(20.))
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .px(px(18.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(div().size(px(6.)).rounded_full().bg(t.accent))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(t.text_secondary)
                                    .child("当前在航"),
                            ),
                    )
                    .child(icon_button(
                        "refresh-status",
                        AppIcon::Refresh,
                        14.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            let server = &this.servers[this.selected_server];
                            this.note = format!(
                                "已刷新（模拟）· {} {} 就绪。",
                                server.name, server.version
                            );
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(40.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(46.))
                            .text_color(t.text)
                            .child(version),
                    )
                    .child(
                        div()
                            .id("tier-badge")
                            .h(px(28.))
                            .px(px(10.))
                            .rounded_full()
                            .bg(t.selected)
                            .border_1()
                            .border_color(t.selected_border)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.chip_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.tier_open = !this.tier_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.accent)
                                    .child(format!("{} · {}", tier.key, tier.feel)),
                            )
                            .child(icon(AppIcon::ChevronDown, 12., t.accent)),
                    ),
            )
            .child(div().h(px(1.)).w_full().bg(t.border_soft))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.5))
                    .text_color(t.text_muted)
                    .child("当前")
                    .child(div().text_color(t.accent).child(server.name))
                    .child("·")
                    .child("工具")
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_color(t.text_secondary)
                            .child("2.5.4"),
                    )
                    .child("·")
                    .child("最新")
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_color(t.accent)
                            .child(version),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(19.))
                    .text_color(t.text_muted)
                    .child(self.note.clone()),
            )
    }

    fn render_tier_popover(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .left(px(26.))
            .bottom(px(TIER_POPOVER_BOTTOM))
            .w(px(320.))
            .rounded(px(16.))
            .bg(t.panel_strong)
            .border_1()
            .border_color(t.border)
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .px(px(10.))
                    .pt(px(4.))
                    .pb(px(6.))
                    .text_size(px(11.))
                    .text_color(t.text_faint)
                    .child("选择画质档位"),
            )
            .children(self.tiers.iter().enumerate().map(|(index, tier)| {
                let selected = index == self.tier_index;
                div()
                    .id(format!("tier-{index}"))
                    .h(px(46.))
                    .px(px(10.))
                    .rounded(px(10.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .when(selected, |row| row.bg(t.selected))
                    .hover(|s| s.bg(t.chip_hover))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.select_tier(index);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(format!("{} · {}", tier.key, tier.name)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(format!("{} · {}", tier.feel, tier.size)),
                            ),
                    )
                    .child(
                        div()
                            .size(px(18.))
                            .rounded_full()
                            .border_1()
                            .border_color(if selected { t.accent } else { t.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |dot| {
                                dot.child(div().size(px(8.)).rounded_full().bg(t.accent))
                            }),
                    )
            }))
    }

    fn render_dock(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let server = &self.servers[self.selected_server];
        let server_name = server.name;
        let server_version = server.version;

        div()
            .w(px(460.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .rounded(px(20.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.border)
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.text_muted)
                            .child("选择服务器"),
                    )
                    .child(div().flex().flex_row().gap(px(8.)).children(
                        self.servers.iter().enumerate().map(|(index, s)| {
                            let selected = index == self.selected_server;
                            div()
                                .id(format!("server-{index}"))
                                .flex_1()
                                .rounded(px(12.))
                                .border_1()
                                .border_color(if selected {
                                    t.selected_border
                                } else {
                                    Hsla::from(rgba(0x00000000))
                                })
                                .when(selected, |card| card.bg(t.selected))
                                .p(px(10.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .cursor_pointer()
                                .hover(|style| {
                                    style.bg(if selected { t.selected } else { t.row_hover })
                                })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.select_server(index);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(div().size(px(6.)).rounded_full().bg(s.color))
                                        .child(
                                            div()
                                                .text_size(px(14.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text)
                                                .child(s.name),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family(DATA_FONT)
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .child(format!("最新 {}", s.version)),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(if selected { t.accent } else { t.text_faint })
                                        .child(if selected {
                                            "当前 · 直接启动"
                                        } else {
                                            "点击选择"
                                        }),
                                )
                        }),
                    )),
            )
            .child(
                div()
                    .h(px(60.))
                    .flex()
                    .flex_row()
                    .gap(px(10.))
                    .child(
                        div()
                            .id("tool-button")
                            .w(px(60.))
                            .h(px(60.))
                            .rounded(px(16.))
                            .bg(t.panel)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(3.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.chip_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.note = "视觉原型 · 工具面板尚未实现。".into();
                                cx.notify();
                            }))
                            .child(icon(AppIcon::ToolSliders, 16., t.text_secondary))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child("工具"),
                            ),
                    )
                    .child(
                        div()
                            .id("launch-button")
                            .flex_1()
                            .h(px(60.))
                            .rounded(px(18.))
                            .bg(t.accent)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .px(px(18.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.accent_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                let server = &this.servers[this.selected_server];
                                this.note = format!(
                                    "视觉原型 · 尚未接入 ww-manager，不会启动{}。",
                                    server.name
                                );
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .font_family(DATA_FONT)
                                            .text_size(px(11.))
                                            .text_color(t.on_accent.opacity(0.72))
                                            .child(format!("{server_name} · {server_version}")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.on_accent)
                                            .child("进入游戏"),
                                    ),
                            )
                            .child(
                                div()
                                    .size(px(34.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(t.on_accent.opacity(0.35))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(AppIcon::ArrowUpRight, 16., t.on_accent)),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .text_size(px(11.5))
                    .text_color(t.text_faint)
                    .child("启动后自动记录运行状态 · 更新永远不会锁住进入游戏"),
            )
    }
}
