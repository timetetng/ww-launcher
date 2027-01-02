use super::*;

const DWPROTON_RELEASE_API: &str =
    "https://dawn.wine/api/v1/repos/dawn-winery/dwproton/releases/latest";
const DWPROTON_DOWNLOAD_BASE: &str = "https://dawn.wine/dawn-winery/dwproton/releases/download";
const DWPROTON_FALLBACK_VERSION: &str = "11.0-17";

pub(crate) fn curl_output(args: &[&str]) -> Result<String, String> {
    let output = Command::new("curl")
        .args(args)
        .output()
        .map_err(|error| format!("无法执行 curl：{error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub(crate) fn latest_proton_version() -> Result<String, String> {
    let body = curl_output(&[
        "-fsSL",
        "--connect-timeout",
        "20",
        "--max-time",
        "60",
        DWPROTON_RELEASE_API,
    ])?;
    let value: Value = serde_json::from_str(&body)
        .map_err(|error| format!("解析 dwproton 发布信息失败：{error}"))?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "dwproton 发布信息缺少 tag_name".to_string())?;
    let version = tag.trim().trim_start_matches("dwproton-");
    if version.is_empty()
        || !version
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        || !version.starts_with(|ch: char| ch.is_ascii_digit())
    {
        return Err(format!("无法识别的 dwproton 版本号：{tag}"));
    }
    Ok(version.to_string())
}

pub(crate) fn resolve_proton_version(
    settings: &AppSettings,
    options: &SetupOptions,
    log: Option<&mut dyn FnMut(String)>,
) -> Result<String, String> {
    let requested = options
        .proton_override
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            env::var("WW_DWPROTON_VERSION")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| settings.proton_version.trim().to_string());
    let requested = requested.trim();
    if !requested.is_empty() && !requested.eq_ignore_ascii_case("latest") {
        let version = requested.trim_start_matches("dwproton-");
        return Ok(version.trim_end_matches("-x86_64").to_string());
    }
    match latest_proton_version() {
        Ok(version) => Ok(version),
        Err(error) => {
            let fallback = find_installed_proton(None, None)
                .map(|(_, version)| version)
                .filter(|version| !version.is_empty())
                .unwrap_or_else(|| DWPROTON_FALLBACK_VERSION.to_string());
            if let Some(log) = log {
                emit(
                    &mut *log,
                    format!("无法获取 dwproton 最新版本（{error}），改用 {fallback}"),
                );
            }
            Ok(fallback)
        }
    }
}

pub(crate) fn require_tool(name: &str, no_install: bool) -> Result<(), String> {
    if find_in_path(name).is_some() {
        return Ok(());
    }
    if no_install {
        Err(format!(
            "缺少系统命令 {name}（--no-install 已禁止自动处理）"
        ))
    } else {
        Err(format!(
            "缺少系统命令 {name}，请先用系统包管理器安装后重试（启动器不会自动提权安装）"
        ))
    }
}

pub(crate) fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

pub(crate) fn download_file(
    url: &str,
    destination: &Path,
    log: &mut dyn FnMut(String),
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建下载目录 {}：{error}", parent.display()))?;
    }
    let part = destination.with_extension(format!(
        "{}.part",
        destination
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("download")
    ));
    emit(&mut *log, format!("下载 {url}"));
    let mut child = Command::new("curl")
        .args([
            "-fL",
            "--retry",
            "5",
            "--retry-delay",
            "3",
            "--retry-all-errors",
            "--connect-timeout",
            "20",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "-o",
        ])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法执行 curl：{error}"))?;
    let status = loop {
        if is_cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err("已取消".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(error) => return Err(format!("等待 curl 失败：{error}")),
        }
    };
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err(format!("下载失败：{url}"));
    }
    fs::rename(&part, destination)
        .map_err(|error| format!("无法写入 {}：{error}", destination.display()))
}

pub(crate) fn sha512_of(path: &Path) -> Result<String, String> {
    let output = Command::new("sha512sum")
        .arg(path)
        .output()
        .map_err(|error| format!("无法执行 sha512sum：{error}"))?;
    if !output.status.success() {
        return Err(format!(
            "sha512sum 计算失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase())
}

pub(crate) fn published_sha512(url: &str) -> Option<String> {
    let filename = url.rsplit('/').next()?;
    let checksum_url = format!("{}/{filename}.sha512sum", url.rsplit_once('/')?.0);
    let body = curl_output(&[
        "-fsSL",
        "--connect-timeout",
        "20",
        "--max-time",
        "60",
        &checksum_url,
    ])
    .ok()?;
    let checksum = body.split_whitespace().next()?.to_ascii_lowercase();
    (checksum.len() == 128 && checksum.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(checksum)
}

pub(crate) fn ensure_proton(
    version: &str,
    custom_dir: Option<&Path>,
    log: &mut dyn FnMut(String),
    cancel: Option<&AtomicBool>,
) -> Result<PathBuf, String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if let Some((dir, _)) = find_installed_proton(custom_dir, Some(version)) {
        emit(
            &mut *log,
            format!("复用已安装的 dwproton {version}：{}", dir.display()),
        );
        write_proton_record(&dir);
        return Ok(dir);
    }
    let home = linux_home();
    let asset = format!("dwproton-{version}-x86_64");
    let target = home.join(&asset);
    if is_executable(&target.join("files").join("bin").join("wine")) {
        write_proton_record(&target);
        return Ok(target);
    }
    let archive = home.join("downloads").join(format!("{asset}.tar.xz"));
    let url = env::var("WW_DWPROTON_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("{DWPROTON_DOWNLOAD_BASE}/dwproton-{version}/{asset}.tar.xz"));
    if !archive.is_file() {
        download_file(&url, &archive, log, cancel)?;
    }
    let expected = env::var("WW_DWPROTON_SHA512")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().to_ascii_lowercase())
        .or_else(|| published_sha512(&url));
    if let Some(expected) = expected {
        let actual = sha512_of(&archive)?;
        if actual != expected {
            let _ = fs::remove_file(&archive);
            return Err("dwproton 校验失败，已删除下载文件".into());
        }
        emit(&mut *log, "dwproton SHA512 校验通过");
    } else {
        emit(&mut *log, "警告：未取到 dwproton 官方 SHA512，跳过校验");
    }
    emit(&mut *log, "解压 dwproton");
    let status = Command::new("tar")
        .arg("-xJf")
        .arg(&archive)
        .arg("-C")
        .arg(&home)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("无法执行 tar：{error}"))?;
    if !status.success() {
        return Err(format!("解压 dwproton 失败：{}", archive.display()));
    }
    if !is_executable(&target.join("files").join("bin").join("wine")) {
        return Err(format!(
            "解压后找不到 {}",
            target.join("files/bin/wine").display()
        ));
    }
    write_proton_record(&target);
    Ok(target)
}

pub(crate) fn write_proton_record(dir: &Path) {
    let home = linux_home();
    if fs::create_dir_all(&home).is_ok() {
        let _ = fs::write(home.join("dwproton.path"), format!("{}\n", dir.display()));
    }
}
