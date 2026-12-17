use bs_anysearch_engine::registry::{EXTRACT, WEB};
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn search_error(status: u16, body: Value) -> (String, String) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(&server)
        .await;
    let item = Request {
        action: "query".to_string(),
        capability: Some(WEB.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: vec!["q".to_string()],
        config: Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
        ..Default::default()
    };
    dispatch(&item).await.unwrap_err()
}

#[tokio::test]
async fn unauthorized_maps_to_stable_code() {
    let (code, message) =
        search_error(401, json!({"code": -1, "message": "Invalid API key"})).await;
    assert_eq!(code, "anysearch.unauthorized");
    assert!(message.contains("API Key"));
}

#[tokio::test]
async fn quota_exhausted_includes_request_id_and_signup() {
    let (code, message) = search_error(
        402,
        json!({
            "code": -1,
            "message": "Daily free quota exhausted.",
            "request_id": "rid-402",
            "error_code": "daily_free_quota_exhausted"
        }),
    )
    .await;
    assert_eq!(code, "anysearch.quota_exhausted");
    assert!(message.contains("rid-402"));
    assert!(message.contains("20 次/天"));
    assert!(message.contains("https://www.anysearch.com"));
}

#[tokio::test]
async fn rate_limit_maps_to_stable_code() {
    let (code, message) = search_error(429, json!({"code": -1, "message": "Rate limited"})).await;
    assert_eq!(code, "anysearch.rate_limited");
    assert!(message.contains("频率"));
}

#[tokio::test]
async fn upstream_error_maps_to_stable_code() {
    let (code, _) = search_error(502, json!({"code": -1, "message": "bad gateway"})).await;
    assert_eq!(code, "anysearch.upstream");
}

#[tokio::test]
async fn business_error_with_http_200_is_upstream() {
    let (code, message) =
        search_error(200, json!({"code": -1, "message": "upstream failure"})).await;
    assert_eq!(code, "anysearch.upstream");
    assert!(message.contains("upstream failure"));
}

#[tokio::test]
async fn invalid_json_is_invalid_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;
    let item = Request {
        action: "query".to_string(),
        capability: Some(WEB.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: vec!["q".to_string()],
        config: Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_response");
}

#[tokio::test]
async fn extract_failure_maps_to_extract_failed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/extract"))
        .respond_with(ResponseTemplate::new(422).set_body_json(json!({
            "code": -1,
            "message": "Extraction failed.",
            "error_code": "extract_failed"
        })))
        .mount(&server)
        .await;
    let item = Request {
        action: "query".to_string(),
        capability: Some(EXTRACT.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: vec!["https://example.com".to_string()],
        config: Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.extract_failed");
    assert!(error.1.contains("extract_failed"));
}

#[tokio::test]
async fn wrong_domain_is_rejected_before_http() {
    let mut item = Request {
        action: "query".to_string(),
        capability: Some(WEB.to_string()),
        domain: Some("news".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: vec!["q".to_string()],
        config: Config {
            base_url: Some("http://127.0.0.1:1".to_string()),
            ..Default::default()
        },
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_domain");
    item.domain = Some("special_data".to_string());
}
