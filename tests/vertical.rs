use bs_anysearch_engine::registry::{EXTRACT, SUB_DOMAINS, VERTICAL, WEB};
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::{json, Map, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn base_request(capability: &str, symbols: &[&str], as_of: &str) -> Request {
    Request {
        action: "query".to_string(),
        capability: Some(capability.to_string()),
        domain: Some("special_data".to_string()),
        as_of: as_of.to_string(),
        symbols: symbols.iter().map(|value| value.to_string()).collect(),
        config: Config::default(),
        ..Default::default()
    }
}

#[tokio::test]
async fn vertical_requires_tag() {
    let error = dispatch(&base_request(VERTICAL, &["q"], "2026-12-17T12:00:00"))
        .await
        .unwrap_err();
    assert_eq!(error.0, "anysearch.tag_required");
}

#[tokio::test]
async fn finance_news_fills_date_range_from_as_of() {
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

    let mut params = Map::new();
    params.insert("market".to_string(), json!("CN"));
    params.insert("type".to_string(), json!("long_form"));
    let mut item = base_request(VERTICAL, &["A股"], "2026-12-17T20:00:00");
    item.config = Config {
        base_url: Some(server.uri()),
        tag: Some("finance.news".to_string()),
        params,
        ..Default::default()
    };
    dispatch(&item).await.expect("rows");

    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["tag"], "finance.news");
    assert_eq!(body["params"]["market"], "CN");
    assert_eq!(body["params"]["type"], "long_form");
    assert_eq!(body["params"]["date_range"], "2026-12-18..2026-12-18");
}

#[tokio::test]
async fn explicit_params_are_passed_through() {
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

    let mut params = Map::new();
    params.insert("lang".to_string(), json!("rust"));
    let mut item = base_request(VERTICAL, &["tokio"], "2026-12-17T12:00:00");
    item.config = Config {
        base_url: Some(server.uri()),
        tag: Some("code.snippet".to_string()),
        params,
        ..Default::default()
    };
    dispatch(&item).await.expect("rows");

    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["params"]["lang"], "rust");
}

#[tokio::test]
async fn extract_rejects_non_http_url() {
    let error = dispatch(&base_request(
        EXTRACT,
        &["file:///etc/passwd"],
        "2026-12-17T12:00:00",
    ))
    .await
    .unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_url");
}

#[tokio::test]
async fn sub_domains_repeats_domain_and_dedupes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/sub-domains"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "request_id": "rid-sub",
            "data": {
                "domains": [{
                    "domain": "finance",
                    "description": "金融",
                    "sub_domains": [{
                        "sub_domain": "finance.news",
                        "description": "新闻",
                        "params": {
                            "market": {"description": "市场", "required": true},
                            "type": {"description": "类型", "required": true},
                            "symbol": {"description": "标的", "required": false}
                        }
                    }]
                }]
            }
        })))
        .mount(&server)
        .await;

    let mut item = base_request(SUB_DOMAINS, &["finance", "finance"], "2026-12-17T12:00:00");
    item.config = Config {
        base_url: Some(server.uri()),
        ..Default::default()
    };
    let rows = dispatch(&item).await.expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["symbol"], "finance.news");
    assert_eq!(rows[0]["fields"]["param_count"], 3);
    assert_eq!(rows[0]["fields"]["required_count"], 2);
    assert_eq!(rows[0]["text_fields"]["request_id"], "rid-sub");
    assert!(rows[0]["text_fields"]["params_json"]
        .as_str()
        .unwrap()
        .contains("market"));

    let received = server.received_requests().await.expect("requests");
    let pairs: Vec<(String, String)> = received[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(pairs, vec![("domain".to_string(), "finance".to_string())]);
}

#[tokio::test]
async fn sub_domains_rejects_more_than_five() {
    let error = dispatch(&base_request(
        SUB_DOMAINS,
        &["a", "b", "c", "d", "e", "f"],
        "2026-12-17T12:00:00",
    ))
    .await
    .unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_request");
}

#[tokio::test]
async fn web_capability_does_not_send_tag() {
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
    let mut item = base_request(WEB, &["q"], "2026-12-17T12:00:00");
    item.config = Config {
        base_url: Some(server.uri()),
        tag: Some("finance.news".to_string()),
        ..Default::default()
    };
    dispatch(&item).await.expect("rows");
    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert!(body.get("tag").is_none());
}
