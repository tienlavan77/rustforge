# Giai đoạn 4 — Revision 9
## Hướng dẫn chỉnh sửa sau báo cáo Revision 8

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-8.md`, `revision-8-rp.md`, `revision-7-rp.md`, `tests-relation-schema-audit.md`.
>
> Phạm vi bắt buộc: **MCP không thuộc R9**. Người dùng có kế hoạch riêng cho MCP; không triển khai, review hoặc đưa MCP vào acceptance của R9.
>
> Kết luận R8: **Workstream A live modify/delete PASS theo verified scope**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**; **scale/FULLTEXT/cursor/cache DEFERRED**; **R8 chỉ là closure/handoff documentation**.

## 1. Đánh giá Revision 8

### Đã đạt

R8 đã đóng đúng dạng closure/handoff:

```text
không thêm Rust code
không thêm MCP code/dependency/test
không claim remote run mới cho documentation-only revision
không mở rename/tests relation/scale/cursor/cache khi thiếu trigger
```

Regression evidence vẫn giữ:

```text
worker_watcher: 4 passed
search_code: 10 passed
search_api: 4 passed
fmt/check/validation: PASS
migration isolated test: ignored theo contract
```

Workstream A được giữ đúng:

```text
Live graph modify: PASS
Live graph delete: PASS
```

### Status không được thay đổi trong R9

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT: DEFERRED
Cursor/cache: DEFERRED
MCP: OUT OF SCOPE R9 — kế hoạch riêng của người dùng
```

Không gọi `Phase 4 overall` là PASS khi các capability trên chưa có evidence.

## 2. Scope lock R9 — MCP hoàn toàn ngoài phạm vi

R9 không được:

```text
tạo/sửa src/mcp
thêm MCP SDK/transport/dependency
thêm MCP schema/auth/test
review mcp-code-search.md như implementation acceptance
đưa MCP vào acceptance matrix/deferred matrix R9
dùng MCP làm trigger cho tests relation, semantic search hoặc graph rename
```

Report R9 chỉ cần ghi:

```text
MCP: OUT OF SCOPE R9 — kế hoạch riêng của người dùng.
```

Không lặp lại chi tiết architecture MCP trong R9.

## 3. Quyết định chính: không tạo R9 code revision nếu chưa có trigger

R8 đã xác nhận không có trigger product/repro cho các capability còn lại. Vì vậy mặc định:

```text
R9 = release closure/handoff report
R9 không sửa Rust code
R9 không thêm migration
R9 không thêm dependency
R9 không tạo remote CI claim mới
```

Chỉ chuyển R9 thành code revision khi có trigger cụ thể:

| Capability | Trigger | Deliverable bắt buộc trước code |
|---|---|---|
| Rename graph | Requirement/repro sau rename | `plan-rename-graph.md` |
| Tests relation | Requirement test-to-source/navigation | `plan-tests-relation.md` |
| Scale/FULLTEXT | SLO + representative load + query-plan bottleneck | `plan-scale.md` |
| Cursor/cache | Requirement hoặc top-N degradation | Contract/invalidation plan |
| MCP | Ngoài R9 | Kế hoạch riêng của người dùng |

Nếu không có trigger, không viết code để tạo thêm acceptance surface.

## 4. P0 — Bảo toàn Workstream A

Không sửa modify/delete code đã PASS. Nếu repository có thay đổi code ngoài ý muốn, phải review và tách ra trước khi closure.

Invariant bắt buộc:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
checksum/version từ row/runtime thật
stale/deleted target không trả như resolved/current
project/candidate isolation
CLI/HTTP parity
```

Nếu có code change ngoài documentation, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu chỉ sửa documentation, không cần tạo run remote mới; chỉ tham chiếu historical remote evidence đúng SHA.

## 5. P1 — Rename graph vẫn DEFERRED

Evidence hiện có chỉ chứng minh:

```text
filesystem rename/checksum flow: PASS
atomic/eventual graph rename publication: chưa verified
```

Không mở Case C trong R9 nếu thiếu requirement/repro. Không đổi status bằng:

```text
old/new notify event
filesystem path rename
FK/path/name matching
```

Nếu có trigger, phải viết `plan-rename-graph.md` trước, xác định:

```text
old/new job semantics
atomic/eventual behavior
old path stale/tombstone/hard-delete
new path checksum/index version
publication ordering
retry/failure/recovery
search during transition
CLI/HTTP parity
```

## 6. P1 — Tests relation vẫn DEFERRED

Schema audit chỉ chứng minh:

```text
test_file_id -> code_index_files.id
source_file_id -> code_index_files.id
project_id scope
```

Chưa có:

```text
resolution/publication/version contract
source/test checksum evidence
stale/delete semantics
RelatedResult/API/CLI response mapping
```

R9 không được:

```text
thêm tests vào SearchRequest hoặc relation allowlist
thêm SQL related dựa trên FK
đưa test edge vào graph current/publication
tạo checksum/version giả
dùng tên file/symbol để claim relation
đưa tests relation vào MCP/HTTP/CLI
```

Nếu product yêu cầu, tạo `plan-tests-relation.md` và migration/fixture proposal riêng. Không implement trong closure R9.

## 7. P1 — Scale/FULLTEXT/cursor/cache vẫn deferred

Không thêm FULLTEXT/projection nếu chưa có:

```text
representative workload
p50/p95/p99 evidence
EXPLAIN/query-plan bottleneck
bounded concurrency evidence
checksum/version invalidation design
```

Không thêm cursor/cache nếu bounded top-N vẫn đáp ứng product requirement. Nếu mở sau này, cursor/cache phải bind project/query/filter/order/version/authorization và có invalidation tests.

## 8. Documentation deliverable R9

Tạo:

```text
docs/search-code/giai-doan-4/revision-9-rp.md
```

Report R9 phải ghi rõ:

```text
R9 type: closure/handoff documentation
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R9 — kế hoạch riêng
Remote CI: historical PASS theo commit code gần nhất; không có run mới nếu R9 chỉ sửa docs
```

Không gọi:

```text
Full Phase 4 PASS
```

Có thể gọi:

```text
Phase 4 Workstream A: PASS
Phase 4 overall: PARTIAL theo verified scope
```

## 9. Acceptance matrix R9

| Capability | R8 status | R9 decision | Reopen condition |
|---|---|---|---|
| Live graph modify | PASS | Giữ PASS | Regression fail |
| Live graph delete | PASS | Giữ PASS | Regression fail |
| Rename graph publication | DEFERRED | Giữ DEFERRED | Requirement/repro + plan |
| Tests relation direction | PASS audit | Giữ PASS audit | Schema change |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative contract |
| Scale/FULLTEXT | DEFERRED | Giữ DEFERRED | SLO/load/query-plan |
| Cursor/cache | DEFERRED | Giữ DEFERRED | Requirement/degradation |
| CLI/HTTP parity | PASS | Giữ PASS | Regression |
| Remote CI R4 SHA | PASS historical | Giữ historical evidence | Code/workflow commit mới |
| MCP | OUT OF SCOPE R8 | OUT OF SCOPE R9 | Kế hoạch riêng của người dùng |

## 10. Release decision rules

### R9 closure PASS theo verified scope

```text
Workstream A modify/delete: PASS
```

### R9 overall status

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R9
Phase 4 overall: PARTIAL theo verified scope
```

### BLOCKED

```text
MCP bị trộn vào R9 trái scope
modify/delete regression fail
rename claim PASS từ filesystem evidence בלבד
tests relation claim PASS từ FK בלבד
FULLTEXT/cache/cursor thêm không có trigger/evidence
stale/deleted target trả current
secret trong diagnostic
report claim Full Phase 4 PASS
```

## 11. Thứ tự thực hiện R9

```text
1. Giữ MCP ngoài toàn bộ scope R9.
2. Không sửa Workstream A đã PASS.
3. Xác nhận không có trigger mới cho rename/tests relation/scale/cursor/cache.
4. Nếu không có trigger, tạo closure/handoff report בלבד.
5. Chạy git diff --check và kiểm tra documentation consistency.
6. Không tạo remote CI run mới cho docs-only R9.
7. Nếu có code ngoài ý muốn, tách/loại trước khi commit.
8. Viết revision-9-rp.md với status tách biệt.
```

## 12. Kết luận

R8 đã đóng hợp lệ phần documentation/handoff. R9 nên là vòng closure cuối cho scope hiện tại, không phải vòng thêm feature:

```text
live graph modify/delete: PASS
rename graph publication: DEFERRED
tests relation semantics: DEFERRED
scale/FULLTEXT/cursor/cache: DEFERRED
MCP: kế hoạch riêng, OUT OF SCOPE R9
```

Không cần kéo dài Phase 4 bằng các revision lặp lại nếu không có requirement hoặc evidence mới. ForgeRust deterministic Code Index/Code Graph vẫn là source of truth cho mọi workstream được mở trong tương lai.
