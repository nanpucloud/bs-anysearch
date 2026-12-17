//! AnySearch 联网搜索插件引擎：process ABI，stdin 一个 JSON，stdout 一个 JSON。

pub mod client;
pub mod dispatch;
pub mod registry;
pub mod request;
pub mod rows;

pub use dispatch::dispatch;
pub use request::{Config, Request};

use serde_json::{json, Value};

pub type EngineResult<T> = Result<T, (String, String)>;

pub async fn run(input: &str) -> EngineResult<Value> {
    let request: Request = serde_json::from_str(input)
        .map_err(|error| ("anysearch.invalid_request".to_string(), error.to_string()))?;
    let rows = dispatch(&request).await?;
    Ok(json!({"rows": rows}))
}
