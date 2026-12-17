use bs_anysearch_engine::registry::{EXTRACT, WEB};
use bs_anysearch_engine::{dispatch, Config, Request};

/// 真实端点冒烟：`ANYSEARCH_API_KEY=... cargo test --test live -- --ignored`。
/// 不设 Key 时直接返回，避免 CI 误跑；会消耗 2 次搜索/抽取配额。
#[tokio::test]
#[ignore]
async fn live_search_and_extract() {
    if std::env::var("ANYSEARCH_API_KEY").is_err() {
        eprintln!("跳过：未设置 ANYSEARCH_API_KEY");
        return;
    }
    let search = Request {
        action: "query".to_string(),
        capability: Some(WEB.to_string()),
        domain: Some("special_data".to_string()),
        as_of: String::new(),
        symbols: vec!["AnySearch API".to_string()],
        config: Config {
            max_results: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let rows = dispatch(&search).await.expect("真实搜索失败");
    assert!(!rows.is_empty(), "真实搜索没有返回结果");

    let extract = Request {
        action: "query".to_string(),
        capability: Some(EXTRACT.to_string()),
        domain: Some("special_data".to_string()),
        as_of: String::new(),
        symbols: vec!["https://example.com".to_string()],
        config: Config::default(),
        ..Default::default()
    };
    let rows = dispatch(&extract).await.expect("真实抽取失败");
    let content = rows[0]["text_fields"]["content"]
        .as_str()
        .expect("content 文本");
    assert!(!content.is_empty(), "抽取正文为空");
}
