# Giai đoạn 4 — Revision 8
## Hướng dẫn chỉnh sửa sau báo cáo Revision 7

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-7.md`, `revision-7-rp.md`, `revision-6-rp.md`, `tests-relation-schema-audit.md`.
>
> Phạm vi bắt buộc: **MCP không thuộc R8**. MCP có kế hoạch riêng của người dùng; không đọc/triển khai/review MCP như một phần của R8.
>
> Kết luận R7: **Workstream A live modify/delete PASS theo verified scope**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**; **scale/FULLTEXT/cursor/cache DEFERRED**; **MCP OUT OF SCOPE R7**.

## 1. Đánh giá Revision 7

### Đã đạt

R7 đã thực hiện đúng scope lock:

```text
không sửa Rust code speculative
không tạo src/mcp
không thêm MCP dependency/test
không mở rename/tests relation/scale khi thiếu trigger
```

Regression evidence được giữ:

```text
worker_watcher: 4 passed
search_code: 10 passed
search_api: 4 passed
fmt/check/validation: PASS
migration isolated test: ignored theo contract
```

Workstream A hiện có thể giữ:

```text
Live graph modify: PASS
Live graph delete: PASS
```

### Các status phải giữ nguyên

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT: DEFERRED
Cursor/cache: DEFERRED
MCP: OUT OF SCOPE R8 — kế hoạch riêng
```

Không chuyển `Phase 4 overall` thành `PASS` nếu chỉ Workstream A PASS và các capability còn lại chưa có evidence.

## 2. Scope lock R8 — loại MCP hoàn toàn

R8 không được làm:

```text
không tạo hoặc sửa src/mcp
không thêm rmcp/MCP SDK/transport dependency
không thêm MCP tool/schema/auth/transport test
không cập nhật MCP acceptance matrix
không dùng MCP làm trigger cho tests relation hoặc semantic search
không claim MCP PASS, PARTIAL hoặc BLOCKED trong R8
```

Trong report R8 chỉ ghi một dòng scope:

```text
MCP: OUT OF SCOPE R8 — người dùng có kế hoạch riêng.
```

Không đưa nội dung kế hoạch MCP riêng vào release decision của R8.

## 3. Quyết định R8: closure hay mở workstream có trigger

Vì R7 không có trigger mới, mặc định R8 là **closure/handoff revision**, không phải code revision.

Chỉ mở code nếu có trigger được xác nhận cho đúng capability:

| Workstream | Trigger bắt buộc | Deliverable trước code |
|---|---|---|
| Rename graph | Product requirement, production repro hoặc bug sau rename | `plan-rename-graph.md` |
| Tests relation | Requirement test-to-source/navigation | `plan-tests-relation.md` |
| Scale/FULLTEXT | SLO + workload + query-plan bottleneck | `plan-scale.md` |
| Cursor/cache | Requirement hoặc top-N degradation evidence | Contract/plan riêng |
| MCP | Không thuộc R8 | Kế hoạch riêng của người dùng |

Nếu không có trigger, không sửa code chỉ để tạo thêm revision.

## 4. P0 — Giữ Workstream A không regression

Mọi thay đổi code trong R8 hoặc sau này phải giữ invariant:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
checksum/version lấy từ row/runtime thật
stale/deleted target không trả như resolved/current
project/candidate isolation
CLI/HTTP parity
```

Validation bắt buộc khi có code:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu chỉ sửa documentation thì không cần chạy lại remote CI code gate; không được mô tả evidence historical như một run mới.

## 5. P1 — Rename graph publication tiếp tục DEFERRED

R7 chỉ có filesystem rename evidence:

```text
filesystem rename/checksum flow: PASS
atomic/eventual graph rename publication: chưa verified
```

Không được thêm Case C trong R8 khi chưa có requirement/repro. Nếu có trigger, phải tạo plan trước:

```text
docs/search-code/giai-doan-4/plan-rename-graph.md
```

Plan tối thiểu phải xác định:

```text
old/new job behavior
atomic hay eventual contract
old path hard-delete/stale/tombstone
new path checksum/index version
graph publication ordering
retry/failure/recovery
search behavior trong transition
CLI/HTTP parity
```

Case C chỉ được claim PASS khi old path không còn current, new path current có checksum/version thật, publication tăng/được xác minh và search trả new path.

## 6. P1 — Tests relation semantics tiếp tục DEFERRED

Schema audit hiện chỉ chứng minh:

```text
test_file_id -> code_index_files.id: PASS audit
source_file_id -> code_index_files.id: PASS audit
project scope: PASS audit
```

Chưa có:

```text
resolution_status/reason contract
index_version/graph_version/publication guard
source/test checksum semantics
RelatedResult/API/CLI mapping
stale/delete behavior
```

Vì vậy R8 không được:

```text
thêm tests vào relation allowlist
thêm tests vào SearchRequest
thêm SQL related dựa trên FK đơn thuần
tạo graph row/version/checksum giả
dùng tên file/symbol để suy ra relation current
đưa tests relation vào HTTP/CLI hoặc MCP
```

Nếu có requirement, tạo `plan-tests-relation.md` và chốt contract/migration/backfill/rollback trước khi sửa code.

## 7. P1 — Scale/FULLTEXT/cursor/cache không tự động mở

### FULLTEXT/projection

Chỉ mở khi có đủ:

```text
representative workload
p50/p95/p99 evidence
EXPLAIN/query-plan bottleneck
bounded concurrency degradation
checksum/version invalidation design
```

### Cursor/cache

Chỉ mở khi bounded top-N không đáp ứng requirement hoặc có degradation evidence. Contract phải bind:

```text
project_id
normalized query/filter/order
index_version
graph_version/graph_index_version
resolver_version
authorization scope
```

Không thêm speculative FULLTEXT, cache hoặc cursor trong R8.

## 8. Documentation và report R8

Tạo report:

```text
docs/search-code/giai-doan-4/revision-8-rp.md
```

Report phải ghi rõ:

```text
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R8 — kế hoạch riêng
Remote CI: historical PASS theo đúng commit code gần nhất
```

Nếu R8 chỉ là documentation closure, không tạo commit code và không claim remote run mới. Nếu có code mới do trigger hợp lệ, remote run phải có đúng `headSha`, run ID/URL/job/conclusion.

## 9. Acceptance matrix R8

| Capability | R7 status | R8 decision | Điều kiện mở lại |
|---|---|---|---|
| Live graph modify | PASS | Giữ PASS | Regression fail |
| Live graph delete | PASS | Giữ PASS | Regression fail |
| Rename graph publication | DEFERRED | Giữ DEFERRED | Requirement/repro + plan |
| Tests relation direction | PASS audit | Giữ PASS audit | Schema thay đổi |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative contract |
| Scale/FULLTEXT | DEFERRED | Giữ DEFERRED | SLO/query-plan/load evidence |
| Cursor/cache | DEFERRED | Giữ DEFERRED | Requirement/degradation |
| CLI/HTTP parity | PASS | Giữ PASS | Regression |
| Remote CI R4 SHA | PASS historical | Giữ historical evidence | Code/workflow commit mới |
| MCP | OUT OF SCOPE R7 | OUT OF SCOPE R8 | Kế hoạch riêng của người dùng |

## 10. Release decision rules

### R8 closure hợp lệ

```text
Phase 4 Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R8 — kế hoạch riêng
Phase 4 overall: PARTIAL theo verified scope
```

### R8 code change hợp lệ

Chỉ khi có trigger và plan riêng cho:

```text
rename
 tests relation
scale/FULLTEXT
cursor/cache
```

Mỗi capability phải có acceptance riêng; không gom vào một commit không rõ boundary.

### BLOCKED

```text
MCP bị đưa vào R8 trái scope
modify/delete regression fail
rename claim PASS từ filesystem rename בלבד
tests relation claim PASS từ FK בלבד
FULLTEXT/cache/cursor thêm không có evidence
stale/deleted target trả current
secret xuất hiện trong diagnostic
report gọi toàn bộ Phase 4 PASS dù capability deferred
```

## 11. Thứ tự thực hiện R8

```text
1. Giữ MCP ngoài toàn bộ scope R8.
2. Không sửa modify/delete đã PASS.
3. Kiểm tra có trigger thật cho rename/tests relation/scale/cursor/cache không.
4. Nếu không có trigger, chốt closure/handoff documentation.
5. Nếu có trigger, tạo plan riêng trước khi code.
6. Chạy regression nếu có code thay đổi.
7. Chỉ tạo remote CI run mới cho commit code/workflow mới.
8. Viết revision-8-rp.md với status tách biệt.
```

## 12. Kết luận

R7 đã chốt đúng Workstream A và không mở code speculative. R8 tiếp tục giữ quyết định đó:

```text
live graph modify/delete: PASS
rename graph publication: DEFERRED
tests relation semantics: DEFERRED
scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R8 — kế hoạch riêng
```

Không cần kéo dài Phase 4 bằng việc lặp lại evidence đã PASS hoặc triển khai capability chưa có trigger. Deterministic ForgeRust Code Index/Code Graph vẫn là source of truth cho mọi workstream tương lai.
