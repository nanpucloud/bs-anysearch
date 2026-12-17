use bs_anysearch_engine::registry::DOMAINS;
use bs_anysearch_engine::{dispatch, Config, Request};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn domains_are_mapped_to_rows() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/domains"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "message": "success",
            "request_id": "rid-domains",
            "data": {
                "domains": [
                    {"domain": "finance", "description": "金融", "sub_domain_count": 6},
                    {"domain": "academic", "description": "学术", "sub_domain_count": 2}
                ]
            }
        })))
        .mount(&server)
        .await;

    let item = Request {
        action: "query".to_string(),
        capability: Some(DOMAINS.to_string()),
        domain: Some("special_data".to_string()),
        as_of: "2026-12-17T12:00:00".to_string(),
        symbols: Vec::new(),
        config: Config {
            base_url: Some(server.uri()),
            ..Default::default()
        },
        ..Default::default()
    };
    let rows = dispatch(&item).await.expect("rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["symbol"], "finance");
    assert_eq!(rows[0]["value"], 6.0);
    assert_eq!(rows[0]["text_fields"]["description"], "金融");
    assert_eq!(rows[0]["text_fields"]["request_id"], "rid-domains");
    assert_eq!(rows[1]["symbol"], "academic");
}
