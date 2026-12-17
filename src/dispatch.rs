use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::client::ApiClient;
use crate::registry::{
    DOMAIN, DOMAINS as CAP_DOMAINS, EXTRACT, MAX_DISCOVERY_DOMAINS, SUB_DOMAINS, VERTICAL, WEB,
};
use crate::request::Request;
use crate::rows::{
    cn_date, domain_rows, extract_row, is_http_url, normalize_as_of, search_rows, sub_domain_rows,
};
use crate::EngineResult;

pub async fn dispatch(request: &Request) -> EngineResult<Vec<Value>> {
    if request.action != "query" {
        return Err((
            "anysearch.invalid_action".to_string(),
            format!(
                "action={:?}，只支持 query；搜索不进入 PIT/快照/回测",
                request.action
            ),
        ));
    }
    let capability = request.capability.as_deref().ok_or_else(|| {
        (
            "anysearch.invalid_request".to_string(),
            "缺 capability".to_string(),
        )
    })?;
    if let Some(domain) = request.domain.as_deref() {
        if domain != DOMAIN {
            return Err((
                "anysearch.invalid_domain".to_string(),
                format!("查询源只挂在 {DOMAIN} 域，收到 {domain:?}"),
            ));
        }
    }
    let as_of = normalize_as_of(&request.as_of)?;
    let client = ApiClient::new(&request.config)?;
    match capability {
        WEB => {
            let query = request.query_text()?;
            let body = search_body(request, &query, None)?;
            let envelope = client.post("/v1/search", body).await?;
            Ok(search_rows(
                &envelope.data,
                &query,
                &as_of,
                request.config.content_limit(),
                request.config.include_content(),
                envelope.request_id.as_deref(),
            ))
        }
        VERTICAL => {
            let tag = request.config.tag()?.to_string();
            let query = request.query_text()?;
            let body = search_body(request, &query, Some((&tag, &as_of)))?;
            let envelope = client.post("/v1/search", body).await?;
            Ok(search_rows(
                &envelope.data,
                &query,
                &as_of,
                request.config.content_limit(),
                request.config.include_content(),
                envelope.request_id.as_deref(),
            ))
        }
        EXTRACT => {
            let url = request
                .symbols
                .first()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    (
                        "anysearch.invalid_request".to_string(),
                        "extract 需要 symbols[0] 是 http(s) URL".to_string(),
                    )
                })?;
            if !is_http_url(url) {
                return Err((
                    "anysearch.invalid_url".to_string(),
                    format!("URL 必须是 http(s) 绝对地址：{url}"),
                ));
            }
            let envelope = client.post("/v1/extract", json!({ "url": url })).await?;
            Ok(vec![extract_row(
                &envelope.data,
                url,
                &as_of,
                request.config.extract_limit(),
                envelope.request_id.as_deref(),
            )])
        }
        CAP_DOMAINS => {
            let envelope = client.get("/v1/domains", &[]).await?;
            Ok(domain_rows(
                &envelope.data,
                &as_of,
                envelope.request_id.as_deref(),
            ))
        }
        SUB_DOMAINS => {
            let domains = requested_domains(request)?;
            let query: Vec<(&str, &str)> = domains
                .iter()
                .map(|domain| ("domain", domain.as_str()))
                .collect();
            let envelope = client.get("/v1/sub-domains", &query).await?;
            Ok(sub_domain_rows(
                &envelope.data,
                &as_of,
                envelope.request_id.as_deref(),
            ))
        }
        other => Err((
            "anysearch.unsupported".to_string(),
            format!("不支持的能力：{other}"),
        )),
    }
}

fn search_body(
    request: &Request,
    query: &str,
    vertical: Option<(&str, &str)>,
) -> EngineResult<Value> {
    let mut body = Map::new();
    body.insert("query".to_string(), json!(query));
    body.insert(
        "max_results".to_string(),
        json!(request.config.max_results()),
    );
    if let Some((tag, as_of)) = vertical {
        body.insert("tag".to_string(), json!(tag));
        let params = vertical_params(request, tag, as_of);
        if !params.is_empty() {
            body.insert("params".to_string(), Value::Object(params));
        }
    }
    if let Some(zone) = request.config.zone()? {
        body.insert("zone".to_string(), json!(zone));
    }
    if let Some(language) = request.config.language() {
        body.insert("language".to_string(), json!(language));
    }
    Ok(Value::Object(body))
}

fn vertical_params(request: &Request, tag: &str, as_of: &str) -> Map<String, Value> {
    let mut params = request.config.params.clone();
    // finance.news 的 CN long_form 要求 date_range，按 as_of 的上海日期补上。
    if tag == "finance.news"
        && params.get("market").and_then(Value::as_str) == Some("CN")
        && params.get("type").and_then(Value::as_str) == Some("long_form")
        && !params.contains_key("date_range")
    {
        let day = cn_date(as_of);
        params.insert("date_range".to_string(), json!(format!("{day}..{day}")));
    }
    params
}

fn requested_domains(request: &Request) -> EngineResult<Vec<String>> {
    let mut seen = HashSet::new();
    let domains: Vec<String> = request
        .symbols
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .filter(|value| seen.insert(value.clone()))
        .collect();
    if domains.is_empty() {
        return Err((
            "anysearch.invalid_request".to_string(),
            "sub-domains 需要 1–5 个域名（symbols）".to_string(),
        ));
    }
    if domains.len() > MAX_DISCOVERY_DOMAINS {
        return Err((
            "anysearch.invalid_request".to_string(),
            format!("sub-domains 最多 {MAX_DISCOVERY_DOMAINS} 个域名"),
        ));
    }
    Ok(domains)
}
