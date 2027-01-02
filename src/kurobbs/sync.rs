//! 战绩快照统一抓取：按选中账号拉取每日、深塔、海墟、矩阵与角色数据。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::api::{
    KuroClient, KuroError, MATRIX_DETAIL_PATH, ROLE_DATA_PATH, SLASH_DETAIL_PATH,
    TOWER_DETAIL_PATH, fetch_daily_with_code,
};
use super::battle::{parse_matrix_detail, parse_role_data, parse_slash_detail, parse_tower_detail};
use super::config::{DailySnapshot, SNAPSHOT_SCHEMA_VERSION, Snapshot, unix_now};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResource {
    pub name: String,
    pub path: String,
    pub code: Option<i64>,
    pub bytes: Option<u64>,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub schema_version: u32,
    pub role_id: String,
    pub server_id: String,
    pub fetched_at: i64,
    pub resources: Vec<SyncResource>,
}

impl SyncReport {
    pub fn all_ok(&self) -> bool {
        self.resources.iter().all(|resource| resource.ok)
    }

    pub fn failed_names(&self) -> Vec<String> {
        self.resources
            .iter()
            .filter(|resource| !resource.ok)
            .map(|resource| resource.name.clone())
            .collect()
    }
}

fn save_resource<T: Serialize>(
    out_dir: &Path,
    name: &str,
    fetched_at: i64,
    role_id: &str,
    server_id: &str,
    code: i64,
    data: &T,
) -> SyncResource {
    let path = out_dir.join(format!("{name}.json"));
    let snapshot = Snapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        fetched_at,
        role_id: role_id.to_string(),
        server_id: server_id.to_string(),
        data,
    };
    match super::config::save_snapshot(&path, &snapshot) {
        Ok(()) => {
            let bytes = fs::metadata(&path).ok().map(|meta| meta.len());
            SyncResource {
                name: name.to_string(),
                path: path.display().to_string(),
                code: Some(code),
                bytes,
                ok: true,
                error: None,
            }
        }
        Err(error) => SyncResource {
            name: name.to_string(),
            path: path.display().to_string(),
            code: Some(code),
            bytes: None,
            ok: false,
            error: Some(error),
        },
    }
}

fn failed_resource(name: &str, out_dir: &Path, error: &KuroError) -> SyncResource {
    SyncResource {
        name: name.to_string(),
        path: out_dir.join(format!("{name}.json")).display().to_string(),
        code: None,
        bytes: None,
        ok: false,
        error: Some(error.to_string()),
    }
}

/// 按 role/server 抓取全部战绩快照并写入 out_dir；单个资源解析失败会记录在报告里。
pub fn sync_snapshots(
    client: &KuroClient<'_>,
    token: &str,
    b_at: &mut String,
    role_id: &str,
    server_id: &str,
    out_dir: &Path,
) -> Result<SyncReport, KuroError> {
    let fetched_at = unix_now();
    let mut resources = Vec::with_capacity(5);

    match fetch_daily_with_code(client, token, b_at, role_id, server_id) {
        Ok((code, daily)) => {
            let path = out_dir.join("daily.json");
            let snapshot = DailySnapshot {
                schema_version: SNAPSHOT_SCHEMA_VERSION,
                fetched_at,
                role_id: role_id.to_string(),
                server_id: server_id.to_string(),
                data: daily,
            };
            resources.push(match super::config::save_snapshot(&path, &snapshot) {
                Ok(()) => SyncResource {
                    name: "daily".into(),
                    path: path.display().to_string(),
                    code: Some(code),
                    bytes: fs::metadata(&path).ok().map(|meta| meta.len()),
                    ok: true,
                    error: None,
                },
                Err(error) => SyncResource {
                    name: "daily".into(),
                    path: path.display().to_string(),
                    code: Some(code),
                    bytes: None,
                    ok: false,
                    error: Some(error),
                },
            });
        }
        Err(error @ (KuroError::TokenExpired | KuroError::BatExpired)) => return Err(error),
        Err(error) => resources.push(failed_resource("daily", out_dir, &error)),
    }

    let boxed = [
        ("tower", TOWER_DETAIL_PATH),
        ("slash", SLASH_DETAIL_PATH),
        ("matrix", MATRIX_DETAIL_PATH),
        ("role", ROLE_DATA_PATH),
    ];
    for (name, path) in boxed {
        match client.fetch_box_with_code(path, token, b_at, role_id, server_id, Vec::new()) {
            Ok((code, value)) => {
                let resource = match name {
                    "tower" => match parse_tower_detail(&value) {
                        Ok(report) => save_resource(
                            out_dir, name, fetched_at, role_id, server_id, code, &report,
                        ),
                        Err(error) => failed_resource(name, out_dir, &error),
                    },
                    "slash" => match parse_slash_detail(&value) {
                        Ok(report) => save_resource(
                            out_dir, name, fetched_at, role_id, server_id, code, &report,
                        ),
                        Err(error) => failed_resource(name, out_dir, &error),
                    },
                    "matrix" => match parse_matrix_detail(&value) {
                        Ok(report) => save_resource(
                            out_dir, name, fetched_at, role_id, server_id, code, &report,
                        ),
                        Err(error) => failed_resource(name, out_dir, &error),
                    },
                    _ => match parse_role_data(&value) {
                        Ok(data) => save_resource(
                            out_dir, name, fetched_at, role_id, server_id, code, &data,
                        ),
                        Err(error) => failed_resource(name, out_dir, &error),
                    },
                };
                resources.push(resource);
            }
            Err(error @ (KuroError::TokenExpired | KuroError::BatExpired)) => return Err(error),
            Err(error) => resources.push(failed_resource(name, out_dir, &error)),
        }
    }

    Ok(SyncReport {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        role_id: role_id.to_string(),
        server_id: server_id.to_string(),
        fetched_at,
        resources,
    })
}

pub fn snapshot_dir_path(out_dir: &Path, name: &str) -> PathBuf {
    out_dir.join(format!("{name}.json"))
}
