//! 环境变量、分辨率与 shell 参数解析。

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
