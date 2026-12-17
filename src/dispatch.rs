use std::collections::HashSet;

use serde_json::{json, Map, Value};
use tokio::task::JoinSet;

use crate::client::{ApiClient, EnvelopeData};
use crate::registry::{
    BATCH, DOMAIN, DOMAINS as CAP_DOMAINS, EXTRACT, MAX_BATCH, MAX_DISCOVERY_DOMAINS, SUB_DOMAINS,
    VERTICAL, WEB,
};
use crate::request::{Request, SearchOptions};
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
            let options = request.search_options()?;
            let body = search_body(&query, &options, None, &as_of);
            let envelope = client.post("/v1/search", body).await?;
            Ok(search_rows(
                &envelope.data,
                &query,
                &as_of,
                options.content_limit,
                options.include_content,
                envelope.request_id.as_deref(),
            ))
        }
        VERTICAL => {
            let tag = request.vertical_tag()?;
            let query = request.query_text()?;
            let options = request.search_options()?;
            let params = request.params_value();
            let body = search_body(&query, &options, Some((&tag, &params)), &as_of);
            let envelope = client.post("/v1/search", body).await?;
            Ok(search_rows(
                &envelope.data,
                &query,
                &as_of,
                options.content_limit,
                options.include_content,
                envelope.request_id.as_deref(),
            ))
        }
        BATCH => batch_search(request, &client, &as_of).await,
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
                request.extract_limit(),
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

struct BatchJob {
    query: String,
    options: SearchOptions,
    tag: Option<String>,
    params: Map<String, Value>,
}

async fn batch_search(
    request: &Request,
    client: &ApiClient,
    as_of: &str,
) -> EngineResult<Vec<Value>> {
    let jobs = batch_jobs(request)?;
    let mut set = JoinSet::new();
    for (index, job) in jobs.iter().enumerate() {
        let client = client.clone();
        let body = search_body(
            &job.query,
            &job.options,
            job.tag.as_deref().zip(Some(&job.params)),
            as_of,
        );
        set.spawn(async move { (index, client.post("/v1/search", body).await) });
    }
    let mut results: Vec<Option<EngineResult<EnvelopeData>>> =
        (0..jobs.len()).map(|_| None).collect();
    while let Some(joined) = set.join_next().await {
        let (index, result) =
            joined.map_err(|error| ("anysearch.batch".to_string(), error.to_string()))?;
        results[index] = Some(result);
    }
    let mut rows = Vec::new();
    for (index, (job, result)) in jobs.iter().zip(results).enumerate() {
        match result {
            Some(Ok(envelope)) => {
                let mut item_rows = search_rows(
                    &envelope.data,
                    &job.query,
                    as_of,
                    job.options.content_limit,
                    job.options.include_content,
                    envelope.request_id.as_deref(),
                );
                for row in &mut item_rows {
                    annotate_batch_row(row, index, &job.query);
                }
                rows.extend(item_rows);
            }
            Some(Err((code, message))) => {
                rows.push(error_row(index, &job.query, as_of, &code, &message));
            }
            None => rows.push(error_row(
                index,
                &job.query,
                as_of,
                "anysearch.batch",
                "批量查询没有返回结果",
            )),
        }
    }
    Ok(rows)
}

fn batch_jobs(request: &Request) -> EngineResult<Vec<BatchJob>> {
    if let Some(items) = request.options.items.as_deref() {
        if items.is_empty() || items.len() > MAX_BATCH {
            return Err((
                "anysearch.invalid_request".to_string(),
                format!("batch items 需要 1–{MAX_BATCH} 条"),
            ));
        }
        let mut jobs = Vec::with_capacity(items.len());
        for item in items {
            let query = item
                .query
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    (
                        "anysearch.invalid_request".to_string(),
                        "batch item 需要 query".to_string(),
                    )
                })?;
            jobs.push(BatchJob {
                query: query.to_string(),
                options: request.search_options_for(Some(item))?,
                tag: request.tag_value_for(Some(item)),
                params: request.params_value_for(Some(item)),
            });
        }
        return Ok(jobs);
    }
    let queries = batch_queries(request)?;
    let options = request.search_options()?;
    let tag = request.tag_value();
    let params = request.params_value();
    Ok(queries
        .into_iter()
        .map(|query| BatchJob {
            query,
            options: options.clone(),
            tag: tag.clone(),
            params: params.clone(),
        })
        .collect())
}

fn search_body(
    query: &str,
    options: &SearchOptions,
    vertical: Option<(&str, &Map<String, Value>)>,
    as_of: &str,
) -> Value {
    let mut body = Map::new();
    body.insert("query".to_string(), json!(query));
    body.insert("max_results".to_string(), json!(options.max_results));
    if let Some((tag, params)) = vertical {
        body.insert("tag".to_string(), json!(tag));
        let params = vertical_params_from(tag, params, as_of);
        if !params.is_empty() {
            body.insert("params".to_string(), Value::Object(params));
        }
    }
    if let Some(zone) = &options.zone {
        body.insert("zone".to_string(), json!(zone));
    }
    if let Some(language) = &options.language {
        body.insert("language".to_string(), json!(language));
    }
    if let Some(format) = &options.format {
        body.insert("format".to_string(), json!(format));
    }
    Value::Object(body)
}

fn vertical_params_from(tag: &str, source: &Map<String, Value>, as_of: &str) -> Map<String, Value> {
    let mut params = source.clone();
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

fn annotate_batch_row(row: &mut Value, index: usize, query: &str) {
    if let Value::Object(map) = row {
        if let Some(Value::Object(fields)) = map.get_mut("fields") {
            fields.insert("batch_index".to_string(), json!(index));
            fields.insert("ok".to_string(), json!(1));
        }
        if let Some(Value::Object(text)) = map.get_mut("text_fields") {
            text.insert("query".to_string(), json!(query));
        }
    }
}

fn error_row(index: usize, query: &str, as_of: &str, code: &str, message: &str) -> Value {
    let mut fields = Map::new();
    fields.insert("batch_index".to_string(), json!(index));
    fields.insert("ok".to_string(), json!(0));
    let mut text = Map::new();
    text.insert("query".to_string(), json!(query));
    text.insert("error_code".to_string(), json!(code));
    text.insert("error".to_string(), json!(message));
    text.insert("source_kind".to_string(), json!("web"));
    json!({
        "symbol": format!("anysearch:error:{index}"),
        "value": 0.0,
        "event_time": as_of,
        "knowledge_time": as_of,
        "fields": Value::Object(fields),
        "text_fields": Value::Object(text),
    })
}

fn batch_queries(request: &Request) -> EngineResult<Vec<String>> {
    let queries: Vec<String> = request
        .symbols
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    if queries.is_empty() {
        return Err((
            "anysearch.invalid_request".to_string(),
            "batch 需要 1–5 个查询词（symbols）".to_string(),
        ));
    }
    if queries.len() > MAX_BATCH {
        return Err((
            "anysearch.invalid_request".to_string(),
            format!("batch 最多 {MAX_BATCH} 个查询词"),
        ));
    }
    Ok(queries)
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
