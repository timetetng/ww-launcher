use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ww_launcher::backend::{BackendClient, BackendError};

use crate::model::{
    APPLY_POLICY_IMMEDIATE, APPLY_POLICY_WAIT, AppSettings, CleanCategory, RealStatus,
    ResourceTier, UpdateCheck,
};
use crate::wallpaper::{self, CustomImage, WallpaperPackItem, WallpaperPackStatus};

pub fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or_default()
}

pub fn launch_tier(
    status: Option<&RealStatus>,
    resources: Option<&[ResourceTier]>,
) -> Option<String> {
    status
        .and_then(|status| status.active_tier.clone())
        .or_else(|| {
            resources.and_then(|rows| {
                rows.iter()
                    .find(|row| row.installed())
                    .map(|row| row.tier.to_ascii_lowercase())
            })
        })
}

pub fn game_update_should_apply(check: &UpdateCheck, now: f64) -> bool {
    if !check.game_update_available {
        return false;
    }
    match check.game_update_apply_policy.as_str() {
        APPLY_POLICY_IMMEDIATE => true,
        APPLY_POLICY_WAIT => false,
        _ => {
            if !check.game_update_predownload {
                return true;
            }
            check.maintenance_end.is_some_and(|end| now >= end)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameUpdatePlan {
    Apply,
    Update,
    Download,
}

impl GameUpdatePlan {
    pub fn action(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Update => "update",
            Self::Download => "download",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameUpdateDecision {
    NotAvailable,
    Waiting,
    Run(GameUpdatePlan),
}

pub fn game_update_plan(check: &UpdateCheck, now: f64) -> GameUpdateDecision {
    if !check.game_update_available {
        return GameUpdateDecision::NotAvailable;
    }
    let apply_now = game_update_should_apply(check, now);
    if check.game_update_cached {
        if apply_now {
            GameUpdateDecision::Run(GameUpdatePlan::Apply)
        } else {
            GameUpdateDecision::Waiting
        }
    } else if apply_now {
        GameUpdateDecision::Run(GameUpdatePlan::Update)
    } else {
        GameUpdateDecision::Run(GameUpdatePlan::Download)
    }
}

pub fn execute_game_update(
    client: &BackendClient,
    path: &Path,
    plan: GameUpdatePlan,
) -> (String, Result<Value, BackendError>) {
    match plan {
        GameUpdatePlan::Apply => (
            plan.action().to_string(),
            client.incremental(path, "apply", false, None, true),
        ),
        GameUpdatePlan::Update => (
            plan.action().to_string(),
            client
                .incremental(path, "download", false, None, false)
                .and_then(|_| client.incremental(path, "apply", false, None, true)),
        ),
        GameUpdatePlan::Download => (
            plan.action().to_string(),
            client.incremental(path, "download", false, None, false),
        ),
    }
}

pub fn resource_state<'a>(resources: Option<&'a [ResourceTier]>, tier: &str) -> &'a str {
    resources
        .and_then(|rows| rows.iter().find(|row| row.tier.eq_ignore_ascii_case(tier)))
        .map(|row| row.state.as_str())
        .unwrap_or("missing")
}

pub fn install_resource(
    client: &BackendClient,
    path: &Path,
    tier: &str,
    resources: Option<&[ResourceTier]>,
    force: bool,
    force_md5: Option<bool>,
    config_url: Option<&str>,
) -> Result<Value, BackendError> {
    let force_md5 = force_md5.unwrap_or_else(|| resource_state(resources, tier) == "unverified");
    client.resource_install(path, tier, config_url, force_md5, force)
}

pub fn resolve_clean_targets(
    categories: &[CleanCategory],
    keys: &[String],
) -> Result<Vec<(String, Option<String>)>, String> {
    let mut resolved: Vec<(String, Option<String>)> = Vec::new();
    for key in keys {
        let target = categories
            .iter()
            .flat_map(|category| category.targets.iter())
            .find(|target| &target.key == key)
            .ok_or_else(|| format!("未找到清理项：{key}"))?;
        if target.empty {
            return Err(format!("清理项为空，无法清理：{key}"));
        }
        if let Some(reason) = &target.blocked {
            return Err(format!("清理项当前不可清理：{key}（{reason}）"));
        }
        if resolved.iter().any(|(existing, _)| existing == key) {
            continue;
        }
        resolved.push((key.clone(), target.server.clone()));
    }
    if resolved.is_empty() {
        return Err("请至少指定一个清理项".into());
    }
    Ok(resolved)
}

pub fn prepare_custom_wallpaper(
    settings: &AppSettings,
    kind: &str,
    raw: &str,
) -> Result<(AppSettings, Vec<CustomImage>), String> {
    let resolved = wallpaper::resolve_user_path(raw);
    let path =
        std::fs::canonicalize(&resolved).map_err(|_| "找不到选择的图片或目录。".to_string())?;
    let images = wallpaper::validate_custom(kind, &path)?;
    let mut next = settings.clone();
    next.custom_wallpaper_kind = Some(kind.to_string());
    next.custom_wallpaper_path = Some(path.to_string_lossy().into_owned());
    next.wallpaper_source = "custom".into();
    next.wallpaper = None;
    Ok((next, images))
}

pub const BUILTIN_WALLPAPER_KEYS: [&str; 3] = ["night", "jade", "amber"];

pub fn installed_wallpaper_pack_items(
    pack: &WallpaperPackStatus,
) -> Option<Vec<&WallpaperPackItem>> {
    if pack.installed_count > 0 {
        let mut items: Vec<&WallpaperPackItem> =
            pack.items.iter().filter(|item| item.installed).collect();
        items.sort_by_key(|item| item.order);
        Some(items)
    } else {
        None
    }
}

pub fn available_wallpaper_keys(pack: &WallpaperPackStatus) -> Vec<String> {
    match installed_wallpaper_pack_items(pack) {
        Some(items) => items
            .into_iter()
            .map(|item| format!("pack:{}", item.id))
            .collect(),
        None => BUILTIN_WALLPAPER_KEYS
            .iter()
            .map(|key| (*key).to_string())
            .collect(),
    }
}

pub fn custom_wallpaper_keys(settings: &AppSettings) -> Vec<String> {
    wallpaper::collect_custom_images(
        settings.custom_wallpaper_kind.as_deref(),
        settings.custom_wallpaper_path.as_deref(),
    )
    .into_iter()
    .map(|image| format!("custom:{}", image.path.display()))
    .collect()
}

pub fn available_wallpaper_keys_for(
    settings: &AppSettings,
    pack: &WallpaperPackStatus,
) -> Vec<String> {
    let official = available_wallpaper_keys(pack);
    let custom = custom_wallpaper_keys(settings);
    let mut keys = Vec::new();
    let (first, second) = if settings.wallpaper_source == "custom" && !custom.is_empty() {
        (custom, official)
    } else {
        (official, custom)
    };
    for key in first.into_iter().chain(second) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

pub fn clear_custom_wallpaper(settings: &mut AppSettings) {
    settings.wallpaper_source = "official".into();
    settings.custom_wallpaper_kind = None;
    settings.custom_wallpaper_path = None;
    settings.wallpaper = None;
}

pub fn delete_clean_targets(
    client: &BackendClient,
    path: &Path,
    targets: &[(String, Option<String>)],
) -> Result<Value, BackendError> {
    let mut deleted = 0usize;
    for (key, server) in targets {
        client.clean_delete(path, key, true, server.as_deref())?;
        deleted += 1;
    }
    Ok(json!({ "deleted": deleted }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(available: bool, cached: bool, predownload: bool, end: Option<f64>) -> UpdateCheck {
        UpdateCheck {
            game_update_available: available,
            game_update_cached: cached,
            game_update_predownload: predownload,
            maintenance_end: end,
            ..UpdateCheck::default()
        }
    }

    fn resource(tier: &str, state: &str, active: bool) -> ResourceTier {
        ResourceTier {
            tier: tier.to_string(),
            state: state.to_string(),
            present: state == "installed",
            active,
        }
    }

    #[test]
    fn plans_game_updates_from_check_state() {
        assert_eq!(
            game_update_plan(&update(false, false, false, None), 10.0),
            GameUpdateDecision::NotAvailable
        );
        assert_eq!(
            game_update_plan(&update(true, false, false, None), 10.0),
            GameUpdateDecision::Run(GameUpdatePlan::Update)
        );
        assert_eq!(
            game_update_plan(&update(true, true, false, None), 10.0),
            GameUpdateDecision::Run(GameUpdatePlan::Apply)
        );
        assert_eq!(
            game_update_plan(&update(true, false, true, Some(20.0)), 10.0),
            GameUpdateDecision::Run(GameUpdatePlan::Download)
        );
        assert_eq!(
            game_update_plan(&update(true, false, true, Some(5.0)), 10.0),
            GameUpdateDecision::Run(GameUpdatePlan::Update)
        );
        assert_eq!(
            game_update_plan(&update(true, true, true, Some(20.0)), 10.0),
            GameUpdateDecision::Waiting
        );
    }

    #[test]
    fn backend_apply_policy_overrides_legacy_predownload_guess() {
        let formal_after_predownload = UpdateCheck {
            game_update_available: true,
            game_update_predownload: true,
            game_update_cached: true,
            game_update_apply_policy: APPLY_POLICY_IMMEDIATE.into(),
            ..UpdateCheck::default()
        };
        assert!(game_update_should_apply(&formal_after_predownload, 10.0));
        assert_eq!(
            game_update_plan(&formal_after_predownload, 10.0),
            GameUpdateDecision::Run(GameUpdatePlan::Apply)
        );

        let waiting = UpdateCheck {
            game_update_available: true,
            game_update_predownload: false,
            game_update_cached: true,
            game_update_apply_policy: APPLY_POLICY_WAIT.into(),
            ..UpdateCheck::default()
        };
        assert!(!game_update_should_apply(&waiting, 10.0));
        assert_eq!(
            game_update_plan(&waiting, 10.0),
            GameUpdateDecision::Waiting
        );
    }

    #[test]
    fn resolves_launch_tier_and_resource_state() {
        let status = RealStatus {
            active_tier: Some("HD".into()),
            ..RealStatus::default()
        };
        assert_eq!(launch_tier(Some(&status), None).as_deref(), Some("HD"));
        let rows = vec![
            resource("SD", "missing", false),
            resource("HD", "installed", false),
        ];
        assert_eq!(launch_tier(None, Some(&rows)).as_deref(), Some("hd"));
        assert_eq!(resource_state(Some(&rows), "sd"), "missing");
        assert_eq!(resource_state(Some(&rows), "HD"), "installed");
        assert_eq!(resource_state(None, "uhd"), "missing");
    }

    #[test]
    fn wallpaper_keys_include_custom_pool() {
        let dir = std::env::temp_dir().join(format!("ww-ops-wallpaper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("pic.png");
        std::fs::write(&image, b"x").unwrap();
        let canonical = std::fs::canonicalize(&image).unwrap();
        let mut settings = AppSettings::default();
        settings.custom_wallpaper_kind = Some("file".into());
        settings.custom_wallpaper_path = Some(canonical.display().to_string());
        let key = format!("custom:{}", canonical.display());
        assert_eq!(custom_wallpaper_keys(&settings), vec![key.clone()]);
        let pack = WallpaperPackStatus::default();
        settings.wallpaper_source = "custom".into();
        let keys = available_wallpaper_keys_for(&settings, &pack);
        assert_eq!(keys.first().map(String::as_str), Some(key.as_str()));
        assert!(keys.iter().any(|candidate| candidate == "night"));
        settings.wallpaper_source = "official".into();
        let keys = available_wallpaper_keys_for(&settings, &pack);
        assert!(keys.iter().any(|candidate| candidate == &key));
        assert_eq!(keys.first().map(String::as_str), Some("night"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wallpaper_keys_follow_installed_pack_pool() {
        let empty = WallpaperPackStatus::default();
        assert_eq!(
            available_wallpaper_keys(&empty),
            vec!["night".to_string(), "jade".to_string(), "amber".to_string()]
        );
        let pack = WallpaperPackStatus {
            installed_count: 1,
            total_count: 2,
            items: vec![
                WallpaperPackItem {
                    order: 2,
                    id: "b".into(),
                    title: "B".into(),
                    tab: "t".into(),
                    file: "b.png".into(),
                    source_url: String::new(),
                    width: 1,
                    height: 1,
                    bytes: 1,
                    sha256: String::new(),
                    position: String::new(),
                    accent: [0, 0, 0],
                    theme: None,
                    path: std::path::PathBuf::from("b.png"),
                    installed: false,
                },
                WallpaperPackItem {
                    order: 1,
                    id: "a".into(),
                    title: "A".into(),
                    tab: "t".into(),
                    file: "a.png".into(),
                    source_url: String::new(),
                    width: 1,
                    height: 1,
                    bytes: 1,
                    sha256: String::new(),
                    position: String::new(),
                    accent: [0, 0, 0],
                    theme: None,
                    path: std::path::PathBuf::from("a.png"),
                    installed: true,
                },
            ],
            ..WallpaperPackStatus::default()
        };
        assert_eq!(available_wallpaper_keys(&pack), vec!["pack:a".to_string()]);
    }

    #[test]
    fn rejects_unknown_empty_or_blocked_clean_targets() {
        let categories = vec![CleanCategory {
            label: "c".into(),
            description: String::new(),
            targets: vec![
                crate::model::CleanTarget {
                    key: "ok".into(),
                    label: "ok".into(),
                    cleanup: "cache".into(),
                    server: Some("cn".into()),
                    active: false,
                    empty: false,
                    detail: String::new(),
                    usage: crate::model::CleanUsage {
                        logical: 0,
                        exclusive: 0,
                    },
                    blocked: None,
                },
                crate::model::CleanTarget {
                    key: "empty".into(),
                    label: "empty".into(),
                    cleanup: "cache".into(),
                    server: None,
                    active: false,
                    empty: true,
                    detail: String::new(),
                    usage: crate::model::CleanUsage {
                        logical: 0,
                        exclusive: 0,
                    },
                    blocked: None,
                },
                crate::model::CleanTarget {
                    key: "blocked".into(),
                    label: "blocked".into(),
                    cleanup: "cache".into(),
                    server: None,
                    active: false,
                    empty: false,
                    detail: String::new(),
                    usage: crate::model::CleanUsage {
                        logical: 0,
                        exclusive: 0,
                    },
                    blocked: Some("in use".into()),
                },
            ],
        }];
        assert_eq!(
            resolve_clean_targets(&categories, &["ok".into(), "ok".into()]).unwrap(),
            vec![("ok".to_string(), Some("cn".to_string()))]
        );
        assert!(resolve_clean_targets(&categories, &["missing".into()]).is_err());
        assert!(resolve_clean_targets(&categories, &["empty".into()]).is_err());
        assert!(resolve_clean_targets(&categories, &["blocked".into()]).is_err());
        assert!(resolve_clean_targets(&categories, &[]).is_err());
    }
}
