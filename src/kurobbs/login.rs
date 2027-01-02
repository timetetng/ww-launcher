//! 本地临时 HTTP 登录页：手机验证码登录或手动粘贴 token，完成后回调本进程。

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::theme::{self, ThemeColors};
use crate::wallpaper;
use crate::wallpaper_keys;

use super::api::{KuroClient, pick_wuwa_role};
use super::config::{KurobbsConfig, load_config, save_config, unix_now};
use super::http::{Transport, decode_form};
use super::model::GameRole;

pub const LOGIN_CANCELLED: &str = "已取消登录";

/// 界面展示用掩码，从不回显 token 内容。
pub fn masked_token(token: &str) -> String {
    if token.trim().is_empty() {
        "未绑定".into()
    } else {
        "••••••••".into()
    }
}

/// 保存手动填写的 token，并清空上一 token 的派生会话。
pub fn save_token(config_path: &Path, token: &str) -> Result<KurobbsConfig, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("token 不能为空".into());
    }
    let mut config = load_config(config_path)?.unwrap_or_default();
    config.token = token.to_string();
    config.b_at.clear();
    config.role_id.clear();
    config.server_id.clear();
    config.role_name.clear();
    config.updated_at = unix_now();
    save_config(config_path, &config)?;
    Ok(config)
}

/// 当前选中角色仍在新列表中时保留；否则选择默认鸣潮角色。
pub fn reconcile_selection(config: &mut KurobbsConfig, roles: &[GameRole]) -> bool {
    if let Some(account) = config.selected_account() {
        if let Some(role) = roles
            .iter()
            .find(|role| role.role_id == account.role_id && role.server_id == account.server_id)
        {
            if config.role_name != role.role_name {
                config.role_name = role.role_name.clone();
                config.updated_at = unix_now();
                return true;
            }
            return false;
        }
    }
    let Some(role) = pick_wuwa_role(roles) else {
        return false;
    };
    config.select_role(role);
    config.b_at.clear();
    config.updated_at = unix_now();
    true
}

/// 用指定 token 拉取账号列表，不写配置文件。
pub fn fetch_roles(token: &str, transport: &dyn Transport) -> Result<Vec<GameRole>, String> {
    KuroClient::new(transport)
        .role_list(token)
        .map_err(|error| error.to_string())
}

/// 将角色列表应用到当前配置；仅当配置中的 token 仍为本次请求使用的 token 时写入。
pub fn apply_accounts(
    config_path: &Path,
    token: &str,
    roles: &[GameRole],
) -> Result<KurobbsConfig, String> {
    let mut config = load_config(config_path)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| "尚未绑定库街区".to_string())?;
    if config.token != token {
        return Err("库街区登录状态已变化，请刷新账号列表".into());
    }
    if reconcile_selection(&mut config, roles) {
        save_config(config_path, &config)?;
    }
    Ok(config)
}

/// 用当前 token 拉取账号列表，并在需要时写入默认选中账号。
pub fn fetch_accounts(
    config_path: &Path,
    transport: &dyn Transport,
) -> Result<(KurobbsConfig, Vec<GameRole>), String> {
    let config = load_config(config_path)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| "尚未绑定库街区".to_string())?;
    let roles = fetch_roles(&config.token, transport)?;
    let config = apply_accounts(config_path, &config.token, &roles)?;
    Ok((config, roles))
}

/// 切换当前选中的游戏角色，派生 b-at 随角色失效。
pub fn switch_account(config_path: &Path, role: &GameRole) -> Result<KurobbsConfig, String> {
    if role.role_id.trim().is_empty() || role.server_id.trim().is_empty() {
        return Err("角色缺少 roleId 或 serverId".into());
    }
    let mut config = load_config(config_path)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| "尚未绑定库街区".to_string())?;
    if config.role_id == role.role_id && config.server_id == role.server_id {
        return Ok(config);
    }
    config.select_role(role);
    config.b_at.clear();
    config.updated_at = unix_now();
    save_config(config_path, &config)?;
    Ok(config)
}

/// 退出登录：清空 token 与全部派生的账号会话。
pub fn logout(config_path: &Path) -> Result<KurobbsConfig, String> {
    let mut config = load_config(config_path)?.unwrap_or_default();
    config.token.clear();
    config.clear_session();
    config.b_at.clear();
    config.updated_at = unix_now();
    save_config(config_path, &config)?;
    Ok(config)
}

pub enum LoginOutcome {
    Continue,
    Token(String),
}

pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
    binary: Option<Vec<u8>>,
}

impl HttpResponse {
    fn html(body: String) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body,
            binary: None,
        }
    }

    fn json(status: u16, body: String) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body,
            binary: None,
        }
    }

    fn binary(status: u16, content_type: &'static str, bytes: Vec<u8>) -> Self {
        Self {
            status,
            content_type,
            body: String::new(),
            binary: Some(bytes),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            400 => "Bad Request",
            404 => "Not Found",
            _ => "Error",
        };
        let payload: &[u8] = match &self.binary {
            Some(bytes) => bytes,
            None => self.body.as_bytes(),
        };
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            self.status,
            reason,
            self.content_type,
            payload.len()
        );
        let mut bytes = head.into_bytes();
        bytes.extend_from_slice(payload);
        bytes
    }
}

pub const SMS_COOLDOWN_SECS: u64 = 60;

#[derive(Clone)]
pub(crate) struct WallpaperAsset {
    pub(crate) content_type: &'static str,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Deserialize)]
struct LoginSettings {
    #[serde(default)]
    wallpaper: Option<String>,
    #[serde(default = "default_wallpaper_source")]
    wallpaper_source: String,
    #[serde(default)]
    custom_wallpaper_kind: Option<String>,
    #[serde(default)]
    custom_wallpaper_path: Option<String>,
    #[serde(default = "default_theme_mode")]
    theme_mode: String,
    #[serde(default = "default_theme_color")]
    theme_color: String,
}

fn default_wallpaper_source() -> String {
    "official".into()
}

fn default_theme_mode() -> String {
    "wallpaper".into()
}

fn default_theme_color() -> String {
    "#7FE0E6".into()
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            wallpaper: None,
            wallpaper_source: default_wallpaper_source(),
            custom_wallpaper_kind: None,
            custom_wallpaper_path: None,
            theme_mode: default_theme_mode(),
            theme_color: default_theme_color(),
        }
    }
}

pub struct LoginSession {
    page: String,
    wallpaper: Option<WallpaperAsset>,
    last_sms_sent: Option<Instant>,
    cooldown: Duration,
}

impl LoginSession {
    pub fn fallback() -> Self {
        Self::with_parts(
            &theme::fallback_theme(),
            None,
            Duration::from_secs(SMS_COOLDOWN_SECS),
        )
    }

    pub fn from_settings() -> Self {
        Self::from_settings_path(&crate::paths::settings_path())
    }

    pub fn from_settings_path(settings_path: &Path) -> Self {
        let settings = fs::read_to_string(settings_path)
            .ok()
            .and_then(|text| serde_json::from_str::<LoginSettings>(&text).ok())
            .unwrap_or_default();
        Self::from_login_settings(
            &settings,
            settings_path,
            Duration::from_secs(SMS_COOLDOWN_SECS),
        )
    }

    fn from_login_settings(
        settings: &LoginSettings,
        settings_path: &Path,
        cooldown: Duration,
    ) -> Self {
        let resolved = resolve_wallpaper(settings, settings_path);
        let wallpaper_theme = resolved
            .as_ref()
            .and_then(|(path, cached)| cached.or_else(|| theme::extract_theme(path).ok()));
        let wallpaper = resolved
            .as_ref()
            .and_then(|(path, _)| load_wallpaper_asset(path));
        let selected_theme = if settings.theme_mode == "custom" {
            theme::parse_hex_color(&settings.theme_color)
                .map(theme::theme_from_rgb)
                .unwrap_or_else(|| wallpaper_theme.unwrap_or_else(theme::fallback_theme))
        } else {
            wallpaper_theme.unwrap_or_else(theme::fallback_theme)
        };
        Self::with_parts(&selected_theme, wallpaper, cooldown)
    }

    pub(crate) fn with_parts(
        theme: &ThemeColors,
        wallpaper: Option<WallpaperAsset>,
        cooldown: Duration,
    ) -> Self {
        Self {
            page: build_login_page(theme, wallpaper.is_some()),
            wallpaper,
            last_sms_sent: None,
            cooldown,
        }
    }

    fn cooldown_remaining(&self) -> u64 {
        let Some(sent) = self.last_sms_sent else {
            return 0;
        };
        let elapsed = sent.elapsed();
        if elapsed >= self.cooldown {
            return 0;
        }
        let remaining = self.cooldown - elapsed;
        ((remaining.as_millis() as u64).div_ceil(1000)).max(1)
    }
}

fn resolve_wallpaper(
    settings: &LoginSettings,
    settings_path: &Path,
) -> Option<(PathBuf, Option<ThemeColors>)> {
    let key = settings.wallpaper.as_deref()?;
    if settings.wallpaper_source == "custom" {
        let images = wallpaper::collect_custom_images(
            settings.custom_wallpaper_kind.as_deref(),
            settings.custom_wallpaper_path.as_deref(),
        );
        if let Some(rest) = key.strip_prefix("custom:")
            && let Some(image) = images
                .iter()
                .find(|image| image.path.display().to_string() == rest)
        {
            return Some((image.path.clone(), None));
        }
        return images.first().map(|image| (image.path.clone(), None));
    }
    let pack_dir = wallpaper::pack_dir_for_settings(settings_path);
    let pack = wallpaper::status_at(&pack_dir);
    if let Some(items) = wallpaper_keys::installed_wallpaper_pack_items(&pack) {
        if let Some(id) = key.strip_prefix("pack:")
            && let Some(item) = items.iter().find(|item| item.id == id)
        {
            return Some((item.path.clone(), item.theme));
        }
        return items.first().map(|item| (item.path.clone(), item.theme));
    }
    let builtin = theme::builtin_theme(key)?;
    let path = builtin_wallpaper_path(key)?;
    Some((path, Some(builtin)))
}

fn builtin_wallpaper_path(key: &str) -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let root = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(Path::parent).map(Path::to_path_buf))
        .map(|prefix| prefix.join("share/ww-launcher/assets"))
        .filter(|installed| installed.is_dir())
        .or_else(|| manifest.is_dir().then_some(manifest));
    let path = root?.join("wallpapers").join(format!("{key}.png"));
    path.is_file().then_some(path)
}

fn load_wallpaper_asset(path: &Path) -> Option<WallpaperAsset> {
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let content_type = match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        _ => "image/jpeg",
    };
    Some(WallpaperAsset {
        content_type,
        bytes,
    })
}

/// 处理一次登录页请求；使用独立默认状态，不共享验证码冷却。
pub fn handle_login_http(
    method: &str,
    path: &str,
    body: &str,
    transport: &dyn Transport,
) -> (HttpResponse, Option<String>) {
    let mut session = LoginSession::fallback();
    handle_login_http_with_session(method, path, body, transport, &mut session)
}

/// 处理一次登录页请求，并在会话内记录验证码冷却。
pub fn handle_login_http_with_session(
    method: &str,
    path: &str,
    body: &str,
    transport: &dyn Transport,
    session: &mut LoginSession,
) -> (HttpResponse, Option<String>) {
    let path = path.split('?').next().unwrap_or(path);
    if method == "GET" {
        if path == "/" {
            return (HttpResponse::html(session.page.clone()), None);
        }
        if path == "/wallpaper" {
            if let Some(asset) = &session.wallpaper {
                return (
                    HttpResponse::binary(200, asset.content_type, asset.bytes.clone()),
                    None,
                );
            }
            return (
                HttpResponse::json(404, r#"{"ok":false,"msg":"no wallpaper"}"#.into()),
                None,
            );
        }
        return (
            HttpResponse::json(404, r#"{"ok":false,"msg":"not found"}"#.into()),
            None,
        );
    }
    if method != "POST" {
        return (
            HttpResponse::json(404, r#"{"ok":false,"msg":"not found"}"#.into()),
            None,
        );
    }
    let form = decode_form(body);
    let field = |name: &str| -> String {
        form.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    match path {
        "/send" => {
            let remaining = session.cooldown_remaining();
            if remaining > 0 {
                return (
                    HttpResponse::json(
                        200,
                        serde_json::json!({
                            "ok": false,
                            "msg": format!("发送过于频繁，请 {remaining} 秒后再试"),
                            "cooldown": remaining
                        })
                        .to_string(),
                    ),
                    None,
                );
            }
            let mobile = field("mobile").trim().to_string();
            if mobile.len() != 11 || !mobile.bytes().all(|byte| byte.is_ascii_digit()) {
                return (
                    HttpResponse::json(200, r#"{"ok":false,"msg":"请输入 11 位手机号"}"#.into()),
                    None,
                );
            }
            let geetest = field("geeTestData");
            let client = KuroClient::new(transport);
            match client.send_sms_code(&mobile, &geetest) {
                Ok(()) => {
                    session.last_sms_sent = Some(Instant::now());
                    (
                        HttpResponse::json(
                            200,
                            serde_json::json!({
                                "ok": true,
                                "msg": "验证码已发送",
                                "cooldown": SMS_COOLDOWN_SECS
                            })
                            .to_string(),
                        ),
                        None,
                    )
                }
                Err(error) => (
                    HttpResponse::json(
                        200,
                        serde_json::json!({"ok": false, "msg": error.to_string()}).to_string(),
                    ),
                    None,
                ),
            }
        }
        "/login" => {
            let mobile = field("mobile").trim().to_string();
            let code = field("code").trim().to_string();
            let client = KuroClient::new(transport);
            match client.login_by_sms(&mobile, &code) {
                Ok(token) => match client.role_list(&token) {
                    Ok(_) => (
                        HttpResponse::json(200, r#"{"ok":true,"msg":"登录成功"}"#.into()),
                        Some(token),
                    ),
                    Err(error) => (
                        HttpResponse::json(
                            200,
                            serde_json::json!({
                                "ok": false,
                                "msg": format!("登录成功但 token 不可用：{error}")
                            })
                            .to_string(),
                        ),
                        None,
                    ),
                },
                Err(error) => (
                    HttpResponse::json(
                        200,
                        serde_json::json!({"ok": false, "msg": error.to_string()}).to_string(),
                    ),
                    None,
                ),
            }
        }
        "/token" => {
            let token = field("token").trim().to_string();
            if token.is_empty() {
                return (
                    HttpResponse::json(200, r#"{"ok":false,"msg":"token 不能为空"}"#.into()),
                    None,
                );
            }
            let client = KuroClient::new(transport);
            match client.role_list(&token) {
                Ok(_) => (
                    HttpResponse::json(200, r#"{"ok":true,"msg":"token 已接收"}"#.into()),
                    Some(token),
                ),
                Err(error) => (
                    HttpResponse::json(
                        200,
                        serde_json::json!({
                            "ok": false,
                            "msg": format!("token 校验失败：{error}")
                        })
                        .to_string(),
                    ),
                    None,
                ),
            }
        }
        _ => (
            HttpResponse::json(404, r#"{"ok":false,"msg":"not found"}"#.into()),
            None,
        ),
    }
}

/// 在 127.0.0.1 临时端口起登录页，阻塞等待回调拿到的 token。
pub fn run_login_server(
    transport: &dyn Transport,
    timeout: Duration,
    on_ready: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let cancel = AtomicBool::new(false);
    run_login_server_with_cancel(transport, timeout, &cancel, on_ready)
}

/// 读取指定设置文件渲染登录页。
pub fn run_login_server_with_settings(
    transport: &dyn Transport,
    timeout: Duration,
    settings_path: &Path,
    on_ready: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let cancel = AtomicBool::new(false);
    run_login_server_with_cancel_and_settings(transport, timeout, &cancel, settings_path, on_ready)
}

/// 与 run_login_server 相同，但每一轮轮询检查取消标记，供 GUI 取消登录。
pub fn run_login_server_with_cancel(
    transport: &dyn Transport,
    timeout: Duration,
    cancel: &AtomicBool,
    on_ready: &mut dyn FnMut(&str),
) -> Result<String, String> {
    run_login_server_with_cancel_and_settings(
        transport,
        timeout,
        cancel,
        &crate::paths::settings_path(),
        on_ready,
    )
}

fn run_login_server_with_cancel_and_settings(
    transport: &dyn Transport,
    timeout: Duration,
    cancel: &AtomicBool,
    settings_path: &Path,
    on_ready: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|error| format!("无法启动登录监听：{error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("无法读取登录监听地址：{error}"))?
        .port();
    let mut session = LoginSession::from_settings_path(settings_path);
    let url = format!("http://127.0.0.1:{port}/");
    on_ready(&url);
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("无法设置登录监听模式：{error}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(LOGIN_CANCELLED.into());
        }
        if Instant::now() >= deadline {
            return Err("登录超时，请重试".into());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(token) = handle_connection(stream, transport, &mut session) {
                    return Ok(token);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(format!("登录监听异常：{error}")),
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    transport: &dyn Transport,
    session: &mut LoginSession,
) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let request = read_request(&mut stream)?;
    let (method, path, body) = parse_request(&request)?;
    let (response, token) =
        handle_login_http_with_session(&method, &path, &body, transport, session);
    let _ = stream.write_all(&response.to_bytes());
    let _ = stream.flush();
    token
}

fn read_request(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > 64 * 1024 {
            return None;
        }
        if let Some(position) = find_header_end(&buffer) {
            header_end = position;
            break;
        }
    }
    let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim().eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0)
        .min(32 * 1024);
    while buffer.len() < header_end + 4 + content_length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    Some(buffer)
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_request(buffer: &[u8]) -> Option<(String, String, String)> {
    let header_end = find_header_end(buffer)?;
    let head = String::from_utf8_lossy(&buffer[..header_end]);
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let body_start = header_end + 4;
    let body_end = buffer.len();
    let body = if body_start <= body_end {
        String::from_utf8_lossy(&buffer[body_start..body_end]).to_string()
    } else {
        String::new()
    };
    Some((method, path, body))
}

fn css_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn css_rgb(rgb: [u8; 3]) -> String {
    format!("{},{},{}", rgb[0], rgb[1], rgb[2])
}

fn build_login_page(theme: &ThemeColors, has_wallpaper: bool) -> String {
    let wallpaper_css = if has_wallpaper {
        ".backdrop { background-image: url('/wallpaper'); background-size: cover; background-position: center; background-repeat: no-repeat; }\nbody.has-wallpaper .veil { background: linear-gradient(180deg, rgba(var(--ink-rgb), .74) 0%, rgba(var(--ink-rgb), .86) 48%, rgba(var(--panel-rgb), .95) 100%); }"
    } else {
        ""
    };
    let mut page = LOGIN_PAGE_TEMPLATE.to_string();
    let replacements = [
        ("__INK__", css_hex(theme.ink)),
        ("__INK_RGB__", css_rgb(theme.ink)),
        ("__PANEL__", css_hex(theme.panel)),
        ("__PANEL_RGB__", css_rgb(theme.panel)),
        ("__PANEL_STRONG__", css_hex(theme.panel_strong)),
        ("__ACCENT__", css_hex(theme.accent)),
        ("__ACCENT_RGB__", css_rgb(theme.accent)),
        ("__ACCENT_BRIGHT__", css_hex(theme.accent_bright)),
        ("__ACCENT_INK__", css_hex(theme.accent_ink)),
        ("__TEXT__", css_hex(theme.mist)),
        ("__TEXT2__", css_hex(theme.mist2)),
        ("__MUTED__", css_hex(theme.mist3)),
        ("__GOLD__", css_hex(theme.gold)),
        ("__CORAL__", css_hex(theme.coral)),
        (
            "__BODY_CLASS__",
            if has_wallpaper { "has-wallpaper" } else { "" }.to_string(),
        ),
        ("__WALLPAPER_CSS__", wallpaper_css.to_string()),
    ];
    for (token, value) in replacements {
        page = page.replace(token, &value);
    }
    page
}

const LOGIN_PAGE_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover">
<title>库街区登录</title>
<script src="https://static.geetest.com/v4/gt4.js" async></script>
<style>
:root {
  --ink: __INK__;
  --ink-rgb: __INK_RGB__;
  --panel: __PANEL__;
  --panel-rgb: __PANEL_RGB__;
  --panel-strong: __PANEL_STRONG__;
  --accent: __ACCENT__;
  --accent-rgb: __ACCENT_RGB__;
  --accent-bright: __ACCENT_BRIGHT__;
  --accent-ink: __ACCENT_INK__;
  --text: __TEXT__;
  --text2: __TEXT2__;
  --muted: __MUTED__;
  --gold: __GOLD__;
  --coral: __CORAL__;
  --line: rgba(var(--accent-rgb), .22);
  --line-strong: rgba(var(--accent-rgb), .42);
  --font-serif: "Noto Serif CJK SC", "Source Han Serif SC", "Songti SC", SimSun, serif;
  --font-sans: "Noto Sans CJK SC", "Source Han Sans SC", "PingFang SC", "Microsoft YaHei", sans-serif;
  --font-mono: "JetBrains Mono", "JetBrainsMono NF", ui-monospace, monospace;
}
* { box-sizing: border-box; }
[hidden] { display: none !important; }
html, body { min-height: 100%; }
body {
  margin: 0;
  min-height: 100vh;
  min-height: 100dvh;
  background: var(--ink);
  color: var(--text);
  font-family: var(--font-sans);
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
}
.backdrop {
  position: fixed;
  inset: 0;
  z-index: -2;
  background: linear-gradient(160deg, var(--ink) 0%, var(--panel) 55%, var(--ink) 100%);
}
__WALLPAPER_CSS__
.veil {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
}
main.frame {
  width: min(100%, 520px);
  margin: 0 auto;
  padding: clamp(30px, 7vh, 76px) 24px clamp(28px, 5vh, 56px);
  min-height: 100vh;
  min-height: 100dvh;
  display: flex;
  flex-direction: column;
  justify-content: center;
}
.masthead {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
  font-family: var(--font-mono);
  font-size: 11px;
  letter-spacing: .22em;
  text-transform: uppercase;
  color: var(--muted);
}
.masthead .mark { color: var(--gold); }
.rule { height: 1px; background: var(--line); margin: 14px 0 34px; }
.kicker {
  margin: 0 0 12px;
  color: var(--gold);
  font-family: var(--font-mono);
  font-size: 11px;
  letter-spacing: .3em;
  text-transform: uppercase;
}
h1 {
  margin: 0;
  font-family: var(--font-serif);
  font-weight: 600;
  font-size: clamp(2.35rem, 8vw, 3.45rem);
  line-height: 1.14;
  letter-spacing: .08em;
  color: var(--text);
}
.lead {
  margin: 18px 0 0;
  color: var(--text2);
  font-size: 13.5px;
  line-height: 1.85;
}
.msg {
  min-height: 22px;
  margin: 18px 0 0;
  padding-left: 12px;
  border-left: 2px solid transparent;
  color: var(--text2);
  font-size: 13px;
  line-height: 1.7;
  word-break: break-word;
}
.msg.success { color: var(--accent); border-left-color: var(--accent); }
.msg.error { color: var(--coral); border-left-color: var(--coral); }
.field { margin-top: 22px; }
.field label {
  display: block;
  margin-bottom: 8px;
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: 11px;
  letter-spacing: .18em;
}
input[type="tel"], input[type="text"] {
  width: 100%;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--text);
  padding: 11px 0;
  font-family: var(--font-sans);
  font-size: 16px;
  line-height: 1.5;
  outline: none;
  transition: border-color .18s ease;
}
input[type="tel"]:focus, input[type="text"]:focus { border-bottom-color: var(--accent); }
input::placeholder { color: var(--muted); opacity: .55; }
input:-webkit-autofill {
  -webkit-box-shadow: 0 0 0 1000px var(--ink) inset;
  -webkit-text-fill-color: var(--text);
}
.codeRow { display: flex; align-items: flex-end; gap: 14px; }
.codeRow input { flex: 1; min-width: 0; }
.btn {
  appearance: none;
  border: 1px solid transparent;
  border-radius: 0;
  padding: 13px 18px;
  font-family: var(--font-sans);
  font-size: 13.5px;
  letter-spacing: .12em;
  cursor: pointer;
  white-space: nowrap;
  transition: background-color .18s ease, color .18s ease, border-color .18s ease, opacity .18s ease;
}
.btn:disabled { cursor: not-allowed; opacity: .55; }
.btn.primary {
  width: 100%;
  margin-top: 30px;
  background: var(--accent);
  color: var(--accent-ink);
  font-weight: 700;
}
.btn.primary:hover:not(:disabled) { background: var(--accent-bright); }
.btn.ghost {
  min-width: 138px;
  background: transparent;
  border-color: var(--line-strong);
  color: var(--accent);
}
.btn.ghost:hover:not(:disabled) { border-color: var(--accent); background: rgba(var(--accent-rgb), .08); }
.btn.ghost:disabled { color: var(--muted); border-color: var(--line); background: transparent; opacity: .8; }
.btn.outline {
  width: 100%;
  margin-top: 16px;
  background: transparent;
  border-color: var(--line);
  color: var(--text2);
}
.btn.outline:hover:not(:disabled) { border-color: var(--accent); color: var(--accent); }
.divider {
  display: flex;
  align-items: center;
  gap: 14px;
  margin: 32px 0 6px;
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: 10px;
  letter-spacing: .24em;
}
.divider::before, .divider::after { content: ""; flex: 1; height: 1px; background: var(--line); }
.result { padding-top: 6px; }
.stamp {
  display: inline-block;
  margin-bottom: 22px;
  border: 1px solid var(--accent);
  padding: 5px 10px;
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: 10px;
  letter-spacing: .24em;
}
.rule.short { width: 64px; margin: 22px 0; }
.hint { margin: 20px 0 0; color: var(--muted); font-size: 12px; line-height: 1.8; }
.foot {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  margin-top: 44px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: 10px;
  letter-spacing: .2em;
}
@media (max-width: 560px) {
  main.frame { padding: 30px 20px 34px; }
  .masthead { font-size: 10px; letter-spacing: .16em; }
  .rule { margin: 12px 0 26px; }
  .btn.ghost { min-width: 124px; padding-left: 12px; padding-right: 12px; }
  .btn.primary { margin-top: 26px; }
  .foot { margin-top: 36px; }
}
</style>
</head>
<body class="__BODY_CLASS__">
<div class="backdrop" aria-hidden="true"></div>
<div class="veil" aria-hidden="true"></div>
<main class="frame">
  <header class="masthead">
    <span class="mark">Wuthering Waves · 战绩档案</span>
    <span>Kurobbs / H5</span>
  </header>
  <div class="rule"></div>
  <section id="formView">
    <p class="kicker">Account Link</p>
    <h1>库街区登录</h1>
    <p class="lead">使用手机验证码绑定库街区账号，同步每日数据与战绩。</p>
    <div id="msg" class="msg" role="status" aria-live="polite"></div>
    <form id="loginForm" autocomplete="off" novalidate>
      <div class="field">
        <label for="mobile">手机号</label>
        <input id="mobile" name="mobile" type="tel" inputmode="numeric" maxlength="11" placeholder="11 位手机号" autocomplete="tel">
      </div>
      <div class="field">
        <label for="code">验证码</label>
        <div class="codeRow">
          <input id="code" name="code" type="text" inputmode="numeric" maxlength="6" placeholder="6 位验证码" autocomplete="one-time-code">
          <button class="btn ghost" id="sendBtn" type="button">获取验证码</button>
        </div>
      </div>
      <button class="btn primary" id="loginBtn" type="submit">登录</button>
    </form>
    <div class="divider"><span>或</span></div>
    <div class="field">
      <label for="tokenInput">手动粘贴 token</label>
      <input id="tokenInput" type="text" placeholder="粘贴库街区 token" autocomplete="off">
    </div>
    <button class="btn outline" id="tokenBtn" type="button">保存 token</button>
  </section>
  <section id="resultView" class="result" hidden>
    <span class="stamp">LINKED</span>
    <p class="kicker">Archive Synced</p>
    <h1 id="resultTitle">登录成功</h1>
    <div class="rule short"></div>
    <p id="resultText" class="lead">账号已绑定，可以关闭此页面。</p>
    <p class="hint">启动器会自动继续后续流程；如未响应，请回到启动器查看提示。</p>
  </section>
  <footer class="foot">
    <span>WW-LAUNCHER</span>
    <span>LOCALHOST</span>
  </footer>
</main>
<script>
(function () {
  var COOLDOWN_SECS = 60;
  var msg = document.getElementById('msg');
  var sendBtn = document.getElementById('sendBtn');
  var loginBtn = document.getElementById('loginBtn');
  var mobileInput = document.getElementById('mobile');
  var codeInput = document.getElementById('code');
  var tokenInput = document.getElementById('tokenInput');
  var tokenBtn = document.getElementById('tokenBtn');
  var cooldownTimer = null;
  var cooldownUntil = 0;

  function setMessage(text, kind) {
    msg.textContent = text || '';
    msg.className = 'msg' + (kind ? ' ' + kind : '');
  }

  function renderCooldown() {
    var remaining = Math.ceil((cooldownUntil - Date.now()) / 1000);
    if (remaining <= 0) {
      stopCooldown();
      return;
    }
    sendBtn.disabled = true;
    sendBtn.textContent = remaining + ' 秒后重试';
  }

  function startCooldown(seconds) {
    var value = Math.max(1, Math.floor(Number(seconds) || COOLDOWN_SECS));
    cooldownUntil = Date.now() + value * 1000;
    sendBtn.disabled = true;
    renderCooldown();
    if (!cooldownTimer) {
      cooldownTimer = setInterval(renderCooldown, 250);
    }
  }

  function stopCooldown() {
    if (cooldownTimer) {
      clearInterval(cooldownTimer);
      cooldownTimer = null;
    }
    cooldownUntil = 0;
    sendBtn.disabled = false;
    sendBtn.textContent = '获取验证码';
  }

  function post(path, data) {
    return fetch(path, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams(data).toString()
    }).then(function (response) {
      return response.json();
    });
  }

  function showResult(title, detail) {
    document.getElementById('formView').hidden = true;
    document.getElementById('resultTitle').textContent = title;
    document.getElementById('resultText').textContent = detail;
    document.getElementById('resultView').hidden = false;
    setMessage('', '');
    window.scrollTo(0, 0);
  }

  function sendCode(geeTestData) {
    var mobile = mobileInput.value.trim();
    if (mobile.length !== 11) {
      setMessage('请输入 11 位手机号', 'error');
      stopCooldown();
      mobileInput.focus();
      return;
    }
    setMessage('正在发送验证码…', '');
    post('/send', { mobile: mobile, geeTestData: geeTestData || '' }).then(function (res) {
      if (res.ok) {
        setMessage(res.msg || '验证码已发送', 'success');
        if (res.cooldown) {
          startCooldown(res.cooldown);
        }
      } else {
        setMessage(res.msg || '验证码发送失败', 'error');
        if (res.cooldown) {
          startCooldown(res.cooldown);
        } else {
          stopCooldown();
        }
      }
    }).catch(function () {
      setMessage('网络请求失败，请稍后重试', 'error');
      stopCooldown();
    });
  }

  sendBtn.addEventListener('click', function () {
    if (sendBtn.disabled) {
      return;
    }
    var mobile = mobileInput.value.trim();
    if (mobile.length !== 11) {
      setMessage('请输入 11 位手机号', 'error');
      mobileInput.focus();
      return;
    }
    setMessage('正在发送验证码…', '');
    startCooldown(COOLDOWN_SECS);
    if (!window.initGeetest4) {
      sendCode('');
      return;
    }
    try {
      window.initGeetest4({ captchaId: 'ec4aa4174277d822d73f2442a165a2cd', product: 'bind' }, function (captcha) {
        captcha.onSuccess(function () {
          var result = captcha.getValidate();
          if (!result) {
            sendCode('');
            return;
          }
          result.captcha_id = 'ec4aa4174277d822d73f2442a165a2cd';
          sendCode(JSON.stringify(result));
        });
        captcha.onError(function () {
          sendCode('');
        });
        captcha.showCaptcha();
      });
    } catch (error) {
      sendCode('');
    }
  });

  document.getElementById('loginForm').addEventListener('submit', function (event) {
    event.preventDefault();
    var mobile = mobileInput.value.trim();
    var code = codeInput.value.trim();
    if (mobile.length !== 11 || code.length !== 6) {
      setMessage('请输入 11 位手机号和 6 位验证码', 'error');
      return;
    }
    loginBtn.disabled = true;
    setMessage('正在登录…', '');
    post('/login', { mobile: mobile, code: code }).then(function (res) {
      loginBtn.disabled = false;
      if (res.ok) {
        showResult('登录成功', '账号 ' + mobile.slice(0, 3) + '****' + mobile.slice(7) + ' 已绑定，可以关闭此页面。');
      } else {
        setMessage(res.msg || '登录失败', 'error');
      }
    }).catch(function () {
      loginBtn.disabled = false;
      setMessage('网络请求失败，请稍后重试', 'error');
    });
  });

  tokenBtn.addEventListener('click', function () {
    var token = tokenInput.value.trim();
    if (!token) {
      setMessage('token 不能为空', 'error');
      return;
    }
    tokenBtn.disabled = true;
    post('/token', { token: token }).then(function (res) {
      tokenBtn.disabled = false;
      if (res.ok) {
        showResult('token 已接收', '令牌已保存，可以关闭此页面。');
      } else {
        setMessage(res.msg || '保存失败', 'error');
      }
    }).catch(function () {
      tokenBtn.disabled = false;
      setMessage('网络请求失败，请稍后重试', 'error');
    });
  });
})();
</script>
</body>
</html>
"##;
