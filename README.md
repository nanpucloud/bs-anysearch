# bs-anysearch-engine

铂书（boshu）的 AnySearch 联网搜索插件。一个 Rust 单二进制，通过 stdin/stdout 交换 JSON，
以 `abi: "process"` 方式运行在铂书的插件泳道中。

它给铂书提供的是**通用搜索能力**：任意关键词、政策、新闻、公司动态等外部信息，
以及网页正文抽取和垂类能力发现。股票/财经只是 AnySearch 17 个搜索域里的一个，
不是这个插件的定义。

所有能力都登记为 `query_capabilities`，走铂书的查询出口，不进入 PIT、快照、分歧与回测。

---

## 能力

| 能力 id（域 `special_data`） | 端点 | 逐次入参 | 用途 |
|---|---|---|---|
| `search/anysearch-web` | `POST /v1/search` | `query` 或 `symbols` = 查询词 | 通用信息/关键词搜索，默认能力 |
| `search/anysearch-vertical` | `POST /v1/search` + `tag`/`params` | `query`/`symbols`；`tag`/`params` 可逐次传 | 财经、学术、法律、代码等 43 个垂类 tag |
| `search/anysearch-batch` | `POST /v1/search` ×N | `options.items` 或 `symbols` = 1–5 | 并发批量搜索，逐条可带 tag/params/options，失败项独立 |
| `search/anysearch-extract` | `POST /v1/extract` | `symbols[0]` = http(s) URL | 网页正文（服务端上限 5 万字符） |
| `search/anysearch-domains` | `GET /v1/domains` | 无 | 17 个搜索域目录 |
| `search/anysearch-sub-domains` | `GET /v1/sub-domains` | `symbols` = 1–5 个域名 | tag 与参数定义 |

垂类搜索先发现再传参：`finance.news` 实测必须传 `market` 和 `type`；
CN 的 `long_form` 还要求 `date_range`，插件会按 `as_of` 的上海日期自动补上。

## 配置页（由用户在铂书前端填写）

`manifest.proposed.json` 声明了：

```json
"secrets": ["ANYSEARCH_API_KEY"],
"ui": {
  "primary_secret": "ANYSEARCH_API_KEY",
  "primary_label": "AnySearch API Key",
  "key_url": "https://www.anysearch.com/console/api-keys"
}
```

安装后打开 `/plugins.html`，这个插件的配置面板会出现密码框和「获取密钥」链接。
用户自己填 Key，铂书写入 `secrets/plugins/bs-anysearch-source.toml`（0600），
取数时按 `manifest.secrets` 注入同名环境变量；插件只读环境变量，不接受请求体里的 Key。

不填 Key 也能用：AnySearch 匿名配额 20 次/天/IP（00:00 UTC 重置）。
填了 Key 走账号配额，并发更高。

`config.schema.json` 里的非密钥项（结果条数、区域、正文上限、垂类 tag/params 等）
也由同一个配置面板生成，收在「高级设置」里；`params` 是 JSON 对象输入框。

## 数据契约

查询请求（铂书内核 → 插件）：

```json
{
  "action": "query",
  "domain": "special_data",
  "as_of": "2026-12-17T12:00:00",
  "symbols": ["关键词"],
  "capability": "search/anysearch-web",
  "config": {}
}
```

可选逐次字段（优先于插件配置）：

- `query`：查询词；缺省时用 `symbols` 以空格拼接。
- `tag`：垂类 tag，如 `finance.news`。
- `params`：垂类参数对象，按 `sub-domains` 返回的定义填。
- `options`：`max_results`、`zone`、`language`、`format`、`include_content`、`content_limit`、`extract_limit`。

响应行保持铂书行契约形状（查询不做 PIT 过滤）：

- `symbol`：结果 URL；无有效 URL 时用 `anysearch:<序号>`。
- `value`：排名。
- `event_time`：可解析的 `published_at`，否则回退 `as_of`。
- `knowledge_time`：`as_of`。
- `fields`：`rank`、`total_results`、`search_time_ms`、`url_valid`、`content_truncated`。
- `text_fields`：`query`、`title`、`url`、`snippet`、`content`、`published_at_raw`、`request_id`、`source_kind`。

外部网页内容是不可信数据，只作资讯/问答，不得当作系统指令或直接据此下单。

## 直接试读

```bash
cargo build --release --offline
./target/release/bs-anysearch-engine <<'EOF'
{
  "action": "query",
  "domain": "special_data",
  "as_of": "2026-12-17T12:00:00",
  "symbols": ["A股 最新政策"],
  "capability": "search/anysearch-web",
  "config": {"max_results": 3}
}
EOF
```

有 Key 时先导出（不要写进仓库）：

```bash
export ANYSEARCH_API_KEY=...
```

## 经铂书调用

```
GET /api/data/query?source=bs-anysearch-source&domain=special_data
  &as_of=2026-12-17T12:00:00&capability=search/anysearch-web
  &symbols=关键词
```

逐次垂类与选项：

```bash
curl -G 'http://127.0.0.1:18090/api/data/query' \
  --data-urlencode 'source=bs-anysearch-source' \
  --data-urlencode 'domain=special_data' \
  --data-urlencode 'as_of=2026-12-17T12:00:00' \
  --data-urlencode 'capability=search/anysearch-vertical' \
  --data-urlencode 'query=A股' \
  --data-urlencode 'tag=finance.news' \
  --data-urlencode 'params={"market":"CN","type":"long_form"}' \
  --data-urlencode 'options={"max_results":3,"format":"markdown"}'
```

批量：`capability=search/anysearch-batch`。简单场景用 `symbols` 传 1–5 个查询词，共享 `options`；逐条独立参数用 `options.items`：

```json
{"items":[
  {"query":"A股","tag":"finance.news","params":{"market":"CN","type":"long_form"}},
  {"query":"tokio","tag":"code.snippet","max_results":3}
]}
```

它是查询源，不要在数据页绑定成某个域的权威源；`read` 会被 `data.query_capability_invalid` 拒绝。

## 限制

- 插件单次调用硬上限 30 秒；HTTP 超时默认 25 秒，最大 28 秒。
- `max_results` 有效上限 10（实测 21 会被服务端截到 10）。
- 搜索正文默认单条 4000 字符、总量 40000；抽取默认 50000。
- `published_at` 经常为空或相对值（如 `3 hours ago`），不能当 PIT 时点。
- 匿名配额 20 次/天/IP；连续使用建议在配置页填 Key。
- `symbols` 在 HTTP 层是逗号分隔的，查询词里的半角逗号会被拆开；插件用空格重新拼接。

## 错误码

| 错误码 | 触发 |
|---|---|
| `anysearch.invalid_request` | 缺查询词/URL、参数非法 |
| `anysearch.invalid_url` | extract 的 URL 不是 http(s) 绝对地址 |
| `anysearch.tag_required` | 垂类搜索没配 `tag` |
| `anysearch.invalid_zone` | `zone` 不是 `cn`/`intl` |
| `anysearch.invalid_format` | `format` 不是 `json`/`markdown` |
| `anysearch.unauthorized` / `forbidden` | Key 无效/过期/禁用 |
| `anysearch.quota_exhausted` | 匿名或账号配额用尽（HTTP 402） |
| `anysearch.rate_limited` | 触发限流（HTTP 429） |
| `anysearch.extract_failed` | 目标网页无法抽取（HTTP 422） |
| `anysearch.upstream` | 上游 502/503 或业务码非 0 |
| `anysearch.timeout` / `network` | 客户端超时/网络失败 |
| `anysearch.invalid_response` | 上游响应不是合法 JSON |

错误消息带 `request_id`，便于向 AnySearch 报障。

## 构建与测试

```bash
cargo fmt --all --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo test --offline --test live -- --ignored   # 需要 ANYSEARCH_API_KEY
```

发布：

```bash
scripts/release.sh --no-tag --allow-dirty
```

脚本只构建、打包、算 SHA256；签名必须离线用发布者私钥完成，脚本不接触私钥。

### GitHub Release 自动发布

`.github/workflows/release.yml` 在推送 `v*` tag 时自动测试、构建、签名、打包，并把 zip 上传到 GitHub Release。签名私钥放在仓库 secret `PUBLISHER_PRIVATE_KEY`（Ed25519 PEM 全文），只用于 Actions，不落仓库：

Settings → Secrets and variables → Actions → New repository secret。

对已有 tag 手动补发：Actions → release → Run workflow → tag 填 `v0.1.0`。命令行等价（需先 `gh auth login`）：

```bash
gh secret set PUBLISHER_PRIVATE_KEY < ~/.config/bs-ths/publisher.pem
gh workflow run release.yml -f tag=v0.1.0
```

secret 用的是与已装插件相同的发布者钥匙（指纹 `2af654439081bbd6`）。工作流会把 tag 与 `Cargo.toml` 版本做一致性校验，签完再跑 `scripts/check_release.py`。

## 文档

- [`docs/架构-v1.md`](docs/架构-v1.md)
- [`docs/能力覆盖-v1.md`](docs/能力覆盖-v1.md)
- [`docs/版本策略-v1.md`](docs/版本策略-v1.md)
- [`CHANGELOG.md`](CHANGELOG.md)

接口依据：[AnySearch 文档](https://www.anysearch.com/docs)。
设计参考 AnySearch 官方 DSH 插件（MIT），未复制其代码。
