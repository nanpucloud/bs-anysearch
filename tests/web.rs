use bs_anysearch_engine::registry::WEB;
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(symbols: &[&str], config: Config) -> Request {
    Request {
        action: "query".to_string(),
        capability: Some(WEB.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: symbols.iter().map(|value| value.to_string()).collect(),
        config,
        ..Default::default()
    }
}

#[tokio::test]
async fn web_search_maps_results_and_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "request_id": "rid-1",
            "data": {
                "results": [
                    {
                        "title": "标题",
                        "url": "https://example.com/a",
                        "snippet": "摘要",
                        "content": "正文",
                        "published_at": "2026-12-17T08:00:00Z"
                    },
                    {
                        "title": "",
                        "url": "",
                        "snippet": "无链接",
                        "content": "结构化",
                        "published_at": ""
                    }
                ],
                "metadata": {"total_results": 2, "search_time_ms": 12}
            }
        })))
        .mount(&server)
        .await;

    let config = Config {
        base_url: Some(server.uri()),
        max_results: Some(3),
        ..Default::default()
    };
    let rows = dispatch(&request(&["测试 查询"], config))
        .await
        .expect("rows");

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["symbol"], "https://example.com/a");
    assert_eq!(rows[0]["event_time"], "2026-12-17T08:00:00");
    assert_eq!(rows[0]["knowledge_time"], "2026-12-17T12:00:00");
    assert_eq!(rows[0]["fields"]["rank"], 1.0);
    assert_eq!(rows[0]["fields"]["url_valid"], 1);
    assert_eq!(rows[0]["text_fields"]["title"], "标题");
    assert_eq!(rows[0]["text_fields"]["request_id"], "rid-1");
    assert_eq!(rows[1]["symbol"], "anysearch:1");
    assert_eq!(rows[1]["fields"]["url_valid"], 0);

    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["query"], "测试 查询");
    assert_eq!(body["max_results"], 3);
}

#[tokio::test]
async fn empty_results_return_no_rows() {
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

    let config = Config {
        base_url: Some(server.uri()),
        ..Default::default()
    };
    let rows = dispatch(&request(&["空"], config)).await.expect("rows");
    assert!(rows.is_empty());
}

#[tokio::test]
async fn content_is_capped_and_can_be_disabled() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "data": {
                "results": [{"title": "t", "url": "https://example.com", "content": "0123456789"}],
                "metadata": {"total_results": 1, "search_time_ms": 1}
            }
        })))
        .mount(&server)
        .await;

    let config = Config {
        base_url: Some(server.uri()),
        content_limit: Some(4),
        ..Default::default()
    };
    let rows = dispatch(&request(&["q"], config)).await.expect("rows");
    assert_eq!(rows[0]["text_fields"]["content"], "0123");
    assert_eq!(rows[0]["fields"]["content_truncated"], 1);

    let config = Config {
        base_url: Some(server.uri()),
        include_content: Some(false),
        ..Default::default()
    };
    let rows = dispatch(&request(&["q"], config)).await.expect("rows");
    assert!(rows[0]["text_fields"].get("content").is_none());
}

#[tokio::test]
async fn relative_published_at_falls_back_to_as_of() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "data": {
                "results": [{"title": "t", "url": "https://example.com", "published_at": "3 hours ago"}],
                "metadata": {"total_results": 1, "search_time_ms": 1}
            }
        })))
        .mount(&server)
        .await;

    let config = Config {
        base_url: Some(server.uri()),
        ..Default::default()
    };
    let rows = dispatch(&request(&["q"], config)).await.expect("rows");
    assert_eq!(rows[0]["event_time"], "2026-12-17T12:00:00");
    assert_eq!(rows[0]["text_fields"]["published_at_raw"], "3 hours ago");
}

#[tokio::test]
async fn max_results_is_clamped_to_ten() {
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

    let config = Config {
        base_url: Some(server.uri()),
        max_results: Some(21),
        ..Default::default()
    };
    dispatch(&request(&["q"], config)).await.expect("rows");
    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["max_results"], 10);
}

#[tokio::test]
async fn missing_query_is_rejected_before_http() {
    let config = Config {
        base_url: Some("http://127.0.0.1:1".to_string()),
        ..Default::default()
    };
    let error = dispatch(&request(&["  "], config)).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_request");
}

#[tokio::test]
async fn read_action_is_rejected() {
    let mut item = request(&["q"], Config::default());
    item.action = "read".to_string();
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_action");
}
