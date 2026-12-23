use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};

use crate::icons::{AppIcon, icon};
use crate::theme::{Palette, extract_palette};

const SANS: &str = "Noto Sans CJK SC";
const DATA_FONT: &str = "JetBrainsMono NF";
const ROTATE_INTERVAL: Duration = Duration::from_secs(15);
const BACKEND_POLL_INTERVAL: Duration = Duration::from_millis(80);
const TIER_POPOVER_BOTTOM: f32 = 252.;
const SERVERS: [(&str, &str, u32); 3] = [
    ("cn", "官服", 0x8ED2FFFF),
    ("bilibili", "B 服", 0xFFA6BAFF),
    ("global", "国际服", 0x75E4DCFF),
];

struct Wallpaper {
    title: &'static str,
    subtitle: &'static str,
    path: PathBuf,
    palette: Palette,
}

struct Server {
    name: &'static str,
    version: String,
    color: Hsla,
}

#[derive(Clone, Default)]
struct RealStatus {
    game_dir: Option<String>,
    server: Option<String>,
    game_version: Option<String>,
    active_tier: Option<String>,
    tool_version: Option<String>,
    latest_tool_version: Option<String>,
    update_available: bool,
    disk_free_bytes: Option<u64>,
    cache_bytes: Option<u64>,
    incomplete: usize,
}

#[derive(Clone)]
struct ProgressView {
    label: String,
    completed: f64,
    total: Option<f64>,
}

enum UiMessage {
    Status(Result<Value, BackendError>),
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
    backend: Option<BackendClient>,
    backend_error: Option<String>,
    status: Option<RealStatus>,
    status_busy: bool,
    ui_tx: Sender<UiMessage>,
    last_log: Option<String>,
    progress: Option<ProgressView>,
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
        let (ui_tx, ui_rx) = mpsc::channel();
        let (backend, backend_error) = match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => (Some(client), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let status_busy = backend.is_some();
        let initial_note = if backend.is_some() {
            "正在连接 ww-manager 并读取状态…".into()
        } else {
            format!(
                "无法启动 ww-manager：{}",
                backend_error
                    .clone()
                    .unwrap_or_else(|| "未找到可执行文件".into())
            )
        };

        let view = Self {
            wallpapers,
            order,
            order_pos: 0,
            current: 0,
            paused: false,
            servers: SERVERS
                .iter()
                .copied()
                .map(|(_, name, color)| Server {
                    name,
                    version: "—".into(),
                    color: Hsla::from(rgba(color)),
                })
                .collect(),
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
            note: initial_note,
            backend,
            backend_error,
            status: None,
            status_busy,
            ui_tx: ui_tx.clone(),
            last_log: None,
            progress: None,
        };

        if let Some(client) = &view.backend {
            start_status_request(client.clone(), ui_tx);
        }

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BACKEND_POLL_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    let mut dirty = false;
                    for message in ui_rx.try_iter() {
                        this.apply_ui_message(message);
                        dirty = true;
                    }
                    let events = this
                        .backend
                        .as_ref()
                        .map(BackendClient::drain_events)
                        .unwrap_or_default();
                    for event in events {
                        this.apply_backend_event(event);
                        dirty = true;
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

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
        self.note = format!("已选择{name}；切换服务器需要执行 checkout，将在后续面板接入。");
    }

    fn select_tier(&mut self, index: usize) {
        self.tier_index = index;
        self.tier_open = false;
        let tier = &self.tiers[index];
        self.note = format!("已选择 {} · {} 画质档位。", tier.key, tier.name);
    }

    fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.note = "ww-manager 后端未连接，无法刷新状态。".into();
            self.status_busy = false;
            cx.notify();
            return;
        };
        if self.status_busy {
            return;
        }
        self.status_busy = true;
        self.note = "正在读取 ww-manager 状态…".into();
        start_status_request(client, self.ui_tx.clone());
        cx.notify();
    }

    fn apply_ui_message(&mut self, message: UiMessage) {
        match message {
            UiMessage::Status(Ok(value)) => match RealStatus::from_value(&value) {
                Ok(status) => {
                    if let Some(index) = server_index(status.server.as_deref()) {
                        self.selected_server = index;
                        if let Some(version) = &status.game_version {
                            self.servers[index].version = version.clone();
                        } else {
                            self.servers[index].version = "—".into();
                        }
                    }
                    if let Some(active_tier) = &status.active_tier
                        && let Some(index) = self
                            .tiers
                            .iter()
                            .position(|tier| tier.key.eq_ignore_ascii_case(active_tier))
                    {
                        self.tier_index = index;
                    }
                    self.note = status.summary();
                    self.status = Some(status);
                    self.backend_error = None;
                }
                Err(error) => {
                    self.status = None;
                    self.backend_error = Some(error.clone());
                    self.note = format!("ww-manager 状态响应异常：{error}");
                }
            },
            UiMessage::Status(Err(error)) => {
                self.status = None;
                self.backend_error = Some(error.to_string());
                self.note = format!("读取 ww-manager 状态失败：{error}");
                if matches!(&error, BackendError::Disconnected { .. }) {
                    self.backend = None;
                }
            }
        }
        self.status_busy = false;
    }

    fn apply_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::Ready { version, .. } => {
                self.last_log = Some(format!("ww-manager {version} 已就绪"));
            }
            BackendEvent::Log { message, .. } => {
                if !message.trim().is_empty() {
                    self.last_log = Some(message);
                }
            }
            BackendEvent::Progress {
                label,
                completed,
                total,
                state,
                ..
            } => {
                if state == "removed" {
                    self.progress = None;
                } else {
                    self.progress = Some(ProgressView {
                        label,
                        completed,
                        total,
                    });
                }
            }
            BackendEvent::Disconnected { message } => {
                self.backend_error = Some(message.clone());
                self.backend = None;
                self.status_busy = false;
                self.status = None;
                self.note = format!("与 ww-manager 的连接已断开：{message}");
            }
            BackendEvent::ProtocolError { message, .. } => {
                self.last_log = Some(format!("协议警告：{message}"));
            }
        }
    }

    fn backend_badge(&self) -> (String, bool) {
        if self.backend.is_none() {
            if self.backend_error.is_some() {
                return ("后端未连接".into(), false);
            }
            return ("正在启动后端…".into(), false);
        }
        if self.status_busy {
            return ("正在连接 ww-manager…".into(), true);
        }
        if let Some(status) = &self.status {
            return (
                format!(
                    "ww-manager {} 已连接",
                    status.tool_version.as_deref().unwrap_or("?")
                ),
                true,
            );
        }
        if self.backend_error.is_some() {
            return ("后端状态异常".into(), false);
        }
        ("正在读取状态…".into(), true)
    }

    fn active_tier_text(&self) -> String {
        if let Some(status) = &self.status {
            if let Some(active) = &status.active_tier {
                let key = active.to_uppercase();
                if let Some(tier) = self
                    .tiers
                    .iter()
                    .find(|tier| tier.key.eq_ignore_ascii_case(active))
                {
                    return format!("{key} · {}", tier.feel);
                }
                return key;
            }
            return "未安装画质包".into();
        }
        format!(
            "{} · {}",
            self.tiers[self.tier_index].key, self.tiers[self.tier_index].feel
        )
    }

    fn footer_text(&self) -> String {
        if let Some(progress) = &self.progress {
            if let Some(total) = progress.total.filter(|total| *total > 0.0) {
                return format!(
                    "{} · {:.0}%",
                    progress.label,
                    (progress.completed / total * 100.0).clamp(0.0, 100.0)
                );
            }
            return format!("{} · {:.1}", progress.label, progress.completed);
        }
        if let Some(log) = &self.last_log {
            return log.clone();
        }
        if let Some(error) = &self.backend_error {
            return format!("后端错误：{error}");
        }
        "启动后自动记录运行状态 · 更新永远不会锁住进入游戏".into()
    }
}

fn start_status_request(client: BackendClient, tx: Sender<UiMessage>) {
    thread::spawn(move || {
        let result = client.status(None);
        let _ = tx.send(UiMessage::Status(result));
    });
}

fn server_index(server: Option<&str>) -> Option<usize> {
    server.and_then(|key| SERVERS.iter().position(|(known, _, _)| *known == key))
}

fn server_label(server: Option<&str>) -> &'static str {
    let Some(server) = server else {
        return "未检测";
    };
    SERVERS
        .iter()
        .find(|(key, _, _)| *key == server)
        .map(|(_, label, _)| *label)
        .unwrap_or("未检测")
}

impl RealStatus {
    fn from_value(value: &Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("响应不是 JSON 对象".into());
        };
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        let update_available = object
            .get("update_available")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let incomplete = object
            .get("incomplete")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        Ok(Self {
            game_dir: text("game_dir"),
            server: text("server"),
            game_version: text("game_version"),
            active_tier: text("active_tier"),
            tool_version: text("tool_version"),
            latest_tool_version: text("latest_tool_version"),
            update_available,
            disk_free_bytes: object.get("disk_free_bytes").and_then(Value::as_u64),
            cache_bytes: object.get("cache_bytes").and_then(Value::as_u64),
            incomplete,
        })
    }

    fn summary(&self) -> String {
        let mut parts = Vec::new();
        match &self.game_dir {
            Some(dir) => parts.push(format!("游戏目录 {dir}")),
            None => parts.push("未设置游戏目录".into()),
        }
        if let Some(cache) = self.cache_bytes {
            parts.push(format!("缓存 {:.1} GB", cache as f64 / 1_073_741_824.0));
        }
        if let Some(free) = self.disk_free_bytes {
            parts.push(format!("可用 {:.1} GB", free as f64 / 1_073_741_824.0));
        }
        if self.update_available {
            if let Some(latest) = &self.latest_tool_version {
                parts.push(format!("ww-manager 可更新至 {latest}"));
            } else {
                parts.push("ww-manager 有可用更新".into());
            }
        }
        if self.incomplete > 0 {
            parts.push(format!("{} 个资源包未完成", self.incomplete));
        }
        parts.join(" · ")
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
        let (badge_text, badge_connected) = self.backend_badge();
        let badge_color = if badge_connected { t.accent } else { t.gold };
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
                            .child(div().size(px(6.)).rounded_full().bg(badge_color))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(t.text_secondary)
                                    .child(badge_text),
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
        let server = &self.servers[self.selected_server];
        let version = server.version.clone();
        let tier_text = self.active_tier_text();
        let current_server = server_label(
            self.status
                .as_ref()
                .and_then(|status| status.server.as_deref()),
        );
        let tool_version = self
            .status
            .as_ref()
            .and_then(|status| status.tool_version.clone())
            .unwrap_or_else(|| "—".into());
        let latest_version = self
            .status
            .as_ref()
            .and_then(|status| status.latest_tool_version.clone())
            .unwrap_or_else(|| "—".into());
        let update_available = self
            .status
            .as_ref()
            .is_some_and(|status| status.update_available);
        let latest_color = if update_available {
            t.accent
        } else {
            t.text_secondary
        };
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
                            this.refresh_status(cx);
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
                                    .child(tier_text),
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
                    .child(div().text_color(t.accent).child(current_server))
                    .child("·")
                    .child("工具")
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_color(t.text_secondary)
                            .child(tool_version),
                    )
                    .child("·")
                    .child("最新")
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_color(latest_color)
                            .child(latest_version),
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
        let server_version = server.version.clone();
        let active_index = server_index(
            self.status
                .as_ref()
                .and_then(|status| status.server.as_deref()),
        );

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
                            let is_active = active_index == Some(index);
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
                                        .child(format!("版本 {}", s.version)),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(if selected || is_active {
                                            t.accent
                                        } else {
                                            t.text_faint
                                        })
                                        .child(if is_active {
                                            "当前 · 在航"
                                        } else if selected {
                                            "已选择"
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
                                this.note = "工具面板将在下一阶段接入。".into();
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
                                    "当前协议尚未提供启动游戏命令，已选择{} {}；启动功能将在后续版本接入。",
                                    server.name, server.version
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
                    .child(self.footer_text()),
            )
    }
}
