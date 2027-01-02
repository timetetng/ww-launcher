//! 每日快照中的官方图标下载与本地缓存。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::model::DailyData;

const ICON_TIMEOUT: Duration = Duration::from_secs(5);
const ICON_MAX_BYTES: usize = 2 * 1024 * 1024;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn energy_icon_url(data: &DailyData) -> Option<&str> {
    let url = data.energy_data.img.trim();
    (!url.is_empty()).then_some(url)
}

pub fn store_energy_icon_url(data: &DailyData) -> Option<&str> {
    let url = data.store_energy_data.as_ref()?.img.as_deref()?.trim();
    (!url.is_empty()).then_some(url)
}

pub fn ensure_icon_cached(url: &str) -> Option<PathBuf> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let path = icon_path_in(&cache_root(), url);
    if valid_cache_file(&path) {
        return Some(path);
    }
    let parent = path.parent()?;
    fs::create_dir_all(parent).ok()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(ICON_TIMEOUT)
        .build()
        .ok()?;
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().ok()?;
    if bytes.is_empty() || bytes.len() > ICON_MAX_BYTES {
        return None;
    }
    if image::guess_format(&bytes).is_err() {
        return None;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("img.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, &bytes).ok()?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    Some(path)
}

fn valid_cache_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

pub(crate) fn icon_path_in(root: &Path, url: &str) -> PathBuf {
    root.join(format!(
        "icon-{:016x}.img",
        stable_hash(url.trim().as_bytes())
    ))
}

fn stable_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn cache_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cache")
        });
    base.join("ww-launcher").join("kurobbs").join("icons")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kurobbs::model::StoreEnergyData;

    #[test]
    fn icon_url_uses_energy_data_only() {
        let mut data = DailyData::default();
        data.energy_data.img = " https://example.invalid/energy.png ".into();
        data.store_energy_data = Some(StoreEnergyData {
            img: Some("https://example.invalid/store.png".into()),
            ..Default::default()
        });
        assert_eq!(
            energy_icon_url(&data),
            Some("https://example.invalid/energy.png")
        );
        data.energy_data.img = "   ".into();
        assert_eq!(energy_icon_url(&data), None);
        let mut store_only = DailyData::default();
        store_only.store_energy_data = Some(StoreEnergyData {
            img: Some(" https://example.invalid/store.png ".into()),
            ..Default::default()
        });
        assert_eq!(
            store_energy_icon_url(&store_only),
            Some("https://example.invalid/store.png")
        );
        assert_eq!(energy_icon_url(&store_only), None);
    }

    #[test]
    fn cache_path_is_stable_and_url_specific() {
        let root = Path::new("/tmp/ww-launcher-icon-test");
        let first = icon_path_in(root, "https://example.invalid/energy.png");
        let same = icon_path_in(root, " https://example.invalid/energy.png ");
        let other = icon_path_in(root, "https://example.invalid/other.png");
        assert_eq!(first, same);
        assert_ne!(first, other);
        assert_eq!(first.parent(), Some(root));
        assert!(first.to_string_lossy().ends_with(".img"));
    }
}
