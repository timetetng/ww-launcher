mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;

use common::{TestEnv, assert_code, assert_success, parse_json, text};
use serde_json::Value;

fn spawn_mock_gacha_server(expected: usize) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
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
                r#"[{"cardPoolType":"1","resourceId":1504,"qualityLevel":5,"resourceType":"角色","name":"今汐","count":1,"time":"2025-03-28 10:19:50"}]"#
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
        }
    });
    (format!("http://{addr}/gacha/record/query"), handle)
}

#[test]
fn gacha_import_url_and_stats_share_cache() {
    let env = TestEnv::new("gacha-cli");
    let export = env.root.join("export.json");
    fs::write(
        &export,
        r#"{
            "info": {"export_app": "XutheringWavesUID", "uid": "100000001"},
            "list": [
                {"cardPoolType": "角色精准调谐", "resourceId": 1504, "qualityLevel": 5, "resourceType": "角色", "name": "今汐", "count": 1, "time": "2025-03-27 10:19:50"}
            ]
        }"#,
    )
    .unwrap();

    let export_str = export.to_string_lossy().into_owned();
    let (value, output) = env.run_json(&["--json", "gacha", "import", &export_str]);
    assert_code(&output, 0);
    assert_success(&value, "gacha.import");
    assert_eq!(value["data"]["format"], "xwuid");
    assert_eq!(value["data"]["added"], 1);
    assert_eq!(value["data"]["total"], 1);

    let (endpoint, handle) = spawn_mock_gacha_server(13);
    let url = "player_id=100000001&record_id=fd446edbbea412bf1947ebfcf408accb&svr_id=76402e5b20be2c39f095a152090afddc&gacha_type=1";
    let output = env
        .command(&["--json", "gacha", "url", url])
        .env("WW_LAUNCHER_GACHA_ENDPOINT", &endpoint)
        .output()
        .expect("run gacha url");
    assert_code(&output, 0);
    let value: Value = parse_json(&output);
    assert_success(&value, "gacha.url");
    assert_eq!(value["data"]["added"], 1);
    assert_eq!(value["data"]["total"], 2);
    handle.join().unwrap();

    let (value, output) = env.run_json(&["--json", "gacha", "stats"]);
    assert_code(&output, 0);
    assert_success(&value, "gacha.stats");
    assert_eq!(value["data"]["uid"], "100000001");
    assert_eq!(value["data"]["total"], 2);
    assert_eq!(value["data"]["rank_s_count"], 2);
    assert!(
        value["data"]["pools"]
            .as_array()
            .is_some_and(|pools| !pools.is_empty())
    );

    let output = env
        .command(&["--json", "gacha", "url", "not-a-url"])
        .output()
        .expect("run invalid gacha url");
    assert_code(&output, 1);
    let value: Value = parse_json(&output);
    assert!(!value["ok"].as_bool().unwrap());
    assert!(text(&output.stderr).contains("错误") || value["error"].is_string());
}
