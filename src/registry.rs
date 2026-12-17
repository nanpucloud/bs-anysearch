//! 能力注册表：查询能力全部挂在 special_data 域，不进入 PIT/快照/回测。

pub const DOMAIN: &str = "special_data";

pub const WEB: &str = "search/anysearch-web";
pub const VERTICAL: &str = "search/anysearch-vertical";
pub const BATCH: &str = "search/anysearch-batch";
pub const EXTRACT: &str = "search/anysearch-extract";
pub const DOMAINS: &str = "search/anysearch-domains";
pub const SUB_DOMAINS: &str = "search/anysearch-sub-domains";

pub const ALL: [&str; 6] = [WEB, VERTICAL, BATCH, EXTRACT, DOMAINS, SUB_DOMAINS];

pub const DEFAULT_BASE_URL: &str = "https://api.anysearch.com";
pub const DEFAULT_TIMEOUT_MS: u64 = 25_000;
pub const MAX_TIMEOUT_MS: u64 = 28_000;
pub const MAX_RESULTS: u32 = 10;
pub const DEFAULT_CONTENT_LIMIT: usize = 4_000;
pub const MAX_CONTENT_LIMIT: usize = 50_000;
pub const MAX_TOTAL_CONTENT: usize = 40_000;
pub const DEFAULT_EXTRACT_LIMIT: usize = 50_000;
pub const SNIPPET_LIMIT: usize = 500;
pub const MAX_DISCOVERY_DOMAINS: usize = 5;
pub const MAX_BATCH: usize = 5;
pub const API_KEY_ENV: &str = "ANYSEARCH_API_KEY";

pub fn is_known(capability: &str) -> bool {
    ALL.contains(&capability)
}
