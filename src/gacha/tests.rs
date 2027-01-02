use std::collections::BTreeMap;

use super::api::{
    ApiError, ENDPOINT_CN, ENDPOINT_NET, build_request_body, endpoint_for, merge_record_pages,
    parse_response,
};
use super::cache::{
    decode_cache, decode_cache_gz, encode_cache, encode_cache_gz, load_cache, merge_caches,
    merge_pool_records, merge_records_preserving_existing, save_cache,
};
use super::importer::{
    ImportError, apply_import, import_mcgf_json, import_xhh_json, import_xwuid_bytes,
    import_xwuid_json,
};
use super::model::{GachaRecord, pool_code, pool_name};
use super::service::{import_file, sync_url_if_new_to, sync_url_to};
use super::stats::{compute_pool_stat, merge_pool_maps, summarize};
use super::url::{UrlError, parse_gacha_url, parse_gacha_url_with_context};
use std::collections::HashMap;

const RESPONSE_FIXTURE: &str = include_str!("fixtures/response.json");
const CACHE_FIXTURE: &str = include_str!("fixtures/cache.json");

fn record(pool: &str, quality: u32, name: &str, id: u64, time: &str) -> GachaRecord {
    GachaRecord {
        card_pool_type: pool.to_string(),
        resource_id: id,
        quality_level: quality,
        resource_type: if id >= 20000000 { "武器" } else { "角色" }.to_string(),
        name: name.to_string(),
        count: 1,
        time: time.to_string(),
        history_gap_before: false,
    }
}

/// 构造从旧到新的抽卡序列，返回按接口口径从新到旧排列的记录。
fn build_records(pool: &str, day: &str, events: &[(u32, &str, u64)]) -> Vec<GachaRecord> {
    let mut records: Vec<GachaRecord> = events
        .iter()
        .enumerate()
        .map(|(index, (quality, name, id))| {
            let time = format!("{day} 00:00:{index:02}");
            record(pool, *quality, name, *id, &time)
        })
        .collect();
    records.reverse();
    records
}

/// 角色池数据：3 垫抽后 UP（4 抽），2 垫抽后歪（3 抽），8 垫抽后大保底 UP（9 抽），
/// 最后 4 抽未出金。
fn character_pool_records() -> Vec<GachaRecord> {
    let mut events: Vec<(u32, &str, u64)> = Vec::new();
    for _ in 0..3 {
        events.push((3, "远行者长刃·辟路", 21010043));
    }
    events.push((5, "今汐", 1504));
    for _ in 0..2 {
        events.push((3, "远行者长刃·辟路", 21010043));
    }
    events.push((5, "卡卡罗", 1301));
    for _ in 0..8 {
        events.push((3, "远行者长刃·辟路", 21010043));
    }
    events.push((5, "今汐", 1504));
    for _ in 0..4 {
        events.push((3, "远行者长刃·辟路", 21010043));
    }
    build_records("角色精准调谐", "2025-01-01", &events)
}

fn character_pool_stat() -> super::stats::PoolStat {
    compute_pool_stat("角色精准调谐", &character_pool_records())
}

#[test]
fn pool_mapping_covers_thirteen_pools() {
    assert_eq!(pool_code("角色精准调谐"), Some(1));
    assert_eq!(pool_code("角色忆旅唤取"), Some(12));
    assert_eq!(pool_code("武器忆旅唤取"), Some(13));
    assert_eq!(pool_name(13), Some("武器忆旅唤取"));
    assert_eq!(pool_name(14), None);
}

#[test]
fn computes_rate_avg_and_loss_rate() {
    let stat = character_pool_stat();
    assert_eq!(stat.total, 20);
    assert_eq!(stat.rank_s_count, 3);
    assert_eq!(stat.up_count, 2);
    assert_eq!(stat.lose_count, 1);
    assert_eq!(stat.pities, vec![4, 3, 9]);
    assert!((stat.five_star_rate - 0.15).abs() < 1e-12);
    assert_eq!(stat.avg, 5.33);
    assert_eq!(stat.avg_up, 8.0);
    assert_eq!(stat.combined_avg, 8.0);
    assert_eq!(stat.loss_rate, Some(1.0 / 3.0));
    assert_eq!(stat.remain, 4);
    assert_eq!(stat.char_gold, 3);
    assert_eq!(stat.weapon_gold, 0);
    assert_eq!(
        stat.time_range.as_ref().map(|r| r.0.as_str()),
        Some("2025-01-01 00:00:00")
    );
    assert_eq!(
        stat.time_range.as_ref().map(|r| r.1.as_str()),
        Some("2025-01-01 00:00:19")
    );
}

#[test]
fn detects_big_pity_guarantee_and_next() {
    let stat = character_pool_stat();
    assert_eq!(stat.five_stars.len(), 3);
    assert!(stat.five_stars[0].is_up);
    assert!(!stat.five_stars[0].guaranteed);
    assert_eq!(stat.five_stars[1].name, "卡卡罗");
    assert!(!stat.five_stars[1].is_up);
    assert!(!stat.five_stars[1].guaranteed);
    assert_eq!(stat.five_stars[2].name, "今汐");
    assert!(stat.five_stars[2].is_up);
    assert!(stat.five_stars[2].guaranteed);
    assert_eq!(stat.guaranteed_up_count, 1);
    assert!(!stat.next_is_guaranteed);

    // 末尾五星为歪时，下一次五星是大保底。
    let records = build_records(
        "角色精准调谐",
        "2025-02-01",
        &[(3, "远行者长刃·辟路", 21010043), (5, "卡卡罗", 1301)],
    );
    let stat = compute_pool_stat("角色精准调谐", &records);
    assert!(stat.next_is_guaranteed);
    assert_eq!(stat.guaranteed_up_count, 0);

    // 武器池不做 50/50 大保底判断。
    let weapon = build_records(
        "武器精准调谐",
        "2025-02-01",
        &[(3, "源能臂铠·测肆", 21040023), (5, "时和岁稔", 21010045)],
    );
    let weapon_stat = compute_pool_stat("武器精准调谐", &weapon);
    assert!(!weapon_stat.next_is_guaranteed);
    assert_eq!(weapon_stat.guaranteed_up_count, 0);
    assert!(!weapon_stat.five_stars[0].guaranteed);
    assert_eq!(weapon_stat.loss_rate, Some(0.0));
    assert_eq!(weapon_stat.weapon_gold, 1);
}

#[test]
fn history_gap_resets_pity_counter() {
    let mut broken = build_records(
        "角色精准调谐",
        "2025-03-01",
        &[
            (3, "远行者长刃·辟路", 21010043),
            (3, "远行者长刃·辟路", 21010043),
            (5, "今汐", 1504),
        ],
    );
    let last = broken.first_mut().unwrap();
    last.history_gap_before = true;
    let stat = compute_pool_stat("角色精准调谐", &broken);
    assert_eq!(stat.pities, vec![1]);
    assert_eq!(stat.remain, 0);
}

#[test]
fn merges_multiple_pools_into_summary() {
    let mut pools: BTreeMap<String, Vec<GachaRecord>> = BTreeMap::new();
    pools.insert("角色精准调谐".into(), character_pool_records());
    let weapon = build_records(
        "武器精准调谐",
        "2025-01-02",
        &[
            (3, "远行者长刃·辟路", 21010043),
            (5, "时和岁稔", 21010045),
            (3, "远行者长刃·辟路", 21010043),
            (5, "时和岁稔", 21010045),
        ],
    );
    pools.insert("武器精准调谐".into(), weapon);

    let summary = summarize(&pools);
    assert_eq!(summary.pools.len(), 2);
    assert_eq!(summary.pools[0].pool, "角色精准调谐");
    assert_eq!(summary.pools[1].pool, "武器精准调谐");
    assert_eq!(summary.total, 24);
    assert_eq!(summary.rank_s_count, 5);
    assert_eq!(summary.up_count, 4);
    assert_eq!(summary.lose_count, 1);
    assert_eq!(summary.char_gold, 3);
    assert_eq!(summary.weapon_gold, 2);
    assert_eq!(summary.avg, 4.0);
    assert_eq!(summary.avg_up, 5.0);
    assert_eq!(summary.combined_avg, 5.0);
    assert!((summary.five_star_rate - 5.0 / 24.0).abs() < 1e-12);
    assert_eq!(summary.loss_rate, Some(0.2));
}

#[test]
fn merges_pool_maps_and_dedupes_records() {
    let full = character_pool_records();
    let split = full.len() / 2;
    let mut left = BTreeMap::new();
    left.insert("角色精准调谐".to_string(), full[split..].to_vec());
    let mut right = BTreeMap::new();
    right.insert("角色精准调谐".to_string(), full[..split + 1].to_vec());
    let merged = merge_pool_maps(&left, &right);
    assert_eq!(merged["角色精准调谐"].len(), full.len());
}

#[test]
fn parses_gacha_url_forms() {
    let full = "https://aki-gm-resources-oversea.aki-game.net/aki/gacha/index.html#/record?svr_id=6eb2a235b30d05efd77bedb5cf60999e&player_id=600435095&lang=en&gacha_id=4&gacha_type=6&svr_area=global&record_id=fd446edbbea412bf1947ebfcf408accb&resources_id=917dfa695d6c6634ee4e972bb9168f6a";
    let parsed = parse_gacha_url(full).unwrap();
    assert_eq!(parsed.player_id, "600435095");
    assert_eq!(parsed.record_id, "fd446edbbea412bf1947ebfcf408accb");
    assert_eq!(parsed.server_id, "6eb2a235b30d05efd77bedb5cf60999e");
    assert_eq!(parsed.pool_code, 6);
    assert_eq!(parsed.lang, "en");

    let query_only = "svr_id=76402e5b20be2c39f095a152090afddc&player_id=101449780&gacha_type=1&record_id=fd446edbbea412bf1947ebfcf408accb";
    let parsed = parse_gacha_url(query_only).unwrap();
    assert_eq!(parsed.lang, "zh-Hans");
    assert_eq!(parsed.pool_code, 1);

    let leading_question = format!("?{query_only}");
    assert_eq!(parse_gacha_url(&leading_question).unwrap(), parsed);

    let noisy = format!("\n  {query_only} \t");
    assert_eq!(parse_gacha_url(&noisy).unwrap(), parsed);

    let encoded = "https://example.com/record?player_id=101449780&record_id=fd446edbbea412bf1947ebfcf408accb&svr_id=76402e5b20be2c39f095a152090afddc&gacha_type=13&lang=zh-Hans&extra=1";
    let parsed = parse_gacha_url(encoded).unwrap();
    assert_eq!(parsed.pool_code, 13);

    let camel = "recordId=fd446edbbea412bf1947ebfcf408accb&playerId=600435095&svr_id=919752ae5ea09c1ced910dd668a63ffb&gachaType=12";
    let parsed = parse_gacha_url(camel).unwrap();
    assert_eq!(parsed.pool_code, 12);
    assert_eq!(parsed.player_id, "600435095");

    assert_eq!(parse_gacha_url(""), Err(UrlError::EmptyUrl));
    assert_eq!(
        parse_gacha_url("record_id=fd446edbbea412bf1947ebfcf408accb&svr_id=x&gacha_type=1"),
        Err(UrlError::Missing("player_id"))
    );
    assert_eq!(
        parse_gacha_url("player_id=1&record_id=x&svr_id=x&gacha_type=99"),
        Err(UrlError::InvalidPoolCode("99".into()))
    );
    assert_eq!(
        parse_gacha_url("player_id=abc&record_id=x&svr_id=x&gacha_type=1"),
        Err(UrlError::InvalidPlayerId("abc".into()))
    );
}

#[test]
fn builds_request_body_and_endpoint() {
    let parsed = parse_gacha_url(
        "player_id=101449780&record_id=fd446edbbea412bf1947ebfcf408accb&svr_id=76402e5b20be2c39f095a152090afddc&gacha_type=1",
    )
    .unwrap();
    let body = build_request_body(&parsed, 2);
    assert_eq!(body.player_id, "101449780");
    assert_eq!(body.card_pool_type, 2);
    assert_eq!(body.server_id, "76402e5b20be2c39f095a152090afddc");
    assert_eq!(body.language_code, "zh-Hans");
    assert_eq!(body.record_id, "fd446edbbea412bf1947ebfcf408accb");
    assert_eq!(body.card_pool_id, "");
    let value = serde_json::to_value(&body).unwrap();
    assert_eq!(value["cardPoolType"], 2);
    assert_eq!(value["cardPoolId"], "");
    assert!(value["playerId"].is_string());

    assert!(!super::api::is_international("199999999"));
    assert!(super::api::is_international("200000000"));
    assert_eq!(endpoint_for("101449780"), ENDPOINT_CN);
    assert_eq!(endpoint_for("600435095"), ENDPOINT_NET);
}

#[test]
fn parses_response_fixture_and_errors() {
    let records = parse_response(RESPONSE_FIXTURE, Some("角色精准调谐")).unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].name, "远行者长刃·辟路");
    assert_eq!(records[1].quality_level, 5);
    assert_eq!(records[1].name, "卡卡罗");

    let forced = parse_response(
        r#"{"code":0,"data":[{"cardPoolType":"角色联动唤取","resourceId":1,"qualityLevel":3,"resourceType":"武器","name":"x","count":1,"time":"2025-01-01 00:00:00"}]}"#,
        Some("角色精准调谐"),
    )
    .unwrap();
    assert_eq!(forced[0].card_pool_type, "角色精准调谐");

    let numeric = parse_response(
        r#"{"code":0,"data":[{"cardPoolType":2,"resourceId":1,"qualityLevel":5,"resourceType":"武器","name":"x","count":1,"time":"2025-01-01 00:00:00"}]}"#,
        None,
    )
    .unwrap();
    assert_eq!(numeric[0].card_pool_type, "武器精准调谐");

    let empty = parse_response(r#"{"code":0,"message":"ok"}"#, None).unwrap();
    assert!(empty.is_empty());

    let api_error = parse_response(r#"{"code":1001,"message":"expired"}"#, None).unwrap_err();
    assert_eq!(
        api_error,
        ApiError::Api {
            code: 1001,
            message: "expired".into()
        }
    );
    assert!(matches!(
        parse_response("not json", None).unwrap_err(),
        ApiError::Json(_)
    ));
}

#[test]
fn merge_record_pages_handles_overlap_and_duplicates() {
    let page_new = vec![
        record("角色精准调谐", 5, "今汐", 1504, "2025-01-01 00:00:05"),
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:04",
        ),
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:03",
        ),
    ];
    let page_old = vec![
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:04",
        ),
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:03",
        ),
        record("角色精准调谐", 4, "秧秧", 1202, "2025-01-01 00:00:02"),
    ];
    let merged = merge_record_pages(&[page_new, page_old]);
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0].time, "2025-01-01 00:00:05");
    assert_eq!(merged[3].name, "秧秧");

    // 同一时间抽到两件相同物品时保留两次。
    let duplicate = vec![
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:01",
        ),
        record(
            "角色精准调谐",
            3,
            "远行者长刃·辟路",
            21010043,
            "2025-01-01 00:00:01",
        ),
    ];
    let merged = merge_record_pages(&[duplicate.clone(), duplicate]);
    assert_eq!(merged.len(), 2);
}

#[test]
fn cache_roundtrip_and_merge() {
    let decoded = decode_cache(CACHE_FIXTURE).unwrap();
    assert_eq!(decoded.uid, "101449780");
    assert_eq!(decoded.data["角色精准调谐"].len(), 2);
    assert!(decoded.data["武器精准调谐"].is_empty());

    let mut cache = super::cache::GachaCache::default();
    cache.uid = "101449780".into();
    merge_pool_records(&mut cache, "角色精准调谐", &character_pool_records());
    let text = encode_cache(&cache).unwrap();
    let again = decode_cache(&text).unwrap();
    assert_eq!(again.data["角色精准调谐"].len(), 20);

    let combined = merge_caches(&cache, &decoded);
    assert_eq!(combined.data["角色精准调谐"].len(), 22);

    let path = std::env::temp_dir().join(format!("ww-launcher-gacha-{}.json", std::process::id()));
    save_cache(&path, &cache).unwrap();
    let loaded = load_cache(&path).unwrap();
    assert_eq!(loaded, cache);
    let _ = std::fs::remove_file(&path);
}

const XWUID_STORAGE_FIXTURE: &[u8] = include_bytes!("fixtures/xwuid_gacha_sample.json.gz");

#[test]
fn xwuid_storage_fixture_roundtrip_and_order() {
    let cache = decode_cache_gz(XWUID_STORAGE_FIXTURE).unwrap();
    assert_eq!(cache.uid, "100000001");
    assert_eq!(cache.data.len(), 13);
    let total: usize = cache.data.values().map(Vec::len).sum();
    assert_eq!(total, 3405);
    assert_eq!(cache.data["角色精准调谐"].len(), 1696);
    assert_eq!(cache.data["武器忆旅唤取"].len(), 0);
    for records in cache.data.values() {
        assert!(records.windows(2).all(|pair| pair[0].time >= pair[1].time));
    }

    let text = encode_cache(&cache).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["uid"], "100000001");
    assert_eq!(value["data_time"], "2026-10-22 13-23-00");
    for (_, name) in super::model::POOLS {
        assert!(value[name].is_u64(), "缺少顶层计数 {name}");
        assert_eq!(
            value[name].as_u64().unwrap() as usize,
            value["data"][name].as_array().unwrap().len()
        );
    }
    assert_eq!(value["角色精准调谐"], 1696);
    assert_eq!(value["角色联动唤取"], 107);
    assert_eq!(value["新手自选唤取（感恩定向唤取）"], 1);
    assert_eq!(value["data"]["角色精准调谐"][0]["cardPoolType"], "1");
    let record = &value["data"]["角色精准调谐"][0];
    for field in [
        "cardPoolType",
        "resourceId",
        "qualityLevel",
        "resourceType",
        "name",
        "count",
        "time",
    ] {
        assert!(!record[field].is_null(), "缺少记录字段 {field}");
    }

    let decoded = decode_cache(&text).unwrap();
    assert_eq!(decoded, cache);

    let gz = encode_cache_gz(&cache).unwrap();
    let again = decode_cache_gz(&gz).unwrap();
    assert_eq!(again, cache);

    let path =
        std::env::temp_dir().join(format!("ww-launcher-gacha-{}.json.gz", std::process::id()));
    save_cache(&path, &cache).unwrap();
    let loaded = load_cache(&path).unwrap();
    assert_eq!(loaded, cache);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn decode_skips_filler_and_accepts_fixture_without_counts() {
    let text = r#"{
        "uid": "100000001",
        "data_time": "2025-01-01 00-00-00",
        "角色精准调谐": 1,
        "data": {
            "角色精准调谐": [
                {"cardPoolType": "1", "resourceId": 21040023, "qualityLevel": 3, "resourceType": "武器", "name": "源能臂铠·测肆", "count": 1, "time": "2025-01-01 00:00:01", "isFiller": true},
                {"cardPoolType": "1", "resourceId": 1504, "qualityLevel": 5, "resourceType": "角色", "name": "今汐", "count": 1, "time": "2025-01-01 00:00:00"},
                {"cardPoolType": "1", "resourceId": 1301, "qualityLevel": 5, "resourceType": "角色", "name": "卡卡罗", "count": 1, "time": "2025-01-01 00:00:05"}
            ]
        }
    }"#;
    let cache = decode_cache(text).unwrap();
    let records = &cache.data["角色精准调谐"];
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].name, "卡卡罗");
    assert_eq!(records[1].name, "今汐");
    assert!(records.iter().all(|r| r.card_pool_type == "角色精准调谐"));
    assert_eq!(cache.data.len(), 13);
}

#[test]
fn imports_xwuid_export_json_and_archives() {
    let export = r#"{
        "info": {
            "export_time": "2025-03-30 14:40:55",
            "export_app": "XutheringWavesUID",
            "export_app_version": "2.0.1",
            "export_timestamp": 1743316856,
            "version": "v1.0",
            "uid": "100000001"
        },
        "list": [
            {"cardPoolType": "角色精准调谐", "resourceId": 1504, "qualityLevel": 5, "resourceType": "角色", "name": "今汐", "count": 1, "time": "2025-03-27 10:19:50"},
            {"cardPoolType": "角色精准调谐", "resourceId": 21040023, "qualityLevel": 3, "resourceType": "武器", "name": "源能臂铠·测肆", "count": 1, "time": "2025-03-27 10:19:51", "isFiller": true},
            {"cardPoolType": "武器精准调谐", "resourceId": 21010045, "qualityLevel": 5, "resourceType": "武器", "name": "时和岁稔", "count": 1, "time": "2025-03-27 10:20:00"}
        ]
    }"#;
    let data = import_xwuid_json(export).unwrap();
    assert_eq!(data.uid.as_deref(), Some("100000001"));
    assert_eq!(data.records.len(), 2);
    assert_eq!(data.records[0].name, "时和岁稔");
    assert_eq!(data.records[1].name, "今汐");
    assert_eq!(data.records[1].card_pool_type, "角色精准调谐");

    let gz = encode_cache_gz(&decode_cache_gz(XWUID_STORAGE_FIXTURE).unwrap()).unwrap();
    let imported = import_xwuid_bytes(&gz).unwrap();
    assert_eq!(imported.records.len(), 3405);
    assert_eq!(imported.uid.as_deref(), Some("100000001"));

    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(cursor);
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("export_100000001.json", options).unwrap();
    use std::io::Write;
    writer.write_all(export.as_bytes()).unwrap();
    let zip_bytes = writer.finish().unwrap().into_inner();
    let zipped = import_xwuid_bytes(&zip_bytes).unwrap();
    assert_eq!(zipped.records.len(), 2);
    assert_eq!(zipped.uid.as_deref(), Some("100000001"));
}

fn sample_record(pool: &str, quality: u32, name: &str, id: u64, time: &str) -> GachaRecord {
    record(pool, quality, name, id, time)
}

#[test]
fn imports_xhh_five_stars_and_preserves_existing() {
    let xhh = r#"{
        "user_info": {"uid": "100000001"},
        "gacha_record": [
            {
                "pool_type": "限定池",
                "records": [
                    {"name": "今汐", "timestamp": 1735689600, "diff": 12, "idx": 1},
                    {"name": "", "timestamp": 1735689700, "diff": 1, "idx": 9223372036854775807}
                ]
            },
            {
                "pool_type": "联动武器池",
                "records": [
                    {"name": "时和岁稔", "timestamp": 1735689800, "diff": 8, "idx": 2}
                ]
            },
            {
                "pool_type": "未知池",
                "records": [
                    {"name": "无关", "timestamp": 1735689900, "diff": 1, "idx": 3}
                ]
            }
        ]
    }"#;
    let mut ids = HashMap::new();
    ids.insert("今汐".to_string(), 1504);
    ids.insert("时和岁稔".to_string(), 21010045);
    let imported = import_xhh_json(xhh, &ids).unwrap();
    assert_eq!(imported.uid.as_deref(), Some("100000001"));
    assert_eq!(imported.records.len(), 2);
    let char_record = imported.records.iter().find(|r| r.name == "今汐").unwrap();
    assert_eq!(char_record.card_pool_type, "角色精准调谐");
    assert_eq!(char_record.quality_level, 5);
    assert_eq!(char_record.resource_id, 1504);
    assert_eq!(char_record.time.len(), 19);
    let weapon_record = imported
        .records
        .iter()
        .find(|r| r.name == "时和岁稔")
        .unwrap();
    assert_eq!(weapon_record.card_pool_type, "武器联动唤取");
    assert_eq!(weapon_record.resource_type, "武器");

    let mut cache = super::cache::GachaCache::default();
    cache.uid = "100000001".into();
    let existing_time = char_record.time.clone();
    cache.data.insert(
        "角色精准调谐".into(),
        vec![
            sample_record("角色精准调谐", 5, "今汐", 1504, &existing_time),
            sample_record(
                "角色精准调谐",
                3,
                "远行者长刃·辟路",
                21010043,
                &existing_time,
            ),
        ],
    );
    let added = apply_import(&mut cache, &imported).unwrap();
    assert_eq!(added, 1);
    assert_eq!(cache.data["角色精准调谐"].len(), 2);
    assert_eq!(cache.data["角色精准调谐"][1].name, "远行者长刃·辟路");
    assert_eq!(cache.data["武器联动唤取"].len(), 1);
}

#[test]
fn imports_mcgf_five_stars_and_international_redirect() {
    let mcgf = r#"{
        "code": 0,
        "data": {
            "uid": "100000001",
            "card_analysis_json": {
                "角色精准调谐": {
                    "five_cards": [
                        {"cardPoolType": "角色精准调谐", "name": "今汐", "time": "2025-02-01 10:00:00", "resourceId": 1504, "resourceType": "角色", "draw_total": 20},
                        {"cardPoolType": "角色精准调谐", "name": "卡卡罗", "time": "2025-02-01 11:00:00", "resourceId": 1301, "resourceType": "角色", "draw_total": 80}
                    ]
                },
                "武器精确": {
                    "five_cards": [
                        {"cardPoolType": "全频调谐", "name": "时和岁稔", "time": "2025-02-01 12:00:00", "resourceId": 21010045, "resourceType": "武器", "draw_total": 10}
                    ]
                },
                "嵌套": {"version": {"five_cards": [
                    {"cardPoolType": "角色精准调谐", "name": "重复", "time": "2025-02-01 13:00:00", "resourceId": 9999, "draw_total": 1}
                ]}}
            }
        }
    }"#;
    let imported = import_mcgf_json(mcgf).unwrap();
    assert_eq!(imported.uid.as_deref(), Some("100000001"));
    assert_eq!(imported.records.len(), 3);
    let char_record = imported.records.iter().find(|r| r.name == "今汐").unwrap();
    assert_eq!(char_record.card_pool_type, "角色精准调谐");
    assert_eq!(char_record.resource_id, 1504);
    assert_eq!(char_record.quality_level, 5);
    let weapon_record = imported
        .records
        .iter()
        .find(|r| r.name == "时和岁稔")
        .unwrap();
    assert_eq!(weapon_record.card_pool_type, "武器调谐（常驻池）");
    assert!(imported.records.iter().all(|r| r.name != "重复"));

    let redirect = r#"{
        "data": {
            "uid": "100000001",
            "card_analysis_json": {
                "x": {"five_cards": [
                    {"cardPoolType": "武器精准调谐", "name": "今汐", "time": "2025-02-01 10:00:00", "resourceId": 1504, "resourceType": "角色", "draw_total": 20},
                    {"cardPoolType": "全频调谐", "name": "时和岁稔", "time": "2025-02-01 12:00:00", "resourceId": 21010045, "resourceType": "武器", "draw_total": 10}
                ]}
            }
        }
    }"#;
    let redirected = import_mcgf_json(redirect).unwrap();
    let card = redirected
        .records
        .iter()
        .find(|r| r.name == "今汐")
        .unwrap();
    assert_eq!(card.card_pool_type, "角色调谐（常驻池）");
}

#[test]
fn merge_dedupes_by_time_pool_resource_and_keeps_counts_sorted() {
    let mut cache = super::cache::GachaCache::default();
    let existing = sample_record("角色精准调谐", 5, "今汐", 1504, "2025-01-01 12:00:00");
    cache
        .data
        .insert("角色精准调谐".into(), vec![existing.clone()]);
    let incoming = vec![
        existing.clone(),
        existing.clone(),
        sample_record("角色精准调谐", 5, "卡卡罗", 1301, "2025-01-01 12:00:00"),
        sample_record("角色精准调谐", 5, "今汐", 1504, "2025-01-01 11:00:00"),
    ];
    let added = merge_records_preserving_existing(&mut cache, &incoming);
    assert_eq!(added, 2);
    let records = &cache.data["角色精准调谐"];
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].name, "今汐");
    assert_eq!(records[0].time, "2025-01-01 12:00:00");
    assert_eq!(records[1].name, "卡卡罗");
    assert_eq!(records[2].time, "2025-01-01 11:00:00");

    let encoded = encode_cache(&cache).unwrap();
    let value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(value["角色精准调谐"], 3);
    assert_eq!(value["data"]["角色精准调谐"].as_array().unwrap().len(), 3);
}

#[test]
fn rejects_corrupted_and_empty_inputs() {
    assert!(matches!(
        decode_cache(""),
        Err(super::cache::CacheError::Json(_))
    ));
    assert!(matches!(
        decode_cache("not json"),
        Err(super::cache::CacheError::Json(_))
    ));
    assert!(decode_cache_gz(b"not gzip").is_err());

    assert!(import_xwuid_json("").is_err());
    assert!(import_xwuid_json("not json").is_err());
    assert!(import_xwuid_json("{}").is_err());
    assert!(import_xwuid_bytes(&[]).is_err());
    assert!(import_xwuid_bytes(&[0x1f, 0x8b, 0x00, 0x01]).is_err());
    assert!(import_xwuid_bytes(b"PK\x03\x04bad").is_err());

    let ids = HashMap::new();
    assert!(import_xhh_json("", &ids).is_err());
    assert!(import_xhh_json("not json", &ids).is_err());
    assert!(import_xhh_json(r#"{"gacha_record":[]}"#, &ids).is_ok());
    assert!(matches!(
        import_xhh_json(
            r#"{"gacha_record":[{"pool_type":"限定池","records":[{"name":"今汐","timestamp":1,"diff":1}]}]}"#,
            &ids
        ),
        Err(ImportError::Invalid(_))
    ));
    assert!(import_mcgf_json("").is_err());
    assert!(import_mcgf_json("not json").is_err());
    assert!(import_mcgf_json("{}").unwrap().records.is_empty());
    assert!(matches!(
        import_mcgf_json(
            r#"{"data":{"card_analysis_json":{"x":{"five_cards":[{"cardPoolType":"角色精准调谐","name":"今汐","time":"bad","resourceId":1,"draw_total":1}]}}}}"#
        ),
        Err(ImportError::Invalid(_))
    ));

    let mut cache = super::cache::GachaCache::default();
    cache.uid = "100000001".into();
    let mismatched = super::importer::ImportedData {
        uid: Some("100000002".into()),
        records: Vec::new(),
    };
    assert!(matches!(
        apply_import(&mut cache, &mismatched),
        Err(ImportError::UidMismatch { .. })
    ));
}

fn gacha_temp_dir(label: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "ww-launcher-gacha-{label}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn spawn_mock_gacha_server(expected: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let mut bodies = Vec::new();
        for _ in 0..expected {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                let read = stream.read(&mut chunk).unwrap();
                if read == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..read]);
                if header_end.is_none()
                    && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                    for line in headers.lines() {
                        if let Some(value) = line.strip_prefix("content-length:") {
                            content_len = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(head) = header_end
                    && buf.len() >= head + content_len
                {
                    break;
                }
            }
            let body = String::from_utf8_lossy(&buf[header_end.unwrap_or(0)..]).to_string();
            let featured = body.contains("\"cardPoolType\":1,");
            let data = if featured {
                r#"[{"cardPoolType":"1","resourceId":1504,"qualityLevel":5,"resourceType":"角色","name":"今汐","count":1,"time":"2025-03-27 10:19:50"}]"#
            } else {
                "[]"
            };
            let response_body = format!(r#"{{"code":0,"message":"ok","data":{data}}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.flush().unwrap();
            bodies.push(body);
        }
        bodies
    });
    (format!("http://{addr}/gacha/record/query"), handle)
}

#[test]
fn parses_xwuid_log_snippets_and_fallbacks() {
    let uid = Some("101449780");
    let parsed = parse_gacha_url_with_context(
        "{recordId:fd446edbbea412bf1947ebfcf408accb,playerId:101449780}",
        None,
        None,
    )
    .unwrap();
    assert_eq!(parsed.record_id, "fd446edbbea412bf1947ebfcf408accb");
    assert_eq!(parsed.player_id, "101449780");
    assert_eq!(parsed.server_id, "76402e5b20be2c39f095a152090afddc");
    assert_eq!(parsed.pool_code, 1);

    let bare = parse_gacha_url_with_context("fd446edbbea412bf1947ebfcf408accb", uid, None).unwrap();
    assert_eq!(bare.record_id, "fd446edbbea412bf1947ebfcf408accb");
    assert_eq!(bare.player_id, "101449780");
    assert_eq!(bare.server_id, "76402e5b20be2c39f095a152090afddc");

    let custom_server = parse_gacha_url_with_context(
        "recordId:fd446edbbea412bf1947ebfcf408accb,playerId:600435095",
        None,
        Some("6eb2a235b30d05efd77bedb5cf60999e"),
    )
    .unwrap();
    assert_eq!(custom_server.server_id, "6eb2a235b30d05efd77bedb5cf60999e");

    let international = parse_gacha_url_with_context(
        "{recordId:fd446edbbea412bf1947ebfcf408accb,playerId:600435095}",
        None,
        None,
    )
    .unwrap();
    assert_eq!(international.server_id, "6eb2a235b30d05efd77bedb5cf60999e");
    let american = parse_gacha_url_with_context(
        "{recordId:fd446edbbea412bf1947ebfcf408accb,playerId:500000001}",
        None,
        None,
    )
    .unwrap();
    assert_eq!(american.server_id, "591d6af3a3090d8ea00d8f86cf6d7501");

    assert_eq!(
        parse_gacha_url_with_context("fd446edbbea412bf1947ebfcf408accb", None, None),
        Err(UrlError::Missing("player_id"))
    );
}

#[test]
fn service_import_file_detects_and_merges() {
    let dir = gacha_temp_dir("import");
    let cache = dir.join("gacha_logs.json.gz");
    let file = dir.join("export.json");
    std::fs::write(
        &file,
        r#"{
            "info": {"export_app": "XutheringWavesUID", "uid": "100000001"},
            "list": [
                {"cardPoolType": "角色精准调谐", "resourceId": 1504, "qualityLevel": 5, "resourceType": "角色", "name": "今汐", "count": 1, "time": "2025-03-27 10:19:50"}
            ]
        }"#,
    )
    .unwrap();
    let first = import_file(&file, &cache).unwrap();
    assert_eq!(first.format.as_str(), "xwuid");
    assert_eq!(first.uid, "100000001");
    assert_eq!(first.added, 1);
    assert_eq!(first.total, 1);
    assert!(cache.exists());
    let second = import_file(&file, &cache).unwrap();
    assert_eq!(second.added, 0);
    assert_eq!(second.total, 1);
    let loaded = load_cache(&cache).unwrap();
    assert_eq!(loaded.data["角色精准调谐"].len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn service_sync_url_merges_pools_and_skips_same_url() {
    let dir = gacha_temp_dir("sync");
    let cache = dir.join("gacha_logs.json.gz");
    let (endpoint, handle) = spawn_mock_gacha_server(39);
    let url = "https://aki-gm-resources-oversea.aki-game.net/aki/gacha/index.html#/record?svr_id=6eb2a235b30d05efd77bedb5cf60999e&player_id=600435095&lang=en&gacha_id=4&gacha_type=6&svr_area=global&record_id=fd446edbbea412bf1947ebfcf408accb&resources_id=917dfa695d6c6634ee4e972bb9168f6a";

    let first = sync_url_to(&cache, url, Some(&endpoint), std::time::Duration::ZERO).unwrap();
    assert_eq!(first.uid, "600435095");
    assert_eq!(first.added, 1);
    assert_eq!(first.total, 1);
    assert_eq!(first.pools_with_records, 1);

    let again = sync_url_to(&cache, url, Some(&endpoint), std::time::Duration::ZERO).unwrap();
    assert_eq!(again.added, 0);
    assert_eq!(again.total, 1);

    let snippet = "{recordId:fd446edbbea412bf1947ebfcf408accb,playerId:600435095}";
    let third = sync_url_to(&cache, snippet, Some(&endpoint), std::time::Duration::ZERO).unwrap();
    assert_eq!(third.added, 0);
    assert_eq!(third.total, 1);

    let bodies = handle.join().unwrap();
    assert_eq!(bodies.len(), 39);
    assert!(bodies[0].contains("\"cardPoolType\":1"));
    assert!(bodies[0].contains("\"playerId\":\"600435095\""));
    assert!(bodies[0].contains("\"serverId\":\"6eb2a235b30d05efd77bedb5cf60999e\""));

    let loaded = load_cache(&cache).unwrap();
    assert_eq!(loaded.uid, "600435095");
    assert_eq!(loaded.data["角色精准调谐"].len(), 1);
    assert_eq!(loaded.data["角色精准调谐"][0].name, "今汐");
    let state = std::fs::read_to_string(super::service::sync_state_path(&cache)).unwrap();
    assert!(state.contains("6eb2a235b30d05efd77bedb5cf60999e"));

    let (endpoint2, handle2) = spawn_mock_gacha_server(13);
    let skipped =
        sync_url_if_new_to(&cache, snippet, Some(&endpoint2), std::time::Duration::ZERO).unwrap();
    assert!(skipped.is_none());
    let state_path = super::service::sync_state_path(&cache);
    let mut state: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    state["last_sync_at"] = serde_json::json!(0);
    std::fs::write(&state_path, serde_json::to_string(&state).unwrap()).unwrap();
    let refreshed =
        sync_url_if_new_to(&cache, snippet, Some(&endpoint2), std::time::Duration::ZERO).unwrap();
    assert_eq!(refreshed.unwrap().added, 0);
    assert_eq!(handle2.join().unwrap().len(), 13);
    let _ = std::fs::remove_dir_all(&dir);
}
