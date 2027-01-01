//! 本地临时 HTTP 登录页：手机验证码登录或手动粘贴 token，完成后回调本进程。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use super::api::KuroClient;
use super::http::{Transport, decode_form};

pub enum LoginOutcome {
    Continue,
    Token(String),
}

pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
}

impl HttpResponse {
    fn html(body: String) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body,
        }
    }

    fn json(status: u16, body: String) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            400 => "Bad Request",
            404 => "Not Found",
            _ => "Error",
        };
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.status,
            reason,
            self.content_type,
            self.body.len()
        );
        let mut bytes = head.into_bytes();
        bytes.extend_from_slice(self.body.as_bytes());
        bytes
    }
}

/// 处理一次登录页请求；返回响应以及成功时拿到的 token。
pub fn handle_login_http(
    method: &str,
    path: &str,
    body: &str,
    transport: &dyn Transport,
) -> (HttpResponse, Option<String>) {
    let path = path.split('?').next().unwrap_or(path);
    if method == "GET" && path == "/" {
        return (HttpResponse::html(LOGIN_PAGE.to_string()), None);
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
            let mobile = field("mobile").trim().to_string();
            let geetest = field("geeTestData");
            let client = KuroClient::new(transport);
            match client.send_sms_code(&mobile, &geetest) {
                Ok(()) => (
                    HttpResponse::json(200, r#"{"ok":true,"msg":"验证码已发送"}"#.into()),
                    None,
                ),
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
            match client.login_for_h5(&mobile, &code) {
                Ok(token) => (
                    HttpResponse::json(200, r#"{"ok":true,"msg":"登录成功"}"#.into()),
                    Some(token),
                ),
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
            (
                HttpResponse::json(200, r#"{"ok":true,"msg":"token 已接收"}"#.into()),
                Some(token),
            )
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
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|error| format!("无法启动登录监听：{error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("无法读取登录监听地址：{error}"))?
        .port();
    let url = format!("http://127.0.0.1:{port}/");
    on_ready(&url);
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("无法设置登录监听模式：{error}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return Err("登录超时，请重新运行 ww-launcher kurobbs login".into());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(token) = handle_connection(stream, transport) {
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

fn handle_connection(mut stream: TcpStream, transport: &dyn Transport) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let request = read_request(&mut stream)?;
    let (method, path, body) = parse_request(&request)?;
    let (response, token) = handle_login_http(&method, &path, &body, transport);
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

const LOGIN_PAGE: &str = r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>库街区登录</title>
<script src="https://static.geetest.com/v4/gt4.js" async></script>
<style>
body { font-family: sans-serif; background: #f4f6fb; display: flex; justify-content: center; padding-top: 8vh; }
.panel { background: #fff; border-radius: 12px; padding: 24px; width: 340px; box-shadow: 0 8px 30px rgba(0,0,0,.1); }
h1 { font-size: 20px; margin: 0 0 16px; }
label { display: block; margin-top: 12px; font-size: 13px; color: #444; }
input { width: 100%; box-sizing: border-box; padding: 10px; margin-top: 6px; border: 1px solid #d0d5e0; border-radius: 8px; font-size: 15px; }
button { width: 100%; padding: 10px; margin-top: 14px; border: 0; border-radius: 8px; background: #4a90e2; color: #fff; font-size: 15px; cursor: pointer; }
button.secondary { background: #eef2fa; color: #2c5aa0; }
hr { margin: 22px 0; border: 0; border-top: 1px solid #e6e9f0; }
#sendRow { display: flex; gap: 8px; }
#sendRow button { width: auto; flex: 1; margin-top: 0; }
#sendRow input { flex: 2; }
#msg { margin-top: 12px; font-size: 13px; color: #2c5aa0; min-height: 18px; }
</style>
</head>
<body>
<div class="panel">
<h1>库街区登录</h1>
<div id="msg"></div>
<label>手机号</label>
<input id="mobile" type="tel" maxlength="11" placeholder="11 位手机号">
<label>验证码</label>
<div id="sendRow">
<input id="code" type="text" maxlength="6" placeholder="6 位验证码">
<button class="secondary" id="sendBtn" type="button">获取验证码</button>
</div>
<button id="loginBtn" type="button">登录</button>
<hr>
<label>或手动粘贴 token</label>
<input id="tokenInput" type="text" placeholder="粘贴库街区 token">
<button class="secondary" id="tokenBtn" type="button">保存 token</button>
</div>
<script>
const msg = document.getElementById('msg');
function show(text) { msg.textContent = text; }
function post(path, data) {
  return fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(data).toString()
  }).then(r => r.json());
}
function sendCode(geeTestData) {
  const mobile = document.getElementById('mobile').value.trim();
  if (mobile.length !== 11) { show('请输入 11 位手机号'); return; }
  show('发送中...');
  post('/send', { mobile: mobile, geeTestData: geeTestData || '' }).then(res => {
    show(res.msg || (res.ok ? '验证码已发送' : '发送失败'));
  }).catch(() => show('请求失败'));
}
document.getElementById('sendBtn').onclick = function () {
  if (!window.initGeetest4) { sendCode(''); return; }
  show('请完成滑块验证');
  window.initGeetest4({ captchaId: 'ec4aa4174277d822d73f2442a165a2cd', product: 'bind' }, function (captcha) {
    captcha.onSuccess(function () {
      const result = captcha.getValidate();
      if (!result) { sendCode(''); return; }
      result.captcha_id = 'ec4aa4174277d822d73f2442a165a2cd';
      sendCode(JSON.stringify(result));
    });
    captcha.onError(function () { sendCode(''); });
    captcha.showCaptcha();
  });
};
document.getElementById('loginBtn').onclick = function () {
  const mobile = document.getElementById('mobile').value.trim();
  const code = document.getElementById('code').value.trim();
  if (mobile.length !== 11 || code.length !== 6) { show('请输入手机号和 6 位验证码'); return; }
  show('登录中...');
  post('/login', { mobile: mobile, code: code }).then(res => {
    show(res.ok ? '登录成功，请关闭本页面' : (res.msg || '登录失败'));
  }).catch(() => show('请求失败'));
};
document.getElementById('tokenBtn').onclick = function () {
  const token = document.getElementById('tokenInput').value.trim();
  if (!token) { show('token 不能为空'); return; }
  post('/token', { token: token }).then(res => {
    show(res.ok ? '已保存 token，请关闭本页面' : (res.msg || '保存失败'));
  }).catch(() => show('请求失败'));
};
</script>
</body>
</html>
"#;
