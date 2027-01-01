use std::collections::BTreeMap;

use super::api::{
    ApiError, ENDPOINT_CN, ENDPOINT_NET, build_request_body, endpoint_for, merge_record_pages,
    parse_response,
};
use super::cache::{
    decode_cache, encode_cache, load_cache, merge_caches, merge_pool_records, save_cache,
};
use super::model::{GachaRecord, pool_code, pool_name};
use super::stats::{compute_pool_stat, merge_pool_maps, summarize};
use super::url::{UrlError, parse_gacha_url};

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
