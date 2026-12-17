use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{json, Map, Value};

use crate::registry::{MAX_TOTAL_CONTENT, SNIPPET_LIMIT};
use crate::EngineResult;

pub fn normalize_as_of(raw: &str) -> EngineResult<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Utc::now()
            .naive_utc()
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string());
    }
    let value = parse_time(raw).ok_or_else(|| {
        (
            "anysearch.invalid_as_of".to_string(),
            format!("as_of 非法：{raw}"),
        )
    })?;
    Ok(value.format("%Y-%m-%dT%H:%M:%S").to_string())
}

pub fn cn_date(as_of: &str) -> String {
    let value = parse_time(as_of).unwrap_or_else(|| Utc::now().naive_utc());
    let offset = FixedOffset::east_opt(8 * 3600).expect("+08:00 是合法偏移");
    offset
        .from_utc_datetime(&value)
        .format("%Y-%m-%d")
        .to_string()
}

pub fn event_time_from_published(published: &str, as_of: &str) -> String {
    parse_time(published)
        .map(|value| value.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| as_of.to_string())
}

pub fn is_http_url(raw: &str) -> bool {
    reqwest::Url::parse(raw)
        .map(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some_and(|host| !host.is_empty())
        })
        .unwrap_or(false)
}

pub fn search_rows(
    data: &Value,
    query: &str,
    as_of: &str,
    content_limit: usize,
    include_content: bool,
    request_id: Option<&str>,
) -> Vec<Value> {
    let empty = Vec::new();
    let results = data
        .get("results")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let metadata = data.get("metadata").cloned().unwrap_or(Value::Null);
    let total = metadata
        .get("total_results")
        .and_then(Value::as_i64)
        .unwrap_or(results.len() as i64);
    let search_ms = metadata
        .get("search_time_ms")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut remaining = MAX_TOTAL_CONTENT;
    let mut rows = Vec::with_capacity(results.len());
    for (index, item) in results.iter().enumerate() {
        let title = text(item, "title");
        let raw_url = text(item, "url");
        let url_valid = is_http_url(&raw_url);
        let symbol = if url_valid {
            raw_url.clone()
        } else {
            format!("anysearch:{index}")
        };
        let snippet = text(item, "snippet");
        let content = text(item, "content");
        let published = text(item, "published_at");
        let event_time = event_time_from_published(&published, as_of);
        let mut fields = Map::new();
        fields.insert("rank".to_string(), json!((index + 1) as f64));
        fields.insert("total_results".to_string(), json!(total));
        fields.insert("search_time_ms".to_string(), json!(search_ms));
        fields.insert(
            "url_valid".to_string(),
            json!(if url_valid { 1 } else { 0 }),
        );
        let mut text_fields = Map::new();
        text_fields.insert("query".to_string(), json!(query));
        text_fields.insert("title".to_string(), json!(title));
        text_fields.insert("url".to_string(), json!(raw_url));
        text_fields.insert(
            "snippet".to_string(),
            json!(snippet.chars().take(SNIPPET_LIMIT).collect::<String>()),
        );
        if !published.is_empty() {
            text_fields.insert("published_at_raw".to_string(), json!(published));
        }
        text_fields.insert("source_kind".to_string(), json!("web"));
        if let Some(rid) = request_id.filter(|value| !value.is_empty()) {
            text_fields.insert("request_id".to_string(), json!(rid));
        }
        if include_content && content_limit > 0 {
            let allowed = content_limit.min(remaining);
            let capped: String = content.chars().take(allowed).collect();
            let truncated = content.chars().count() > allowed;
            remaining = remaining.saturating_sub(capped.chars().count());
            if truncated {
                fields.insert("content_truncated".to_string(), json!(1));
            }
            text_fields.insert("content".to_string(), json!(capped));
        }
        rows.push(json!({
            "symbol": symbol,
            "value": (index + 1) as f64,
            "event_time": event_time,
            "knowledge_time": as_of,
            "fields": Value::Object(fields),
            "text_fields": Value::Object(text_fields),
        }));
    }
    rows
}

pub fn extract_row(
    data: &Value,
    input_url: &str,
    as_of: &str,
    limit: usize,
    request_id: Option<&str>,
) -> Value {
    let content = data.get("content").and_then(Value::as_str).unwrap_or("");
    let title = data.get("title").and_then(Value::as_str).unwrap_or("");
    let url = data.get("url").and_then(Value::as_str).unwrap_or(input_url);
    let chars = content.chars().count();
    let capped: String = content.chars().take(limit).collect();
    let truncated = chars > limit;
    let mut fields = Map::new();
    fields.insert("chars".to_string(), json!(chars));
    fields.insert(
        "truncated".to_string(),
        json!(if truncated { 1 } else { 0 }),
    );
    let mut text_fields = Map::new();
    text_fields.insert("url".to_string(), json!(url));
    text_fields.insert("title".to_string(), json!(title));
    text_fields.insert("content".to_string(), json!(capped));
    text_fields.insert("source_kind".to_string(), json!("web"));
    if let Some(rid) = request_id.filter(|value| !value.is_empty()) {
        text_fields.insert("request_id".to_string(), json!(rid));
    }
    json!({
        "symbol": url,
        "value": chars as f64,
        "event_time": as_of,
        "knowledge_time": as_of,
        "fields": Value::Object(fields),
        "text_fields": Value::Object(text_fields),
    })
}

pub fn domain_rows(data: &Value, as_of: &str, request_id: Option<&str>) -> Vec<Value> {
    let empty = Vec::new();
    let domains = data
        .get("domains")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    domains
        .iter()
        .map(|item| {
            let domain = text(item, "domain");
            let description = text(item, "description");
            let count = item
                .get("sub_domain_count")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let mut fields = Map::new();
            fields.insert("sub_domain_count".to_string(), json!(count));
            let mut text_fields = Map::new();
            text_fields.insert("description".to_string(), json!(description));
            text_fields.insert("source_kind".to_string(), json!("anysearch"));
            if let Some(rid) = request_id.filter(|value| !value.is_empty()) {
                text_fields.insert("request_id".to_string(), json!(rid));
            }
            json!({
                "symbol": domain,
                "value": count as f64,
                "event_time": as_of,
                "knowledge_time": as_of,
                "fields": Value::Object(fields),
                "text_fields": Value::Object(text_fields),
            })
        })
        .collect()
}

pub fn sub_domain_rows(data: &Value, as_of: &str, request_id: Option<&str>) -> Vec<Value> {
    let empty = Vec::new();
    let domains = data
        .get("domains")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut rows = Vec::new();
    for domain in domains {
        let name = text(domain, "domain");
        let description = text(domain, "description");
        let subs = domain
            .get("sub_domains")
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        if subs.is_empty() {
            let mut text_fields = Map::new();
            text_fields.insert("domain".to_string(), json!(name));
            text_fields.insert("description".to_string(), json!(description));
            text_fields.insert("note".to_string(), json!("该域没有公开 sub-domain"));
            text_fields.insert("source_kind".to_string(), json!("anysearch"));
            if let Some(rid) = request_id.filter(|value| !value.is_empty()) {
                text_fields.insert("request_id".to_string(), json!(rid));
            }
            rows.push(json!({
                "symbol": name,
                "value": 0.0,
                "event_time": as_of,
                "knowledge_time": as_of,
                "fields": {"sub_domain_count": 0},
                "text_fields": Value::Object(text_fields),
            }));
            continue;
        }
        for sub in subs {
            let tag = text(sub, "sub_domain");
            let sub_description = text(sub, "description");
            let params = sub.get("params").cloned().unwrap_or(json!({}));
            let (param_count, required_count) = params
                .as_object()
                .map(|map| {
                    let required = map
                        .values()
                        .filter(|value| {
                            value
                                .get("required")
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                        })
                        .count();
                    (map.len(), required)
                })
                .unwrap_or((0, 0));
            let mut fields = Map::new();
            fields.insert("param_count".to_string(), json!(param_count));
            fields.insert("required_count".to_string(), json!(required_count));
            let mut text_fields = Map::new();
            text_fields.insert("domain".to_string(), json!(name));
            text_fields.insert("description".to_string(), json!(sub_description));
            text_fields.insert(
                "params_json".to_string(),
                json!(serde_json::to_string(&params).unwrap_or_default()),
            );
            text_fields.insert("source_kind".to_string(), json!("anysearch"));
            if let Some(rid) = request_id.filter(|value| !value.is_empty()) {
                text_fields.insert("request_id".to_string(), json!(rid));
            }
            rows.push(json!({
                "symbol": tag,
                "value": required_count as f64,
                "event_time": as_of,
                "knowledge_time": as_of,
                "fields": Value::Object(fields),
                "text_fields": Value::Object(text_fields),
            }));
        }
    }
    rows
}

fn parse_time(raw: &str) -> Option<NaiveDateTime> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(value) = DateTime::parse_from_rfc3339(raw) {
        return Some(value.naive_utc());
    }
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(value) = NaiveDateTime::parse_from_str(raw, format) {
            return Some(value);
        }
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(0, 0, 0))
}

fn text(item: &Value, key: &str) -> String {
    item.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}
