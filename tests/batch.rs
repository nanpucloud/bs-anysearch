use bs_anysearch_engine::registry::BATCH;
use bs_anysearch_engine::request::{BatchItemInput, OptionsInput};
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::{json, Value};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(queries: &[&str], config: Config) -> Request {
    Request {
        action: "query".to_string(),
        capability: Some(BATCH.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: queries.iter().map(|query| query.to_string()).collect(),
        config,
        ..Default::default()
    }
}

fn ok_body() -> Value {
    json!({
        "code": 0,
        "message": "success",
        "request_id": "rid",
        "data": {
            "results": [{"title": "t", "url": "https://example.com", "snippet": "s"}],
            "metadata": {"total_results": 1, "search_time_ms": 1}
        }
    })
}

#[tokio::test]
async fn batch_runs_each_query_and_preserves_order() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body()))
        .mount(&server)
        .await;

    let rows = dispatch(&request(
        &["a", "b"],
        Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
    ))
    .await
    .expect("rows");

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["fields"]["batch_index"], json!(0));
    assert_eq!(rows[0]["fields"]["ok"], json!(1));
    assert_eq!(rows[0]["text_fields"]["query"], "a");
    assert_eq!(rows[1]["fields"]["batch_index"], json!(1));
    assert_eq!(rows[1]["text_fields"]["query"], "b");

    let received = server.received_requests().await.expect("requests");
    assert_eq!(received.len(), 2);
}

#[tokio::test]
async fn batch_rejects_more_than_five() {
    let error = dispatch(&request(
        &["a", "b", "c", "d", "e", "f"],
        Config {
            base_url: Some("http://127.0.0.1:1".to_string()),
            ..Default::default()
        },
    ))
    .await
    .unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_request");
}

#[tokio::test]
async fn batch_keeps_success_when_one_item_fails() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .and(body_json(json!({"query": "ok", "max_results": 10})))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .and(body_json(json!({"query": "bad", "max_results": 10})))
        .respond_with(
            ResponseTemplate::new(502).set_body_json(json!({"code": -1, "message": "boom"})),
        )
        .mount(&server)
        .await;

    let rows = dispatch(&request(
        &["ok", "bad"],
        Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
    ))
    .await
    .expect("rows");

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["fields"]["ok"], json!(1));
    assert_eq!(rows[1]["fields"]["ok"], json!(0));
    assert_eq!(rows[1]["text_fields"]["error_code"], "anysearch.upstream");
    assert_eq!(rows[1]["symbol"], "anysearch:error:1");
}

#[tokio::test]
async fn batch_applies_tag_and_format() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body()))
        .mount(&server)
        .await;

    let mut item = request(
        &["a"],
        Config {
            base_url: Some(server.uri()),
            tag: Some("finance.news".to_string()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        format: Some("markdown".to_string()),
        ..Default::default()
    };
    dispatch(&item).await.expect("rows");

    let received = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&received[0].body).expect("body");
    assert_eq!(body["tag"], "finance.news");
    assert_eq!(body["format"], "markdown");
}

#[tokio::test]
async fn batch_items_override_tag_and_format() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body()))
        .mount(&server)
        .await;

    let mut item = request(
        &[],
        Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        items: Some(vec![
            BatchItemInput {
                query: Some("a".to_string()),
                tag: Some("finance.news".to_string()),
                format: Some("markdown".to_string()),
                ..Default::default()
            },
            BatchItemInput {
                query: Some("b".to_string()),
                tag: Some("code.snippet".to_string()),
                ..Default::default()
            },
        ]),
        ..Default::default()
    };
    let rows = dispatch(&item).await.expect("rows");
    assert_eq!(rows.len(), 2);

    let received = server.received_requests().await.expect("requests");
    let bodies: Vec<Value> = received
        .iter()
        .map(|request| serde_json::from_slice(&request.body).expect("body"))
        .collect();
    let a = bodies.iter().find(|body| body["query"] == "a").expect("a");
    assert_eq!(a["tag"], "finance.news");
    assert_eq!(a["format"], "markdown");
    let b = bodies.iter().find(|body| body["query"] == "b").expect("b");
    assert_eq!(b["tag"], "code.snippet");
    assert!(b.get("format").is_none());
}

#[tokio::test]
async fn batch_items_require_query() {
    let mut item = request(
        &[],
        Config {
            base_url: Some("http://127.0.0.1:1".to_string()),
            ..Default::default()
        },
    );
    item.options = OptionsInput {
        items: Some(vec![BatchItemInput::default()]),
        ..Default::default()
    };
    let error = dispatch(&item).await.unwrap_err();
    assert_eq!(error.0, "anysearch.invalid_request");
}
