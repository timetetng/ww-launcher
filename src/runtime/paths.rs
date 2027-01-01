use super::*;

pub fn expand_home(value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("~/")
        && let Some(home) = env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(value)
}

pub fn data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        })
}

pub fn linux_home() -> PathBuf {
    env::var_os("WW_LINUX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_home().join("ww-linux"))
}

pub fn game_log_path() -> PathBuf {
    linux_home().join("logs").join("game.log")
}

pub fn prefix_dir(settings: &AppSettings) -> PathBuf {
    if let Some(value) = env::var_os("WW_WINEPREFIX").filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    if !settings.prefix_path.trim().is_empty() {
        return expand_home(&settings.prefix_path);
    }
    linux_home().join("prefix")
}

pub fn game_exe(game_dir: &Path) -> PathBuf {
    game_dir
        .join("Client")
        .join("Binaries")
        .join("Win64")
        .join("Client-Win64-Shipping.exe")
}

pub(crate) fn emit(log: &mut dyn FnMut(String), line: impl Into<String>) {
    log(line.into());
}

pub(crate) fn is_executable(path: &Path) -> bool {
    path.is_file()
        && path
            .metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

pub(crate) fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn proton_version_file(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("version")).ok()?;
    text.split_whitespace()
        .find(|token| token.starts_with("dwproton-"))
        .map(|token| {
            token
                .trim_start_matches("dwproton-")
                .trim_end_matches("-x86_64")
                .to_string()
        })
}

pub(crate) fn proton_dir_version(dir: &Path) -> Option<String> {
    proton_version_file(dir).or_else(|| {
        let name = dir.file_name()?.to_str()?;
        name.strip_prefix("dwproton-")
            .map(|value| value.trim_end_matches("-x86_64").to_string())
    })
}

pub(crate) fn proton_dir_valid(dir: &Path, version: Option<&str>) -> bool {
    if !is_executable(&dir.join("files").join("bin").join("wine")) {
        return false;
    }
    match version {
        Some(expected) => proton_dir_version(dir).as_deref() == Some(expected),
        None => true,
    }
}

pub(crate) fn proton_candidates() -> Vec<PathBuf> {
    let home = linux_home();
    let mut candidates = Vec::new();
    for key in ["DWPROTON", "WW_PROTON_DIR"] {
        if let Some(value) = env::var_os(key).filter(|value| !value.is_empty()) {
            candidates.push(PathBuf::from(value));
        }
    }
    if let Ok(record) = fs::read_to_string(home.join("dwproton.path")) {
        let value = record.trim();
        if !value.is_empty() {
            candidates.push(PathBuf::from(value));
        }
    }
    if let Ok(entries) = fs::read_dir(&home) {
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("dwproton-"))
            })
            .collect();
        dirs.sort();
        candidates.extend(dirs.into_iter().rev());
    }
    for base in [data_home().join("dwproton"), data_home().join("ww-prefix")] {
        if let Ok(entries) = fs::read_dir(base) {
            candidates.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with("dwproton-"))
                    }),
            );
        }
    }
    candidates
}

pub(crate) fn find_installed_proton(
    custom_dir: Option<&Path>,
    version: Option<&str>,
) -> Option<(PathBuf, String)> {
    if let Some(dir) = custom_dir
        && proton_dir_valid(dir, version)
    {
        return Some((
            dir.to_path_buf(),
            proton_dir_version(dir).unwrap_or_default(),
        ));
    }
    for candidate in proton_candidates() {
        if proton_dir_valid(&candidate, version)
            && let Some(found) = proton_dir_version(&candidate)
        {
            return Some((candidate, found));
        }
    }
    None
}

pub(crate) fn configured_proton(settings: &AppSettings) -> Option<(PathBuf, String)> {
    let requested = settings.proton_version.trim();
    let custom_dir = if settings.proton_dir.trim().is_empty() {
        None
    } else {
        Some(expand_home(&settings.proton_dir))
    };
    let version_filter = if requested.is_empty() || requested.eq_ignore_ascii_case("latest") {
        None
    } else {
        Some(requested)
    };
    find_installed_proton(custom_dir.as_deref(), version_filter)
}

pub fn status(settings: &AppSettings, game_dir: Option<&Path>) -> RuntimeStatus {
    let installed = configured_proton(settings);
    let prefix = prefix_dir(settings);
    RuntimeStatus {
        proton_version: installed.as_ref().map(|(_, version)| version.clone()),
        proton_dir: installed.as_ref().map(|(dir, _)| dir.clone()),
        prefix_ready: prefix_ready(&prefix),
        prefix_dir: prefix,
        game_dir: game_dir.map(Path::to_path_buf),
        game_exists: game_dir.is_some_and(Path::exists),
        game_exe_exists: game_dir.is_some_and(|dir| game_exe(dir).is_file()),
    }
}

pub fn parse_env_vars(raw: &str) -> Result<Vec<(String, String)>, String> {
    let mut values = Vec::new();
    for (index, raw_line) in raw.split(['\n', ';']).enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("环境变量第 {} 项缺少 '='：{line}", index + 1));
        };
        let key = key.trim();
        if key.is_empty()
            || key.contains(char::is_whitespace)
            || key.contains('\0')
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            return Err(format!("环境变量名无效：{key}"));
        }
        values.push((key.to_string(), value.trim().to_string()));
    }
    Ok(values)
}

pub fn parse_resolution(raw: &str) -> Result<Option<(u32, u32)>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let (width, height) = raw
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("分辨率格式应为 1920x1080：{raw}"))?;
    let width: u32 = width
        .trim()
        .parse()
        .map_err(|_| format!("分辨率宽度无效：{raw}"))?;
    let height: u32 = height
        .trim()
        .parse()
        .map_err(|_| format!("分辨率高度无效：{raw}"))?;
    if width == 0 || height == 0 {
        return Err(format!("分辨率必须大于 0：{raw}"));
    }
    Ok(Some((width, height)))
}

pub fn shell_split(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(ch),
            '\\' if quote != Some('\'') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            ch if ch.is_whitespace() && quote.is_none() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}
