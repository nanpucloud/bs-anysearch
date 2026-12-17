use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::registry::{
    DEFAULT_BASE_URL, DEFAULT_CONTENT_LIMIT, DEFAULT_EXTRACT_LIMIT, DEFAULT_TIMEOUT_MS,
    MAX_CONTENT_LIMIT, MAX_RESULTS, MAX_TIMEOUT_MS,
};
use crate::EngineResult;

#[derive(Debug, Default, Deserialize)]
pub struct Config {
    pub base_url: Option<String>,
    pub timeout_ms: Option<u64>,
    pub max_results: Option<u32>,
    pub zone: Option<String>,
    pub language: Option<String>,
    pub tag: Option<String>,
    #[serde(default)]
    pub params: Map<String, Value>,
    pub content_limit: Option<usize>,
    pub extract_limit: Option<usize>,
    pub include_content: Option<bool>,
}

impl Config {
    pub fn base_url(&self) -> EngineResult<String> {
        let raw = self
            .base_url
            .as_deref()
            .unwrap_or(DEFAULT_BASE_URL)
            .trim()
            .trim_end_matches('/');
        if !(raw.starts_with("http://") || raw.starts_with("https://")) {
            return Err((
                "anysearch.invalid_base_url".to_string(),
                format!("base_url 必须是 http(s) 地址：{raw}"),
            ));
        }
        Ok(raw.to_string())
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_millis(
            self.timeout_ms
                .unwrap_or(DEFAULT_TIMEOUT_MS)
                .clamp(1_000, MAX_TIMEOUT_MS),
        )
    }

    pub fn max_results(&self) -> u32 {
        self.max_results
            .unwrap_or(MAX_RESULTS)
            .clamp(1, MAX_RESULTS)
    }

    pub fn content_limit(&self) -> usize {
        self.content_limit
            .unwrap_or(DEFAULT_CONTENT_LIMIT)
            .min(MAX_CONTENT_LIMIT)
    }

    pub fn extract_limit(&self) -> usize {
        self.extract_limit
            .unwrap_or(DEFAULT_EXTRACT_LIMIT)
            .min(MAX_CONTENT_LIMIT)
    }

    pub fn include_content(&self) -> bool {
        self.include_content.unwrap_or(true)
    }

    pub fn zone(&self) -> EngineResult<Option<&str>> {
        match self
            .zone
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            None => Ok(None),
            Some("cn") => Ok(Some("cn")),
            Some("intl") => Ok(Some("intl")),
            Some(other) => Err((
                "anysearch.invalid_zone".to_string(),
                format!("zone 只支持 cn 或 intl：{other}"),
            )),
        }
    }

    pub fn language(&self) -> Option<&str> {
        self.language
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    pub fn tag(&self) -> EngineResult<&str> {
        self.tag
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                (
                    "anysearch.tag_required".to_string(),
                    "垂类搜索需要 config.tag；先调用 search/anysearch-sub-domains 查 tag 与参数"
                        .to_string(),
                )
            })
    }
}

#[derive(Debug, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub capability: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub as_of: String,
    #[serde(default)]
    pub symbols: Vec<String>,
    #[serde(default)]
    pub config: Config,
}

impl Request {
    pub fn query_text(&self) -> EngineResult<String> {
        let text = self
            .symbols
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            return Err((
                "anysearch.invalid_request".to_string(),
                "缺少查询词：symbols 至少给一个非空值".to_string(),
            ));
        }
        Ok(text)
    }
}
