use reqwest::header::{ACCEPT, RETRY_AFTER};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::Deserialize;
use serde_json::Value;

use crate::registry::API_KEY_ENV;
use crate::request::Config;
use crate::EngineResult;

const CLIENT_ID: &str = concat!("bs-anysearch/", env!("CARGO_PKG_VERSION"));
const SIGNUP_URL: &str = "https://www.anysearch.com";

pub struct EnvelopeData {
    pub data: Value,
    pub request_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    message: String,
    #[serde(default)]
    request_id: Option<String>,
    #[serde(default)]
    error_code: Option<String>,
    #[serde(default)]
    data: Value,
}

#[derive(Clone)]
pub struct ApiClient {
    http: Client,
    base: String,
    key: Option<String>,
}

impl ApiClient {
    pub fn new(config: &Config) -> EngineResult<Self> {
        let base = config.base_url()?;
        let http = Client::builder()
            .timeout(config.timeout())
            .user_agent(CLIENT_ID)
            .build()
            .map_err(|error| ("anysearch.client".to_string(), error.to_string()))?;
        Ok(Self {
            http,
            base,
            key: api_key(),
        })
    }

    pub async fn post(&self, path: &str, body: Value) -> EngineResult<EnvelopeData> {
        let url = format!("{}{path}", self.base);
        self.send(self.http.post(url).json(&body)).await
    }

    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> EngineResult<EnvelopeData> {
        let url = format!("{}{path}", self.base);
        self.send(self.http.get(url).query(query)).await
    }

    async fn send(&self, request: RequestBuilder) -> EngineResult<EnvelopeData> {
        let mut request = request
            .header(ACCEPT, "application/json")
            .header("x-anysearch-client", CLIENT_ID);
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let response = request.send().await.map_err(|error| {
            if error.is_timeout() {
                (
                    "anysearch.timeout".to_string(),
                    format!("AnySearch 请求超时：{error}"),
                )
            } else {
                (
                    "anysearch.network".to_string(),
                    format!("AnySearch 请求失败：{error}"),
                )
            }
        })?;
        let status = response.status();
        let retry_after = header(&response, RETRY_AFTER.as_str());
        let request_id = header(&response, "x-request-id");
        let text = response.text().await.map_err(|error| {
            (
                "anysearch.network".to_string(),
                format!("AnySearch 响应读取失败：{error}"),
            )
        })?;
        let envelope: Option<Envelope> = serde_json::from_str(&text).ok();
        if !status.is_success() || envelope.as_ref().is_some_and(|value| value.code != 0) {
            return Err(http_error(
                status,
                envelope.as_ref(),
                request_id,
                retry_after,
                &text,
            ));
        }
        let envelope = envelope.ok_or_else(|| {
            (
                "anysearch.invalid_response".to_string(),
                format!("AnySearch 响应不是合法 JSON：{}", truncate(&text, 200)),
            )
        })?;
        Ok(EnvelopeData {
            data: envelope.data,
            request_id: envelope.request_id.or(request_id),
        })
    }
}

pub fn api_key() -> Option<String> {
    let raw = std::env::var(API_KEY_ENV).ok()?;
    let key = raw.trim();
    if key.is_empty() || key.contains('\n') || key.contains('\r') {
        return None;
    }
    if matches!(key, "ANYSEARCH_API_KEY" | "as_sk_your_key") {
        return None;
    }
    Some(key.to_string())
}

fn header(response: &Response, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

fn http_error(
    status: StatusCode,
    envelope: Option<&Envelope>,
    request_id: Option<String>,
    retry_after: Option<String>,
    body: &str,
) -> (String, String) {
    let detail = envelope
        .map(|value| value.message.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| truncate(body, 200));
    let error_code = envelope
        .and_then(|value| value.error_code.clone())
        .unwrap_or_default();
    let rid = request_id
        .or_else(|| envelope.and_then(|value| value.request_id.clone()))
        .unwrap_or_default();
    let code = if status.is_success() {
        "anysearch.upstream"
    } else {
        match status.as_u16() {
            400 => "anysearch.invalid_request",
            401 => "anysearch.unauthorized",
            402 => "anysearch.quota_exhausted",
            403 => "anysearch.forbidden",
            415 => "anysearch.invalid_content_type",
            422 => "anysearch.extract_failed",
            429 => "anysearch.rate_limited",
            502 | 503 => "anysearch.upstream",
            _ => "anysearch.http_error",
        }
    };
    let mut message = format!("AnySearch HTTP {}：{detail}", status.as_u16());
    if !error_code.is_empty() {
        message.push_str(&format!("（error_code={error_code}）"));
    }
    if !rid.is_empty() {
        message.push_str(&format!("；request_id={rid}"));
    }
    if let Some(retry) = retry_after {
        message.push_str(&format!("；retry_after={retry}"));
    }
    match status.as_u16() {
        401 | 403 => message.push_str("；检查插件配置页的 API Key"),
        402 => message.push_str(&format!(
            "；匿名配额 20 次/天/IP，可在 {SIGNUP_URL} 注册并配置 API Key"
        )),
        429 => message.push_str("；降低请求频率后重试"),
        _ => {}
    }
    (code.to_string(), message)
}

fn truncate(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}
