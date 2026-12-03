# Giai đoạn 4 — Revision 6
## Hướng dẫn chỉnh sửa sau báo cáo Revision 5

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-5.md`, `revision-5-rp.md`, `tests-relation-schema-audit.md`.
>
> Kết luận R5: **Phase 4 Workstream A modify/delete PASS theo verified scope**; **remote CI evidence kế thừa từ commit R4 PASS**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**. R5 là closure documentation, không có code/workflow commit mới.

## 1. Đánh giá Revision 5

### Đã chốt đúng

R5 đã không mở code speculative và ghi rõ:

```text
Live graph modify: PASS
Live graph delete: PASS
Remote CI đúng Phase 4 SHA: PASS theo commit d1c0beaa...
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
```

Regression evidence của modify/delete vẫn đầy đủ:

```text
worker_watcher: 4 passed
search_code: 10 passed
search_api: 4 passed
fmt/check/full validation: PASS
migration isolated test: ignored theo contract
```

Filesystem rename được phân biệt đúng với graph rename publication. Schema direction của tests relation cũng không bị trình bày quá mức thành semantic PASS.

### Kết luận cần giữ

```text
Phase 4 Workstream A: PASS theo verified scope
Phase 4 overall: PARTIAL nếu bao gồm capability deferred
```

Không cần tạo thêm revision chỉ để lặp lại cùng evidence modify/delete.

## 2. Quyết định phạm vi R6

R6 không được tự động mở rename hoặc tests relation. Chỉ mở một trong các workstream sau nếu có trigger rõ ràng:

```text
A. MCP read-only adapter cho CodeSearchTool hiện có;
B. Scale benchmark/query-plan;
C. Rename graph publication;
D. Tests relation contract.
```

Theo hướng product hiện tại, ưu tiên hợp lý là **MCP read-only adapter** nếu cần tích hợp agent/tooling. MCP không phải semantic graph engine và không cần mở tests relation.

Nếu không có requirement mới, R6 nên là closure/handoff report, không thêm code.

## 3. P0 — Nếu triển khai MCP read-only adapter

### 3.1. Kiến trúc bắt buộc

MCP chỉ là adapter surface thứ ba, không tạo search implementation mới:

```text
CLI ─┐
HTTP ├─> src/modules/tools/code_search.rs
MCP ─┘             -> SearchRepository
```

MCP tool dự kiến:

```text
code_search
```

Handler phải:

```text
validate input schema
-> project authorization
-> SearchRequest
-> CodeSearchTool
-> SearchResponse
```

Không viết SQL, ranking hoặc graph resolution mới trong MCP layer.

### 3.2. Input contract

Input phải map rõ với `SearchRequest` hiện có:

```text
project_id
query
language
path_prefix
kind
limit
include_related
relation
related_limit
include_non_resolved nếu policy cho phép
```

Giữ nguyên bounds hiện tại:

```text
query length <= MAX_QUERY_CHARS
limit <= MAX_SEARCH_LIMIT
related_limit <= MAX_SEARCH_LIMIT
relation phải thuộc allowlist
path relative và project-scoped
```

Không cho MCP input override authorization context hoặc project scope đã được xác thực.

### 3.3. Authorization và non-resolved policy

MCP không được bypass policy HTTP/CLI:

```text
missing authentication -> reject theo MCP transport/auth convention
non-admin/project unauthorized -> reject
include_non_resolved -> permission-controlled
cross-project candidate -> không được leak
```

Nếu transport MCP chưa có authentication convention trong repository, phải ghi gap và không tự coi `project_id` là authorization.

### 3.4. Response contract

Trả domain `SearchResponse` hiện có, giữ nguyên:

```text
path
symbol_key
name/kind/language
score/matched_fields
sha256
index_version/status
related edge_id/relation/resolution_status/reason/candidates
```

Không trả source bytes mặc định. Không suy ra relation từ LLM hoặc tên symbol.

### 3.5. Tests MCP

Tạo test parity với cùng fixture/request:

```text
MCP code_search == CodeSearchTool domain response
MCP code_search == HTTP JSON domain result
same ordering
same score/matched_fields
same checksum/index/graph evidence
same stale/candidate policy
same project isolation
invalid bounds rejected
unauthorized/non-admin policy preserved
```

MCP test không được chỉ kiểm tra JSON schema; phải gọi search domain thật hoặc test adapter ở boundary phù hợp.

## 4. P0 — MCP security và operational boundary

MCP adapter phải giữ:

```text
read-only
no index mutation
no filesystem scan ngoài CodeSearchTool
no worker restart
no migration
no arbitrary SQL
no raw source secret
no credential logging
```

Structured logs chỉ ghi metadata an toàn:

```text
tool name
project_id
query fingerprint
filters
limit
result count
index/graph/resolver version
status/duration
```

Không ghi:

```text
raw token/password
DATABASE_URL
full query nếu có secret risk
full source content
credential URI
```

Nếu MCP SDK/transport đưa raw request vào log, phải redaction trước khi claim security PASS.

## 5. P1 — Nếu chọn scale benchmark thay MCP

Tạo kế hoạch riêng:

```text
docs/search-code/giai-doan-4/plan-scale.md
```

Chỉ thêm FULLTEXT/projection khi có:

```text
p50/p95/p99 bottleneck
EXPLAIN/query-plan evidence
representative workload
bounded concurrency degradation
checksum/version invalidation design
```

Không dùng benchmark fixture nhỏ để claim production SLO.

## 6. P1 — Rename và tests relation vẫn deferred

### Rename graph publication

Giữ:

```text
filesystem rename regression: PASS
rename graph publication: DEFERRED
```

Chỉ mở khi có requirement/repro và plan riêng:

```text
docs/search-code/giai-doan-4/plan-rename-graph.md
```

### Tests relation

Giữ:

```text
test_file_id -> source_file_id: PASS audit
tests relation semantics: DEFERRED
```

Không thêm `tests` vào MCP/HTTP/CLI relation allowlist. MCP adapter không được vô tình mở capability mà HTTP/CLI đang giữ deferred.

Nếu product cần test-to-source search, trước tiên tạo:

```text
docs/search-code/giai-doan-4/plan-tests-relation.md
```

với publication/version/checksum/RelatedResult contract và migration strategy.

## 7. Branch, commit và remote CI

R5 không có code commit mới. Nếu R6 triển khai MCP/benchmark:

```text
branch riêng cho Phase 4/R6
review diff trước commit
không push main
commit chỉ chứa scope R6
push đúng branch
xác nhận remote run headSha đúng commit
```

Local gates bắt buộc khi có code:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu MCP có integration test riêng:

```bash
cargo test --test mcp_search -- --nocapture
```

Remote report phải ghi:

```text
run ID/URL
job URL
head SHA
MariaDB readiness
fmt/check/test result
MCP test result
ignored tests
conclusion
```

Không dùng run R4 để claim MCP code PASS; remote evidence phải cùng SHA có MCP changes.

## 8. Deliverable R6 nếu chọn MCP

Tạo hoặc cập nhật:

```text
src/mcp/*
tests/mcp_search.rs
docs/search-code/giai-doan-4/mcp-code-search.md
docs/search-code/giai-doan-4/revision-6-rp.md
```

`mcp-code-search.md` phải ghi:

```text
transport và SDK convention thật của repository
input schema
auth/project scope
mapping SearchRequest/SearchResponse
error mapping
bounds
logging/redaction
parity tests
known limitations
```

Nếu repository chưa có MCP transport/SDK convention, deliverable trước tiên là architecture/contract plan; không thêm dependency hoặc server giả định mà chưa kiểm tra Cargo/project convention.

## 9. Acceptance matrix R6

| Capability | R5 status | R6 default | Điều kiện PASS |
|---|---|---|---|
| Live graph modify | PASS | Giữ PASS | Regression |
| Live graph delete | PASS | Giữ PASS | Regression |
| Remote CI R4 SHA | PASS | Giữ historical evidence | Code mới phải run đúng SHA |
| Rename graph publication | DEFERRED | Giữ DEFERRED | Requirement + E2E contract |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative schema/publication contract |
| MCP read-only code search | Chưa triển khai | Opt-in | Adapter/domain/auth/parity PASS |
| Scale/FULLTEXT | DEFERRED | Không tự mở | Bottleneck/query-plan evidence |
| LLM/embedding | Not implemented | Không mở | Semantic approval riêng |

## 10. Release decision rules

### Nếu R6 chỉ là closure

```text
Workstream A modify/delete: PASS
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
MCP: chưa triển khai
Phase 4 overall: PARTIAL theo verified scope
```

### Nếu R6 triển khai MCP thành công

```text
MCP read-only code_search: PASS theo verified scope
CLI/HTTP/MCP domain parity: PASS
Project/auth/isolation: PASS
No mutation/secret-safe: PASS
Rename/tests relation: vẫn DEFERRED
```

Không gọi toàn bộ Phase 4 `PASS` khi rename/tests relation vẫn chưa có contract/evidence.

### BLOCKED

```text
MCP có SQL/ranking/graph logic riêng
MCP bypass project authorization
MCP trả stale/ambiguous như current/resolved
MCP tạo path/relation mới
MCP làm mutate index hoặc restart worker
parity CLI/HTTP/MCP sai
remote run trỏ sai SHA
secret xuất hiện trong logs/artifacts
```

## 11. Thứ tự thực hiện R6

```text
1. Xác định R6 là closure hay mở MCP/scale/rename/tests relation.
2. Nếu không có requirement mới, không thêm code.
3. Nếu mở MCP, audit repository transport/SDK convention trước.
4. Tạo adapter mỏng dùng CodeSearchTool hiện có.
5. Thêm schema/auth/bounds/parity/security tests.
6. Chạy local regression và MCP tests.
7. Commit/push đúng branch và xác minh remote CI đúng SHA.
8. Viết revision-6-rp.md bằng evidence thật.
9. Giữ rename/tests relation DEFERRED nếu chưa có trigger.
```

## 12. Kết luận

R5 đã đóng Workstream A một cách hợp lệ. R6 không cần lặp lại live modify/delete hoặc mở capability deferred không có requirement. Nếu cần tích hợp agent/tooling, hướng phù hợp nhất là **MCP read-only adapter gọi search tool hiện có**, giữ deterministic Code Index/Code Graph làm source of truth và không cần delegate agent để làm search logic mới.
