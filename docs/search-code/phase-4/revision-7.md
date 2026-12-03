# Giai đoạn 4 — Revision 7
## Hướng dẫn chỉnh sửa sau báo cáo Revision 6

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-6.md`, `revision-6-rp.md`, `revision-5-rp.md`, `tests-relation-schema-audit.md`.
>
> Phạm vi R7: **không bao gồm MCP**. MCP có kế hoạch riêng và không được đưa vào acceptance, implementation, deferred matrix hoặc release decision của R7.
>
> Kết luận R6: **Workstream A live modify/delete PASS theo verified scope**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**; **MCP DEFERRED/NOT IMPLEMENTED theo một plan khác**; **scale/FULLTEXT DEFERRED**.

## 1. Đánh giá Revision 6

### Đã đạt

R6 đã audit repository và xác nhận:

```text
không có MCP SDK/transport convention
không có rmcp hoặc MCP server module
không có MCP auth/test harness
CodeSearchTool hiện tại có thể tái sử dụng sau này
```

Quyết định `MCP: DEFERRED/NOT IMPLEMENTED` là đúng theo scope người dùng. Không thêm dependency hoặc server giả định.

Các capability ForgeRust hiện có vẫn giữ:

```text
Live graph modify: PASS
Live graph delete: PASS
Remote CI R4 SHA: PASS historical
CLI/HTTP parity: PASS
```

### Scope lock R7

R7 tuyệt đối không làm:

```text
không tạo src/mcp
không thêm MCP dependency
không sửa mcp-code-search.md ngoài khi có yêu cầu riêng
không thêm MCP test
không dùng MCP làm lý do mở tests relation
không đưa MCP vào Phase 4 acceptance matrix R7
```

Nếu có thay đổi MCP trong working tree, phải tách riêng trước khi commit R7.

## 2. Capability còn lại trong R7

Sau khi loại MCP khỏi scope, R7 chỉ xem xét:

| Capability | Status | Quyết định R7 |
|---|---|---|
| Live graph modify | PASS | Giữ regression |
| Live graph delete | PASS | Giữ regression |
| Rename graph publication | DEFERRED | Chỉ mở khi có requirement/repro |
| Tests relation semantics | DEFERRED | Chỉ mở khi có authoritative contract |
| Scale/FULLTEXT | DEFERRED | Chỉ mở khi có SLO/query-plan evidence |
| Cursor/cache | DEFERRED | Chỉ mở khi có requirement/degradation |
| Per-user membership | DEFERRED | Product/schema requirement riêng |
| Metrics backend | DEFERRED | Application telemetry convention |
| LLM/embedding | Not implemented | Semantic approval riêng |
| MCP | OUT OF SCOPE R7 | Plan riêng của người dùng |

## 3. P0 — Giữ và chốt Workstream A

Không sửa code modify/delete đã PASS chỉ để tạo R7 code revision. Invariants bắt buộc giữ:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
new checksum/version lấy từ row/runtime thật
stale/deleted target không trả như resolved/current
project/candidate isolation
CLI/HTTP domain parity
```

Regression khi có bất kỳ code thay đổi nào:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Migration isolated test có thể tiếp tục `ignored` theo contract; phải ghi rõ, không dùng nó để claim migration capability PASS.

## 4. P1 — Rename graph publication

R6 không có requirement hoặc reproduction mới. Vì vậy R7 giữ:

```text
filesystem rename regression: PASS
rename graph publication: DEFERRED
```

Không dùng filesystem old/new event để suy ra atomic hoặc eventual graph publication semantics.

Chỉ mở rename khi có một trigger cụ thể:

```text
product requirement
production bug/reproduction
search result sai sau rename
path migration workflow bắt buộc graph current
```

Khi có trigger, tạo plan độc lập:

```text
docs/search-code/giai-doan-4/plan-rename-graph.md
```

Plan phải xác định:

```text
old/new job semantics
atomic hay eventual contract
old path hard-delete/stale/tombstone
new path checksum/version
publication ordering
retry/failure/recovery
search behavior during transition
CLI/HTTP parity
```

Không thêm Case C vào R7 nếu chưa có trigger. Nếu chỉ muốn ghi nhận gap, cập nhật report với `DEFERRED` có lý do.

## 5. P1 — Tests relation semantics

R6 không có evidence mới để mở tests relation. Giữ nguyên schema audit:

```text
test_file_id -> code_index_files.id: PASS audit
source_file_id -> code_index_files.id: PASS audit
project scope: PASS audit
resolution/publication/version/checksum semantics: DEFERRED
RelatedResult/API/CLI mapping: DEFERRED
```

Không thực hiện:

```text
không thêm relation tests vào SearchRequest
không thêm tests vào related allowlist
không thêm SQL mapping dựa trên FK đơn thuần
không tạo graph publication/version/checksum giả
không dùng filename/symbol matching
không đưa tests relation vào MCP, HTTP hoặc CLI trong R7
```

Nếu product yêu cầu test-to-source navigation, tạo plan độc lập:

```text
docs/search-code/giai-doan-4/plan-tests-relation.md
```

Plan phải có authoritative source, direction, publication/version/checksum, stale/delete, response mapping, authorization, migration/backfill/rollback. Chưa có plan được duyệt thì status vẫn `DEFERRED`.

## 6. P1 — Scale, FULLTEXT, cursor và cache

Các capability scale không tự động mở trong R7.

### FULLTEXT/projection

Chỉ mở khi có:

```text
representative workload
p50/p95/p99 bottleneck
EXPLAIN/query-plan evidence
bounded concurrency degradation
projection checksum/version invalidation design
```

Không gọi benchmark fixture nhỏ là production SLO.

### Cursor/cache

Chỉ mở khi bounded top-N không còn đáp ứng requirement hoặc có degradation evidence. Nếu được mở, phải giữ:

```text
cursor bind project/query/filter/order
cache bind project/query/index/graph/resolver/authorization
revision-safe invalidation
stale/permission safety
```

Không triển khai speculative cache hoặc pagination trong R7.

## 7. Không đưa MCP vào R7

MCP được loại khỏi toàn bộ hướng dẫn này theo yêu cầu phạm vi:

```text
R7 không triển khai MCP
R7 không review MCP implementation
R7 không claim MCP PASS/FAIL
R7 không dùng MCP để mở capability khác
R7 chỉ có thể ghi: MCP OUT OF SCOPE — kế hoạch riêng
```

Nếu sau này người dùng đưa kế hoạch MCP riêng, MCP sẽ được đánh giá ở tài liệu/branch/revision riêng, với acceptance và remote CI riêng. Không trộn commit hoặc evidence MCP vào R7.

## 8. Documentation và release decision

R7 report phải tách rõ:

```text
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED nếu chưa có trigger
MCP: OUT OF SCOPE R7 — kế hoạch riêng
```

Không dùng trạng thái:

```text
Full Phase 4 PASS
```

khi capability deferred vẫn chưa có evidence. Có thể ghi:

```text
Phase 4 Workstream A: PASS
Phase 4 overall: PARTIAL theo verified scope
```

## 9. Remote CI policy

R6 không có code commit mới ngoài scope MCP decision. Nếu R7 chỉ sửa tài liệu:

```text
không cần claim remote runtime mới
remote evidence code gần nhất vẫn là R4
```

Nếu R7 có code cho rename/scale/cursor/cache sau khi có requirement:

```text
commit đúng scope
push branch riêng
xác nhận headSha đúng commit
chờ workflow completed
ghi run ID/URL/job/conclusion
```

Không dùng remote run R4 để claim capability code mới PASS. Không đưa token/credential vào source hoặc report.

## 10. Acceptance matrix R7

| Capability | R6 status | R7 decision | Mở lại khi |
|---|---|---|---|
| Live graph modify | PASS | Giữ PASS | Regression fail |
| Live graph delete | PASS | Giữ PASS | Regression fail |
| Rename graph publication | DEFERRED | Giữ DEFERRED | Requirement/repro + plan |
| Tests relation direction | PASS audit | Giữ PASS audit | Schema thay đổi |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative contract |
| Scale/FULLTEXT | DEFERRED | Giữ DEFERRED | SLO/query-plan evidence |
| Cursor/cache | DEFERRED | Giữ DEFERRED | Requirement/degradation |
| CLI/HTTP parity | PASS | Giữ PASS | Regression |
| Remote CI R4 SHA | PASS historical | Giữ historical evidence | Code/workflow commit mới |
| MCP | DEFERRED/NOT IMPLEMENTED | OUT OF SCOPE R7 | Kế hoạch riêng |

## 11. Release decision rules

### R7 closure hợp lệ

```text
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R7
Phase 4 overall: PARTIAL theo verified scope
```

### R7 code change chỉ hợp lệ khi có trigger

```text
rename: requirement/repro
scale: SLO/query-plan bottleneck
cursor/cache: requirement/degradation
```

Nếu không có trigger, không thêm code; chỉ cập nhật closure/handoff documentation.

### BLOCKED

```text
MCP bị trộn vào commit R7 trái scope
modify/delete regression fail
stale/deleted target trả current
rename claim PASS từ filesystem test בלבד
 tests relation claim PASS từ FK בלבד
cache bỏ qua revision/authorization
secret trong diagnostic
report gọi toàn bộ Phase 4 PASS khi capability deferred
```

## 12. Thứ tự thực hiện R7

```text
1. Loại MCP khỏi scope, diff và acceptance R7.
2. Giữ Workstream A modify/delete ở PASS.
3. Xác định có trigger thật cho rename, tests relation hoặc scale hay không.
4. Nếu không có trigger, không sửa code; chốt closure/handoff.
5. Nếu có trigger, tạo plan riêng cho đúng capability.
6. Chạy regression khi có code thay đổi.
7. Chỉ chạy remote CI mới cho commit code/workflow mới.
8. Viết revision-7-rp.md với status tách biệt.
```

## 13. Kết luận

R6 đã xác nhận MCP chưa có convention, nhưng MCP không thuộc R7 theo yêu cầu hiện tại. R7 chỉ giữ và chốt evidence đã có:

```text
live graph modify/delete: PASS
rename graph publication: DEFERRED
tests relation semantics: DEFERRED
scale/cursor/cache: DEFERRED nếu chưa có trigger
MCP: kế hoạch riêng, OUT OF SCOPE R7
```

Không mở thêm code speculative. Deterministic ForgeRust Code Index/Code Graph vẫn là source of truth cho mọi workstream được mở sau này.
