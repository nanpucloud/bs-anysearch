use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::registry::{
    DEFAULT_BASE_URL, DEFAULT_CONTENT_LIMIT, DEFAULT_EXTRACT_LIMIT, DEFAULT_TIMEOUT_MS,
    MAX_CONTENT_LIMIT, MAX_RESULTS, MAX_TIMEOUT_MS,
};
use crate::EngineResult;

#[derive(Debug, Default, Deserialize)]
pub struct OptionsInput {
    pub max_results: Option<u32>,
    pub zone: Option<String>,
    pub language: Option<String>,
    pub include_content: Option<bool>,
    pub content_limit: Option<usize>,
    pub extract_limit: Option<usize>,
    pub format: Option<String>,
}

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
    pub format: Option<String>,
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

    pub fn language(&self) -> Option<&str> {
        self.language
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    pub fn format(&self) -> Option<&str> {
        self.format.as_deref()
    }
}

#[derive(Debug, Default, Deserialize)]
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
    pub query: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub params: Option<Map<String, Value>>,
    #[serde(default)]
    pub options: OptionsInput,
    #[serde(default)]
    pub config: Config,
}

pub struct SearchOptions {
    pub max_results: u32,
    pub zone: Option<String>,
    pub language: Option<String>,
    pub include_content: bool,
    pub content_limit: usize,
    pub format: Option<String>,
}

impl Request {
    pub fn query_text(&self) -> EngineResult<String> {
        let explicit = self
            .query
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let text = explicit.unwrap_or_else(|| {
            self.symbols
                .iter()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        });
        if text.is_empty() {
            return Err((
                "anysearch.invalid_request".to_string(),
                "缺少查询词：query 或 symbols 至少给一个非空值".to_string(),
            ));
        }
        Ok(text)
    }

    pub fn search_options(&self) -> EngineResult<SearchOptions> {
        let max_results = self
            .options
            .max_results
            .unwrap_or_else(|| self.config.max_results())
            .clamp(1, MAX_RESULTS);
        let zone = parse_zone(self.options.zone.as_deref().or(self.config.zone.as_deref()))?;
        let language = self
            .options
            .language
            .as_deref()
            .or(self.config.language())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let include_content = self
            .options
            .include_content
            .unwrap_or_else(|| self.config.include_content());
        let content_limit = self
            .options
            .content_limit
            .unwrap_or_else(|| self.config.content_limit())
            .min(MAX_CONTENT_LIMIT);
        let format = validate_format(
            self.options
                .format
                .as_deref()
                .or(self.config.format())
                .unwrap_or(""),
        )?;
        Ok(SearchOptions {
            max_results,
            zone,
            language,
            include_content,
            content_limit,
            format,
        })
    }

    pub fn extract_limit(&self) -> usize {
        self.options
            .extract_limit
            .unwrap_or_else(|| self.config.extract_limit())
            .min(MAX_CONTENT_LIMIT)
    }

    pub fn tag_value(&self) -> Option<String> {
        self.tag
            .as_deref()
            .or(self.config.tag.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    }

    pub fn vertical_tag(&self) -> EngineResult<String> {
        self.tag_value().ok_or_else(|| {
            (
                "anysearch.tag_required".to_string(),
                "垂类搜索需要 tag；先调用 search/anysearch-sub-domains 查 tag 与参数".to_string(),
            )
        })
    }

    pub fn params_value(&self) -> Map<String, Value> {
        self.params
            .clone()
            .unwrap_or_else(|| self.config.params.clone())
    }
}

fn parse_zone(value: Option<&str>) -> EngineResult<Option<String>> {
    match value.map(str::trim).filter(|item| !item.is_empty()) {
        None => Ok(None),
        Some("cn") => Ok(Some("cn".to_string())),
        Some("intl") => Ok(Some("intl".to_string())),
        Some(other) => Err((
            "anysearch.invalid_zone".to_string(),
            format!("zone 只支持 cn 或 intl：{other}"),
        )),
    }
}

fn validate_format(value: &str) -> EngineResult<Option<String>> {
    match value.trim() {
        "" => Ok(None),
        "json" => Ok(Some("json".to_string())),
        "markdown" => Ok(Some("markdown".to_string())),
        other => Err((
            "anysearch.invalid_format".to_string(),
            format!("format 只支持 json 或 markdown：{other}"),
        )),
    }
}
