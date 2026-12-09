# Code Search — Last Phase Report
## Báo cáo trạng thái các vấn đề còn tồn đọng

> Ngày cập nhật: 2026-12-07
>
> Kế hoạch: `docs/search-code/last-phase/plan.md`
>
> Query-plan evidence: `docs/search-code/last-phase/query-plan-report.md`
>
> Benchmark evidence: `docs/search-code/last-phase/benchmark-report.md`
>
> Phạm vi: shared code search, CLI/HTTP/MCP stdio evidence, benchmark/query-plan gate và các capability còn thiếu.
>
> Không thuộc phạm vi report này: skill search, embedding/LLM semantic search, và MCP HTTP/Streamable HTTP.

## 1. Kết luận hiện tại

```text
Last phase: OPEN pending explicit acceptance decision
Bounded implementation evidence: COMPLETE
MVP shared code search: PASS theo targeted local evidence
CLI code search: PASS theo targeted local evidence
HTTP code search: PASS theo targeted local evidence
CLI/HTTP domain parity: PASS
Project isolation and relation guards: PASS theo test hiện có
Benchmark execution: PASS bounded — see `benchmark-report.md`
Benchmark methodology: PASS bounded — actual concurrent execution measured; controlled cold database unavailable
Query-plan shape evidence: PASS bounded — seed and five relation shapes; see `query-plan-report.md`
Exact production `fetch_related` SQL parity: PASS bounded — shared allowlisted query builder
Actual concurrent execution: PASS bounded — measured actual_in_flight_max
Relation fixture correctness: PASS bounded — production parser/index/reconciliation
Relation latency: PASS bounded — relation_rows=1, related=1
Cursor pagination: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP stdio code-search adapter: PASS (project-scoped default built-in; see `report-register.md`)
MCP HTTP / Streamable HTTP code-search: OUT OF SCOPE hiện tại
FULLTEXT/projection: DEFERRED
Full all-targets: PARTIAL — prior run failed mcp_http_isolation and skills_api
Remote CI exact SHA: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Không được diễn giải kết luận trên thành `Phase 4 full PASS`.

## 2. Implementation boundary hiện tại

Code search đang dùng shared domain path:

```text
CLI
  -> SearchRequest
  -> modules::tools::code_search::search
  -> SearchResponse

HTTP
  -> SearchRequest
  -> modules::tools::code_search::search
  -> SearchResponse

MCP stdio
  -> project-bound code_search tool
  -> SearchRequest
  -> modules::tools::code_search::search
  -> SearchResponse (structuredContent)
```

Các file chính:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
src/modules/mcp/server.rs
src/modules/mcp/persistence.rs
src/modules/mcp/registry.rs
```

Boundary đã kiểm tra trong implementation:

```text
project_id được bind trong search repository queries
query/limit/related_limit bị giới hạn
path traversal bị từ chối
relation dùng allowlist
CLI không có SQL search riêng
HTTP không có SQL search riêng
search không mutate index
related result giữ resolution/checksum/version evidence
```

## 3. Local test evidence carried forward

Các suite targeted được chạy fresh lại ở Mục 17 ngày 2026-12-07; các mốc
Revision 11–14 bên dưới chỉ giữ lịch sử và không thay thế run mới.

### Code-search integration suite

```text
command:
  cargo test --test search_code --no-fail-fast -- --test-threads=1

result:
  16 passed
  0 failed
  0 ignored
```

Các behavior được test gồm:

```text
project-scoped search
evidence-backed result
stale mutation rejection
stale publication rejection
ambiguous related candidates
candidate project scope
stable related edge IDs/order/limit
imports/dependencies/calls/references/tests relation
production relation creation theo hai thứ tự endpoint
source/test deletion behavior
stale source/test checksum rejection
```

### CLI/HTTP API suite

```text
command:
  cargo test --test search_api --no-fail-fast -- --test-threads=1

result:
  5 passed
  0 failed
  0 ignored
```

Evidence:

```text
CLI/HTTP domain parity: PASS
CLI/HTTP tests-relation parity: PASS
cross-project isolation: PASS
HTTP authentication/bounded contract: PASS theo test hiện có
Admin policy behavior: PASS theo test hiện có
```

### CLI smoke (evidence trước đó)

```text
command:
  cargo run --quiet -- project search --help

result:
  PASS
```

CLI options được binary expose:

```text
--project-id
--query
--language
--path
--kind
--limit
--json
--include-related
--relation
--related-limit
--include-non-resolved
```

Smoke này chứng minh command/help wiring, không thay thế cho full production CLI invocation với fixture database.

## 4. Benchmark evidence hiện có

Command:

```text
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Kết quả test:

```text
1 passed
0 failed
0 ignored
```

Environment được in bởi benchmark:

```text
MariaDB: 11.8.9-MariaDB-4ubuntu2
build: debug
fixture: 20 files + production relation fixture
```

Kết quả case `related` từ lần chạy default ở Revision 11 (2026-12-07):

```text
relation_fixture=production_path relation=imports relation_rows=1
configured_concurrency=1 actual_in_flight_max=1
samples=10 errors=0 timeouts=0 join_errors=0 results=1 related=1
p50_us=6383 p95_us=10189 p99_us=10189
```

Revision 10 smoke đã đo `actual_in_flight_max=2` với concurrency cấu hình 2.
Xem phạm vi từng lần chạy trong [benchmark-report.md](benchmark-report.md).

### Giới hạn của evidence benchmark

Benchmark hiện tại đủ để ghi nhận bounded baseline; chi tiết nằm tại `benchmark-report.md`, nhưng chưa đủ để claim scale hoặc production SLO:

```text
default và smoke đã xác minh với relation fixture; upper clamp chỉ có evidence từ trước Revision 10
chưa có controlled cold database
đã đo actual concurrent execution bounded
đã có relation fixture qua production path
chưa có remote CI exact-SHA evidence trong run hiện tại
```

Trạng thái benchmark:

```text
Benchmark execution: PASS bounded — see `benchmark-report.md`
Benchmark methodology: PASS bounded — actual concurrent execution measured; cold database and remote CI remain unavailable
```

Không dùng benchmark output trên để tự động kết luận cần FULLTEXT, projection, cursor hoặc cache.

## 5. Query-plan status

Chi tiết evidence nằm tại:

```text
docs/search-code/last-phase/query-plan-report.md
```

```text
Query-plan shape evidence: PASS bounded
Seed shape: PASS bounded
Relation shapes: PASS bounded — imports, dependencies, calls, references, tests
EXPLAIN failures: fail benchmark, không tạo summary rỗng
Exact production `fetch_related` SQL parity: PASS bounded — shared allowlisted query builder
Relation fixture rows: PASS — relation_rows=1, related=1
Relation correctness/latency claim từ benchmark: PASS bounded — relation_rows=1, related=1
FULLTEXT/projection decision: DEFERRED
```

Parity áp dụng cho SQL truy xuất relation mặc định dùng chung builder; latency được đo riêng bằng case related bounded. Hai kết quả này chưa chứng minh hiệu năng ở quy mô production. Query optimization chỉ được mở sau khi có workload đại diện, bottleneck đo được và correctness comparison before/after.

## 6. Cursor pagination status

```text
Implementation: NOT OPENED
Verification: NOT RUN
Status: DEFERRED
```

Gate chưa được mở vì hiện chưa có evidence chứng minh top-N bounded contract không đủ, cũng chưa có product requirement pagination được ghi nhận trong last-phase evidence.

Nếu mở sau này, cursor phải nằm trong shared domain và bind tối thiểu:

```text
project_id
normalized query/filter
language/path/kind
relation/include_related/related_limit
authorization scope nếu có
stable sort position
index/graph/resolver revisions
cursor schema/integrity
```

## 7. Cache status

```text
Implementation: NOT OPENED
Verification: NOT RUN
Status: DEFERRED
```

Chưa có measured bottleneck hoặc explicit cache requirement đủ để mở implementation.

Không thêm cache chỉ dựa trên benchmark fixture nhỏ. Nếu mở sau này, cache phải dùng shared search path và kiểm tra:

```text
project isolation
query/filter/limit binding
authorization scope
index/graph/resolver revision
TTL/size/entry bounds
stale/deleted relation safety
CLI/HTTP parity
```

## 8. MCP code-search status

MCP stdio `code_search` đã được triển khai theo project/session binding hiện tại:

```text
MCP stdio project/session binding: PASS
MCP stdio authentication and project isolation: PASS theo local harness
MCP stdio code-search serialization: PASS (`structuredContent` dùng `SearchResponse`)
MCP stdio parity path: PASS — không có SQL/ranking/scan riêng
```

Trạng thái chính xác:

```text
MCP stdio code-search adapter: PASS (project-scoped default built-in)
MCP HTTP / Streamable HTTP code-search: OUT OF SCOPE hiện tại
```

Nếu có requirement mới, adapter phải dùng:

```text
MCP code_search
  -> SearchRequest
  -> shared code_search::search
  -> SearchResponse
```

Không được tạo SQL, ranking, filesystem scan hoặc project override riêng trong MCP adapter.

MCP HTTP/Streamable HTTP không được claim trong report này.

## 9. Acceptance matrix

| Capability | Status | Evidence / blocker |
|---|---|---|
| Shared `SearchRequest`/`SearchResponse` | PASS | `code_search.rs`, CLI/API tests |
| Project-scoped SQL retrieval | PASS | `search_code`, `search_api` |
| Deterministic normalization/ranking | PASS theo targeted scope | code and search tests |
| CLI search wiring | PASS theo targeted scope | CLI help smoke, shared domain call |
| HTTP search wiring | PASS theo targeted scope | `search_api`: 5 passed |
| CLI/HTTP parity | PASS | parity tests |
| Relation evidence and stale guards | PASS theo test matrix | `search_code`: 16 passed |
| Benchmark execution | PASS bounded | Revision 11: 1 passed, 0 failed, 0 ignored |
| Benchmark methodology | PASS bounded | actual concurrent execution measured; cold/remote evidence unavailable |
| Query-plan shape evidence | PASS bounded | seed + five relation shapes; see `query-plan-report.md` |
| Configured concurrency | PASS bounded | clamped to 1..16 and reported |
| Actual concurrent execution | PASS bounded | measured `actual_in_flight_max` within configured semaphore bound |
| Exact production query parity | PASS bounded | EXPLAIN dùng builder chung với `fetch_related` |
| Relation correctness | PASS bounded | production fixture yielded `relation_rows=1`, `related=1`; `search_code`: 16 passed |
| Relation latency | PASS bounded | benchmark output `relation_rows=1`, `related=1` |
| FULLTEXT/projection optimization | DEFERRED | chưa có bottleneck evidence |
| Cursor pagination | DEFERRED / NOT OPENED | chưa có requirement/degradation gate |
| Cache | DEFERRED / NOT OPENED | chưa có requirement/degradation gate |
| MCP stdio code-search adapter | PASS | project-bound tool, shared search path, local isolation/parity evidence |
| MCP HTTP / Streamable HTTP code-search | OUT OF SCOPE | HTTP transport/auth/reconnect contract chưa mở |
| Remote CI exact SHA | NOT VERIFIED trong run này | chưa chạy/đối chiếu fresh exact SHA |
| Full all-targets | PARTIAL | Revision 10: failures in `mcp_http_isolation` and `skills_api`, outside code-search scope; not rerun for this revision |
| Full last-phase closure | OPEN | pending explicit maintainer/product acceptance decision |

## 10. Handoff cho maintainer/product

Evidence cho bounded code search đã đủ để bàn giao. Quyết định còn lại là
có chấp nhận phạm vi bounded được mô tả trong acceptance matrix hay không.
Nếu chấp nhận, ghi quyết định theo mẫu trong [Revision 13](revision-13.md)
trước khi đổi trạng thái phase. Không mở thêm việc nếu chưa có yêu cầu mới
hoặc regression được tái hiện.

## 11. Validation policy

Khi có thay đổi production code, phải chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Không tính các trường hợp sau là PASS:

```text
ignored test
blocked test
command chưa chạy đến exit
benchmark output không có correctness evidence
old report thay cho fresh evidence
local test thay cho remote CI/production evidence
```

## 12. Security and integrity boundaries

Last phase phải giữ:

```text
project_id ở mọi repository query
FileService boundary khi có filesystem operation
checksum/index/graph/resolver guards
stale/ambiguous/unresolved không được trình bày thành current exact
search không mutate index
bounded query/limit/related/concurrency
không log secret, token, password, DATABASE_URL hoặc raw source
không arbitrary filesystem/shell/network handler
```

Không dùng database mutation hoặc xóa dữ liệu production để làm test pass.

## 13. Final status

```text
Overall last phase: OPEN pending explicit acceptance decision
Bounded implementation evidence: COMPLETE
Current MVP: PASS theo targeted local evidence
Current benchmark: PASS bounded
Query-plan shape evidence: PASS bounded
Exact production query parity: PASS bounded — shared allowlisted builder
Relation fixture correctness: PASS bounded — production parser/index/reconciliation
Relation latency: PASS bounded — relation_rows=1, related=1
Actual concurrent execution: PASS bounded — measured actual_in_flight_max
Full all-targets: PARTIAL — mcp_http_isolation and skills_api
Remote CI exact SHA: NOT VERIFIED
Production SLO: NOT CLAIMED
FULLTEXT/projection: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
MCP stdio code-search: PASS (project-scoped default built-in)
MCP HTTP / Streamable HTTP code-search: OUT OF SCOPE
```

## 14. Historical statuses — superseded by the Revision 12–13 handoff

Revision 6–9 describe the state before the Revision 10 fixture and shared SQL builder. Revision 10–11 record the local runs cited by this handoff.

### Revision 6 status

Fresh review confirms the following consistent classification:

```text
Benchmark execution: PASS bounded — see benchmark-report.md
Benchmark methodology: PASS bounded
Configured concurrency: PASS bounded
Actual concurrent execution: PASS bounded — measured in-flight bound and real error/timeout counters
Seed/relation query-plan shapes: PASS bounded — see query-plan-report.md
Exact production fetch_related SQL parity: NOT VERIFIED (historical)
Relation correctness: PASS in search_code scope
Relation latency: NOT VERIFIED (historical; benchmark relation rows were unavailable then)
Cursor/cache/MCP: DEFERRED or OUT OF SCOPE
```

No production search query, index, cursor, cache, or MCP adapter was added. Last phase remains OPEN pending a real relation benchmark fixture and exact parity evidence.

### Revision 8 status (historical; superseded)

Benchmark then used a bounded Tokio `JoinSet` plus semaphore runner. Relation rows and the shared SQL builder were not yet available at that historical point.

### Revision 9 status (historical; superseded)

Revision 9 added an in-flight drop guard and counted request errors and timeouts. The production relation fixture and shared production/EXPLAIN builder were still pending and landed in Revision 10.

### Revision 7 decision (historical; superseded)

Revision 7 kept FULLTEXT/projection, cursor, cache and MCP code-search gated.
The representative EXPLAIN shapes and bounded baseline were available then;
exact SQL parity and relation latency were still unverified. Actual concurrent
execution had not yet been demonstrated for Revision 7.

### Revision 10 status

Fresh local evidence ngày 2026-12-07:

```text
relation_fixture=production_path relation=imports relation_rows=1
related case: samples=10 errors=0 timeouts=0 join_errors=0 actual_in_flight_max=1 related=1
shared relation query builder: PASS bounded
search_code: 16 passed, 0 failed, 0 ignored
search_api: 5 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS
```

Revision 10 hoàn tất các sửa code benchmark yêu cầu. Last phase vẫn OPEN vì cursor, cache và MCP code-search tiếp tục DEFERRED/OUT OF SCOPE; evidence này không phải production SLO hoặc remote CI.

### Revision 10 validation note

`cargo test --all-targets --no-fail-fast -- --test-threads=1` completed but exposed two unrelated pre-existing integration failures outside this revision (`mcp_http_isolation` and `skills_api`); therefore full all-target regression is not claimed PASS. The targeted search suites and benchmark passed, and `cargo check --all-targets` plus formatting/diff checks passed.


### Revision 11 status

Revision 11 made a documentation update and reran targeted checks. Evidence recorded then:

```text
shared production/EXPLAIN relation builder: PASS bounded
production parser/index/reconciliation relation fixture: PASS bounded
relation_rows=1, related=1
actual_in_flight_max <= configured concurrency
errors=0, timeouts=0, join_errors=0
search_code: 16 passed, 0 failed, 0 ignored
search_api: 5 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS
full cargo test --all-targets: not rerun; Revision 10 PARTIAL carried forward
```

No production SLO, remote CI, or Phase 4 full PASS is claimed. Cursor, cache, FULLTEXT/projection and MCP code-search remain deferred or out of scope.

## 15. Revision 12–13 — kết quả bàn giao

Rà soát `search_repository.rs` và `search_benchmark.rs`: các truy vấn
giữ phạm vi project, relation dùng danh sách cố định và EXPLAIN dùng chung
builder với `fetch_related`. Các guard checksum, publication, index, graph
và resolver vẫn giữ nguyên. Fixture đi qua parser → index → reconciliation,
đếm relation từ search response; cleanup chỉ xóa project fixture theo ID.
Semaphore giữ giới hạn tải; bộ đếm ghi nhận lỗi request, timeout và lỗi join;
chỉ mẫu thành công được tính latency.

- Code thay đổi trong Revision 12–13: **không**. Chỉ đồng bộ ba báo cáo.
- Validation lần này: `git diff --check` cho thay đổi tài liệu; không có fresh code test.
- Targeted evidence từ Revision 11: `search_code` 16 pass, `search_api` 5 pass,
  `search_benchmark` 1 pass; mỗi suite 0 fail, 0 ignored. `cargo check --all-targets` PASS.
- Full all-targets từ Revision 10: **PARTIAL**, 2 test fail ở
  `mcp_http_isolation` và `skills_api`, ngoài phạm vi code search.
  Hai test ignored nằm ở `graph_reconciliation` và `worker_watcher`;
  không tính vào PASS. Không chạy lại full suite lần này.
- Remote CI exact SHA: **NOT VERIFIED**. Controlled cold database chưa đo;
  không kết luận production SLO hay Phase 4 full PASS.

Revision 12–13 đã hoàn tất rà soát và bàn giao. Last phase vẫn **OPEN**
cho đến khi maintainer hoặc product owner ghi quyết định chấp nhận phạm vi bounded.

## 16. Revision 14 — limitations workstream

Revision 14 đã reproduce riêng hai failure của full suite:

```text
command:
  cargo test --test mcp_http_isolation --no-fail-fast -- --nocapture --test-threads=1
exit: 101
failed: http_project_a_b_global_scope
first relevant error: tests/mcp_http_isolation.rs:251
  expected error message "skill_checksum_mismatch", received null
secondary failure: subprocess status.success() assertion at line 91

command:
  cargo test --test skills_api --no-fail-fast -- --nocapture --test-threads=1
exit: 101
failed: live_project_skill_search_is_authenticated_and_isolated
first relevant error: tests/skills_api.rs:234
  expected a result with project_id == project A, but no such result was returned
```

Phân loại evidence:

```text
deterministic local reproduction: observed in the dedicated runs and the prior full-suite run
code-search regression: not indicated — stack traces are in MCP/Skills tests and current diff only touches search benchmark/query-builder code
base-SHA pre-existing proof: NOT VERIFIED — no clean base checkout or matching CI run was available
full all-targets: PARTIAL/BLOCKED for this workstream
owner/action: MCP/Skills maintainer must repair the live source/checksum and project-scope fixtures, then rerun both tests and the serial full suite
```

Revision 14 did not modify production code. The bounded code-search evidence at
that historical point remains:

```text
search_code: 16 passed
search_api: 5 passed
search_benchmark: 1 passed with relation_rows=1, related=1
cargo check --all-targets: PASS
```

Other limitation gates remain explicit:

```text
Remote CI exact SHA: NOT VERIFIED
Controlled cold database: NOT AVAILABLE
Production SLO/scale: NOT CLAIMED
Cursor: DEFERRED / NOT OPENED
Cache: DEFERRED / NOT OPENED
FULLTEXT/projection/index optimization: DEFERRED
MCP code-search: historical status was NOT OPENED / OUT OF SCOPE
```

No cursor, cache, index optimization, MCP HTTP adapter, database restart, or
remote CI claim was introduced. At Revision 14, no MCP adapter claim was made;
the later stdio adapter status is recorded in the current sections above. Last
phase remains **OPEN** pending the explicit acceptance decision and resolution
of the separately owned full-suite failures.

## 17. Line-number metadata update — Revision 1 — 2026-12-07

Implemented the line-number plan from `plan-line-numbers.md` (the requested
`plan-line-number.md` path was not present). Existing
`code_index_symbols.start_line` and `end_line` values now flow through the
shared search path:

```text
code_index_symbols
  -> SearchRow.start_line/end_line
  -> SearchResult.start_line/end_line
  -> CLI text/JSON, HTTP JSON, MCP stdio structuredContent
```

No migration, ranking, limit, project-scope guard, MCP input schema, schema
hash, or raw-source response was changed. File-level rows return null line
metadata; symbol rows return the parser's one-based inclusive range. CLI text
output now includes `Lines: start-end` and uses `-` when unavailable.

### Validation

```text
cargo check --all-targets                              PASS (existing warnings only)
cargo fmt --check                                      PASS
cargo test --test search_code --no-fail-fast ...        PASS — 16 passed, 0 failed, 0 ignored
cargo test --test search_api --no-fail-fast ...        PASS — 5 passed, 0 failed, 0 ignored
cargo test --test search_benchmark --no-fail-fast ...   PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_local_mutation ...     PASS — 13 passed, 0 failed, 0 ignored
cargo test --test mcp_reconciliation --no-fail-fast ... PASS — 1 passed, 0 failed, 0 ignored
git diff --check                                        PASS
```

Fresh Revision 1 evidence includes Rust symbol ranges `4-5`, HTTP JSON `1-1`,
MCP stdio JSON `1-1`, CLI/HTTP domain parity, and benchmark relation fixture
`relation_rows=1`, `related=1`, with `errors=0`, `timeouts=0`, and
`join_errors=0`. Full all-targets, remote CI and production SLO remain as
classified above.
