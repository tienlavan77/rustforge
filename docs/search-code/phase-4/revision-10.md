# Giai đoạn 4 — Revision 10
## Hướng dẫn chỉnh sửa sau báo cáo Revision 9

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-9.md`, `revision-9-rp.md`, `revision-8-rp.md`, `tests-relation-schema-audit.md`.
>
> Phạm vi bắt buộc: **MCP không thuộc R10**. MCP có kế hoạch riêng của người dùng; không triển khai, review, sửa hoặc đưa MCP vào acceptance/release decision của R10.
>
> Kết luận R9: **Phase 4 Workstream A modify/delete PASS theo verified scope**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**; **scale/FULLTEXT/cursor/cache DEFERRED**; **R9 là final closure/handoff documentation theo scope hiện tại**.

## 1. Đánh giá Revision 9

### Đã đạt

R9 đã hoàn tất closure/handoff đúng phạm vi:

```text
không sửa Rust code
không thêm migration/dependency/workflow
không tạo remote CI claim mới cho docs-only revision
không mở capability deferred khi thiếu trigger
MCP được loại hoàn toàn khỏi scope
```

Verified Workstream A vẫn là:

```text
Live graph modify: PASS
Live graph delete: PASS
Watcher filesystem/index flow: PASS
CLI/HTTP parity: PASS
Candidate/publication/stale policy: PASS
```

Regression evidence gần nhất:

```text
worker_watcher: 4 passed
search_code: 10 passed
search_api: 4 passed
fmt/check/validation: PASS
migration isolated test: ignored theo contract
```

### Status cần giữ nguyên

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT: DEFERRED
Cursor/cache: DEFERRED
MCP: OUT OF SCOPE R10 — kế hoạch riêng của người dùng
```

Không chuyển Phase 4 overall thành `PASS` nếu report đang bao gồm các capability deferred.

## 2. Scope lock R10 — không xử lý MCP

R10 tuyệt đối không làm:

```text
không tạo/sửa src/mcp
không thêm MCP SDK/transport/dependency
không thêm MCP auth/schema/test
không review MCP plan/implementation như R10 acceptance
không đưa MCP vào deferred matrix của R10
không dùng MCP làm trigger cho rename/tests relation/semantic search
```

Trong report R10 chỉ ghi:

```text
MCP: OUT OF SCOPE R10 — kế hoạch riêng của người dùng.
```

Không lặp lại chi tiết MCP architecture hoặc ước lượng MCP trong R10.

## 3. Quyết định chính: R10 là closure cuối theo scope hiện tại

R9 đã xác nhận không có trigger mới. Vì vậy R10 mặc định là:

```text
release closure/handoff
không code revision
không migration
không dependency
không workflow change
không remote CI run mới nếu chỉ sửa docs
```

Không tạo thêm revision chỉ để lặp lại cùng evidence. R10 chỉ chuyển thành implementation revision khi người dùng cung cấp requirement/repro cụ thể cho một capability:

| Capability | Trigger cần có | Plan trước code |
|---|---|---|
| Rename graph | Requirement hoặc production repro | `plan-rename-graph.md` |
| Tests relation | Requirement test-to-source/navigation | `plan-tests-relation.md` |
| Scale/FULLTEXT | SLO + workload + query-plan bottleneck | `plan-scale.md` |
| Cursor/cache | Requirement hoặc bounded degradation | Contract/invalidation plan |
| MCP | Ngoài R10 | Kế hoạch riêng của người dùng |

## 4. P0 — Bảo toàn Workstream A

Không thay đổi modify/delete code đã PASS. Các invariant bắt buộc:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
checksum/version từ database/runtime evidence thật
stale/deleted target không trả như resolved/current
project/candidate isolation
CLI/HTTP domain parity
```

Nếu phát sinh code change ngoài documentation, phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu chỉ sửa R10 documentation, chỉ cần kiểm tra:

```bash
git diff --check
```

và giữ historical remote evidence trỏ đúng commit code gần nhất.

## 5. P1 — Rename graph tiếp tục DEFERRED

Evidence hiện tại chỉ đủ để ghi:

```text
filesystem rename/checksum flow: PASS
rename graph publication semantics: DEFERRED
```

Không claim rename graph PASS từ:

```text
old/new filesystem events
path rename
filename/symbol matching
FK/path snapshots
```

Nếu có requirement/repro mới, tạo `plan-rename-graph.md` trước khi code, với:

```text
old/new job semantics
atomic/eventual contract
old path hard-delete/stale/tombstone
new path checksum/index/graph version
publication ordering
retry/failure/recovery
search behavior during transition
CLI/HTTP parity
```

## 6. P1 — Tests relation tiếp tục DEFERRED

Schema audit chỉ xác minh:

```text
test_file_id -> code_index_files.id
source_file_id -> code_index_files.id
project_id scope
```

Chưa xác minh:

```text
resolution_status/reason
publication/index_version/graph_version
source/test checksum snapshots
stale/delete semantics
RelatedResult/API/CLI mapping
```

R10 không được:

```text
thêm tests vào SearchRequest/relation allowlist
thêm SQL related dựa trên FK đơn thuần
đưa test row vào graph current/publication
tạo checksum/version giả
dùng tên file/symbol để claim relation
đưa tests relation vào MCP/HTTP/CLI
```

Nếu requirement xuất hiện, tạo plan/migration/fixture riêng; không mở trong closure R10.

## 7. P1 — Scale/FULLTEXT/cursor/cache giữ deferred

Không thêm FULLTEXT/projection khi chưa có:

```text
representative workload
p50/p95/p99 measurements
EXPLAIN/query-plan bottleneck
bounded concurrency degradation
checksum/version invalidation design
```

Không thêm cursor/cache khi bounded top-N vẫn đáp ứng requirement. Nếu mở sau này, phải có:

```text
project/query/filter/order binding
index/graph/resolver version binding
authorization scope binding
revision-safe invalidation
stale/permission tests
```

## 8. Documentation deliverable R10

Tạo:

```text
docs/search-code/giai-doan-4/revision-10-rp.md
```

Report R10 cần ghi:

```text
R10 type: final closure/handoff documentation
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R10 — kế hoạch riêng
Remote CI: historical PASS theo commit d1c0beaa...; không có run mới nếu R10 chỉ sửa docs
```

Không ghi `Full Phase 4 PASS`. Dùng:

```text
Phase 4 Workstream A: PASS
Phase 4 overall: PARTIAL theo verified scope
```

## 9. Acceptance matrix R10

| Capability | R9 status | R10 decision | Reopen condition |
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
| MCP | OUT OF SCOPE R9 | OUT OF SCOPE R10 | Kế hoạch riêng của người dùng |

## 10. Release decision rules

### R10 closure PASS theo verified scope

```text
Phase 4 Workstream A modify/delete: PASS
```

### R10 overall status

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R10
Phase 4 overall: PARTIAL theo verified scope
```

### BLOCKED

```text
MCP bị trộn vào R10 trái scope
modify/delete regression fail
rename claim PASS từ filesystem evidence בלבד
tests relation claim PASS từ FK בלבד
FULLTEXT/cache/cursor thêm không có trigger/evidence
stale/deleted target trả current
secret trong diagnostic
report claim Full Phase 4 PASS
```

## 11. Thứ tự thực hiện R10

```text
1. Giữ MCP ngoài toàn bộ scope R10.
2. Không sửa Workstream A đã PASS.
3. Xác nhận không có requirement/repro mới cho rename/tests relation/scale/cursor/cache.
4. Nếu không có trigger, tạo final closure/handoff report.
5. Chạy git diff --check và kiểm tra documentation consistency.
6. Không tạo remote CI run mới cho docs-only R10.
7. Nếu có code ngoài ý muốn, tách/loại trước khi commit.
8. Viết revision-10-rp.md và chốt status tách biệt.
```

## 12. Kết luận

R9 đã hoàn tất closure/handoff theo verified scope. R10 nên là điểm chốt cuối của Phase 4 hiện tại, không mở thêm feature:

```text
live graph modify/delete: PASS
rename graph publication: DEFERRED
tests relation semantics: DEFERRED
scale/FULLTEXT/cursor/cache: DEFERRED
MCP: kế hoạch riêng, OUT OF SCOPE R10
```

Sau R10, chỉ mở revision/workstream mới khi có product requirement, production reproduction hoặc evidence kỹ thuật tương ứng. ForgeRust deterministic Code Index/Code Graph tiếp tục là source of truth cho mọi thay đổi trong tương lai.
