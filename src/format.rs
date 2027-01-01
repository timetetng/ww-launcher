//! 与界面无关的数值、时长和版本比较格式化。

pub(crate) fn format_bytes(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = value;
    let mut index = 0;
    while value >= 1024.0 && index < units.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    if index == 0 {
        return format!("{} B", value.round() as u64);
    }
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{value:.digits$} {}", units[index])
}

pub(crate) fn format_speed(speed: f64) -> String {
    if !speed.is_finite() || speed < 1.0 {
        "0 B/s".into()
    } else {
        format!("{}/s", format_bytes(speed))
    }
}

pub(crate) fn format_eta(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds.filter(|seconds| seconds.is_finite() && *seconds >= 0.0) else {
        return "计算中".into();
    };
    let total = seconds.ceil() as u64;
    if total < 60 {
        return format!("{total} 秒");
    }
    let minutes = total / 60;
    let rest = total % 60;
    if minutes < 60 {
        return format!("{minutes} 分 {rest:02} 秒");
    }
    let hours = minutes / 60;
    format!("{hours} 小时 {:02} 分", minutes % 60)
}

pub(crate) fn version_is_newer_dotted(candidate: &str, installed: &str) -> bool {
    let valid = |version: &str| {
        !version.is_empty()
            && version
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
    };
    if !valid(candidate.trim()) || !valid(installed.trim()) {
        return false;
    }
    let left: Vec<u64> = candidate
        .trim()
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    let right: Vec<u64> = installed
        .trim()
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    let count = left.len().max(right.len());
    for index in 0..count {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}
pub(crate) fn format_bytes_u64(bytes: u64) -> String {
    format_bytes(bytes as f64)
}
fn release_version_numbers(version: &str) -> Vec<u64> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let head = trimmed
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .next()
        .unwrap_or("");
    head.split('.')
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

pub(crate) fn is_newer_release_version(latest: &str, current: &str) -> bool {
    let latest = release_version_numbers(latest);
    let current = release_version_numbers(current);
    for index in 0..latest.len().max(current.len()) {
        let left = latest.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_speeds_and_eta() {
        assert_eq!(format_bytes(0.0), "0 B");
        assert_eq!(format_bytes(1536.0), "1.50 KB");
        assert_eq!(format_bytes(15.0 * 1024.0 * 1024.0), "15.0 MB");
        assert_eq!(format_bytes(200.0 * 1024.0 * 1024.0), "200 MB");
        assert_eq!(format_bytes(f64::NAN), "0 B");
        assert_eq!(format_speed(0.5), "0 B/s");
        assert_eq!(format_speed(2048.0), "2.00 KB/s");
        assert_eq!(format_eta(None), "计算中");
        assert_eq!(format_eta(Some(-1.0)), "计算中");
        assert_eq!(format_eta(Some(12.2)), "13 秒");
        assert_eq!(format_eta(Some(125.0)), "2 分 05 秒");
        assert_eq!(format_eta(Some(3_720.0)), "1 小时 02 分");
        assert_eq!(format_bytes_u64(1024), "1.00 KB");
    }

    #[test]
    fn compares_dotted_versions_strictly() {
        assert!(version_is_newer_dotted("0.2.0", "0.1.9"));
        assert!(!version_is_newer_dotted("0.1.0", "0.1.0"));
        assert!(!version_is_newer_dotted("v0.2.0", "0.1.0"));
        assert!(!version_is_newer_dotted("", "0.1.0"));
    }

    #[test]
    fn compares_release_versions_with_prefix_and_suffix() {
        assert!(is_newer_release_version("v0.2.0", "0.1.0"));
        assert!(is_newer_release_version("0.1.1", "0.1.0"));
        assert!(!is_newer_release_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_release_version("v0.1.0-beta", "0.1.0"));
    }
}
