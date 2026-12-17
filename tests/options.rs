use bs_anysearch_engine::registry::{VERTICAL, WEB};
use bs_anysearch_engine::request::OptionsInput;
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::{json, Map, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn base(capability: &str, config: Config) -> Request {
    Request {
        action: "query".to_string(),
        capability: Some(capability.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T20:00:00".to_string(),
        symbols: vec!["ignored".to_string()],
        config,
        ..Default::default()
    }
}

#[tokio::test]
async fn per_request_fields_override_config() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "data": {"results": [], "metadata": {"total_results": 0, "search_time_ms": 1}}
        })))
        .mount(&server)
        .await;

    let mut item = base(
        VERTICAL,
        Config {
            base_url: Some(server.uri()),
            max_results: Some(1),
            tag: Some("code.snippet".to_string()),
            ..Default::default()
        },
    );
    item.query = Some("A股".to_string());
    item.tag = Some("finance.news".to_string());
    let mut params = Map::new();
    params.insert("market".to_string(), json!("CN"));
    params.insert("type".to_string(), json!("long_form"));
    item.params = Some(params);
    item.options = OptionsInput {
        max_results: Some(3),
        zone: Some("cn".to_string()),
        language: Some("zh-CN".to_string()),
        include_content: Some(false),
        content_limit: Some(10),
        extract_limit: None,
        format: Some("markdown".to_string()),
        items: None,
    };

    dispatch(&item).await.expect("rows");
    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["query"], "A股");
    assert_eq!(body["max_results"], 3);
    assert_eq!(body["tag"], "finance.news");
    assert_eq!(body["params"]["market"], "CN");
    assert_eq!(body["params"]["date_range"], "2026-12-18..2026-12-18");
    assert_eq!(body["zone"], "cn");
    assert_eq!(body["language"], "zh-CN");
    assert_eq!(body["format"], "markdown");
}

#[tokio::test]
async fn per_request_include_content_false_omits_content() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "data": {
                "results": [{"title": "t", "url": "https://example.com", "content": "正文"}],
                "metadata": {"total_results": 1, "search_time_ms": 1}
            }
        })))
        .mount(&server)
        .await;
    let mut item = base(
        WEB,
        Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        include_content: Some(false),
        ..Default::default()
    };
    let rows = dispatch(&item).await.expect("rows");
    assert!(rows[0]["text_fields"].get("content").is_none());
}

#[tokio::test]
async fn invalid_format_is_rejected() {
    let mut item = base(
        WEB,
        Config {
            base_url: Some("http://127.0.0.1:1".to_string()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        format: Some("xml".to_string()),
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_format");
}

#[tokio::test]
async fn invalid_zone_is_rejected() {
    let mut item = base(
        WEB,
        Config {
            base_url: Some("http://127.0.0.1:1".to_string()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        zone: Some("eu".to_string()),
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_zone");
}
