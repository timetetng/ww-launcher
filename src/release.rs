//! GitHub Release 查询与版本比较，不依赖界面。

use std::time::Duration;

pub const REPO_URL: &str = "https://github.com/timetetng/ww-launcher";
pub const RELEASES_URL: &str = "https://github.com/timetetng/ww-launcher/releases/latest";
pub const PROFILE_URL: &str = "https://github.com/timetetng";
const LATEST_RELEASE_URL: &str = "https://github.com/timetetng/ww-launcher/releases/latest";

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    crate::format::is_newer_release_version(latest, current)
}

fn parse_release_tag(path: &str) -> Option<String> {
    let rest = path.split_once("/releases/tag/")?.1;
    let tag = rest.split('/').next().unwrap_or(rest);
    (!tag.is_empty()).then(|| tag.to_string())
}

pub fn fetch_latest_release_tag() -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("ww-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("初始化网络客户端失败：{error}"))?;
    let response = client
        .get(LATEST_RELEASE_URL)
        .send()
        .map_err(|error| format!("请求 GitHub 失败：{error}"))?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Err("GitHub 仓库或 Release 尚未发布".into());
    }
    if !status.is_success() {
        return Err(format!("GitHub 返回 {status}"));
    }
    parse_release_tag(response.url().path())
        .ok_or_else(|| "GitHub 最新 Release 地址里没有版本 tag".to_string())
}

#[cfg(test)]
mod tests {
    use super::{is_newer_version, parse_release_tag};

    #[test]
    fn parses_release_tag_from_redirect_path() {
        assert_eq!(
            parse_release_tag("/timetetng/ww-launcher/releases/tag/v0.2.1").as_deref(),
            Some("v0.2.1")
        );
        assert_eq!(
            parse_release_tag("/timetetng/ww-launcher/releases/tag/v0.2.1/").as_deref(),
            Some("v0.2.1")
        );
        assert!(parse_release_tag("/timetetng/ww-launcher/releases").is_none());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.1.0-beta", "0.1.0"));
    }

    #[test]
    #[ignore]
    fn github_latest_smoke() {
        eprintln!("{:?}", super::fetch_latest_release_tag());
    }
}
