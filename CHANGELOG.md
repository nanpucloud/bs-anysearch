# Changelog

本文件记录 bs-anysearch 的版本变更。版本号遵循 [SemVer](https://semver.org/)。

## [0.2.1] - 2026-12-17

### 新增

- 批量逐条参数：`options.items` 支持 1–5 条，每条独立 `query`/`tag`/`params`/`options`；缺省时仍用 `symbols` + 共享 options。

### 测试

- 新增逐条 tag/format 与 item 缺 query 的测试。

## [0.2.0] - 2026-12-17

对齐 AnySearch 官方 DSH 插件的工具面。

### 新增

- 逐次参数：`query`、`tag`、`params`、`options`（`max_results`/`zone`/`language`/`format`/`include_content`/`content_limit`/`extract_limit`）。
- `search/anysearch-batch`：`symbols` 传 1–5 个查询词并发执行，失败项独立成行（`fields.ok=0` + `text_fields.error`）。
- `format`：`json` / `markdown`。
- 查询词优先取 `query`，回退 `symbols`；`tag`/`params` 优先取请求，回退插件配置。

### 测试

- 新增逐次参数、批量、`format`、批量上限与失败隔离测试。

## [0.1.0] - 2026-12-17

首个可运行版本。

### 插件引擎

- `abi: "process"`，stdin 一个 JSON、stdout 一个 JSON；只接受 `action=query`，不进入 PIT/快照/回测。
- 5 个查询能力，全部挂在 `special_data` 域：
  `search/anysearch-web`（通用搜索）、`search/anysearch-vertical`（垂类搜索）、
  `search/anysearch-extract`（网页正文）、`search/anysearch-domains`（域目录）、
  `search/anysearch-sub-domains`（tag 与参数定义）。
- 通用搜索是默认能力；股票/财经只是 17 个搜索域之一，垂类 tag/params 由插件配置提供。
- `finance.news` 的 CN long_form 按 `as_of` 的上海日期自动补 `date_range`。

### 结果与错误

- 非法 URL 保留行并标 `url_valid=0`，无 URL 用 `anysearch:<n>` 占位。
- `published_at` 不可解析时 `event_time` 回退 `as_of`；`knowledge_time` 固定为 `as_of`。
- 正文预算：搜索单条默认 4000、总量 40000；抽取默认 50000。
- 401/402/403/415/422/429/502 映射为稳定 `anysearch.*` 错误码；消息带 `request_id`。
- 匿名可用（20 次/天/IP）；`ANYSEARCH_API_KEY` 由铂书插件配置页录入并按 `manifest.secrets` 注入。

### 配置页

- `manifest.secrets` + `ui.primary_secret` + `links.api_key` 生成密钥输入框与「获取密钥」链接。
- `config.schema.json` 提供 base_url/max_results/zone/language/content_limit/extract_limit/tag/params/timeout_ms。

### 测试

- wiremock 覆盖搜索映射、空结果、正文截断、`published_at` 回退、max_results 上限、错误码、发现接口与垂类参数。
- `live_search_and_extract` 标 `#[ignore]`，手动带 Key 跑真实端点。

### 发布

- 新增 `.github/workflows/release.yml`：推送 `v*` tag 时用 `PUBLISHER_PRIVATE_KEY` 签名、打包并上传 GitHub Release；支持手动对已有 tag 运行。
- 工作流校验 tag 与 `Cargo.toml` 版本一致，签完跑 `scripts/check_release.py`。
