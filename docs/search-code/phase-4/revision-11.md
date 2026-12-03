# Giai đoạn 4 — Revision 11
## Hướng dẫn chỉnh sửa sau báo cáo Revision 10

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-10.md`, `revision-10-rp.md`, `revision-9-rp.md`, `tests-relation-schema-audit.md`.
>
> Phạm vi bắt buộc: **MCP không thuộc R11**. MCP có kế hoạch riêng của người dùng; không triển khai, review, sửa hoặc đưa MCP vào acceptance/release decision của R11.
>
> Kết luận R10: **Final closure/handoff documentation**; **Phase 4 Workstream A modify/delete PASS theo verified scope**; **rename graph publication DEFERRED**; **tests relation semantics DEFERRED**; **scale/FULLTEXT/cursor/cache DEFERRED**; **MCP OUT OF SCOPE**.

## 1. Đánh giá Revision 10

### Đã đạt

R10 đã chốt đúng release boundary:

```text
không sửa Rust code
không thêm migration/dependency/workflow
không tạo remote CI run mới cho docs-only revision
không mở capability deferred thiếu trigger
MCP được loại khỏi scope
```

Verified Workstream A:

```text
Live graph modify: PASS
Live graph delete: PASS
Watcher filesystem/index flow: PASS
CLI/HTTP parity: PASS
Candidate/publication/stale policy: PASS
```

Historical remote evidence vẫn hợp lệ cho commit code gần nhất:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
```

### Các status phải giữ nguyên

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT: DEFERRED
Cursor/cache: DEFERRED
MCP: OUT OF SCOPE R11 — kế hoạch riêng của người dùng
```

## 2. Scope lock R11 — không xử lý MCP

R11 tuyệt đối không làm:

```text
không tạo/sửa src/mcp
không thêm MCP SDK/transport/dependency
không thêm MCP schema/auth/test
không review mcp-code-search.md như R11 acceptance
không đưa MCP vào deferred matrix R11
không dùng MCP làm trigger cho rename/tests relation/semantic search
```

Report R11 chỉ ghi một dòng:

```text
MCP: OUT OF SCOPE R11 — kế hoạch riêng của người dùng.
```

Không lặp lại architecture, effort hoặc implementation plan MCP.

## 3. Quyết định chính: không cần thêm revision nếu chưa có trigger

R10 đã là final closure theo scope hiện tại. Do đó R11 mặc định không phải code revision:

```text
R11 = closure/handoff maintenance
không Rust code
không migration
không dependency
không workflow change
không remote run mới nếu chỉ sửa docs
```

Chỉ mở code khi người dùng cung cấp trigger cụ thể:

| Capability | Trigger | Deliverable trước code |
|---|---|---|
| Rename graph | Requirement hoặc production repro | `plan-rename-graph.md` |
| Tests relation | Requirement test-to-source/navigation | `plan-tests-relation.md` |
| Scale/FULLTEXT | SLO + representative workload + query-plan bottleneck | `plan-scale.md` |
| Cursor/cache | Requirement hoặc bounded degradation | Contract/invalidation plan |
| MCP | Ngoài R11 | Kế hoạch riêng của người dùng |

Nếu không có trigger, không tạo code hoặc test mới chỉ để kéo dài revision chain.

## 4. P0 — Bảo toàn Workstream A

Không sửa modify/delete code đã PASS. Invariants phải giữ:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
checksum/version lấy từ row/runtime thật
stale/deleted target không trả như resolved/current
project/candidate isolation
CLI/HTTP domain parity
```

Nếu có code change ngoài tài liệu, chạy đầy đủ:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu R11 chỉ thay đổi documentation, chạy:

```bash
git diff --check
```

Không gọi historical remote run là run mới.

## 5. P1 — Rename graph tiếp tục DEFERRED

Evidence hiện tại chỉ chứng minh:

```text
filesystem rename/checksum flow: PASS
rename graph publication: DEFERRED
```

Không claim PASS từ filesystem event, path rename, FK, name matching hoặc snapshot không có publication guard.

Nếu có trigger, tạo `plan-rename-graph.md` trước code và xác định:

```text
old/new job semantics
atomic/eventual contract
old path stale/tombstone/hard-delete
new path checksum/index/graph version
publication ordering
retry/failure/recovery
search transition behavior
CLI/HTTP parity
```

## 6. P1 — Tests relation tiếp tục DEFERRED

Schema audit hiện chỉ có evidence:

```text
test_file_id -> code_index_files.id
source_file_id -> code_index_files.id
project_id scope
```

Chưa có:

```text
resolution_status/reason
publication/index_version/graph_version
source/test checksum snapshot
stale/delete semantics
RelatedResult/API/CLI mapping
```

R11 không được thêm tests relation vào search, graph hoặc API. Không tạo row/version/checksum giả và không dùng filename/symbol matching.

Nếu product requirement xuất hiện, tạo plan/migration/fixture riêng trước implementation. Không coi FK audit là semantic PASS.

## 7. P1 — Scale/FULLTEXT/cursor/cache tiếp tục DEFERRED

Không thêm FULLTEXT/projection khi chưa có workload đại diện, p50/p95/p99, query-plan bottleneck và invalidation design.

Không thêm cursor/cache khi bounded top-N vẫn đáp ứng requirement. Nếu mở lại, cần bind project/query/filter/order/version/authorization và test revision-safe invalidation.

## 8. Documentation deliverable R11

Tạo:

```text
docs/search-code/giai-doan-4/revision-11-rp.md
```

Report phải ghi:

```text
R11 type: closure/handoff maintenance
Workstream A modify/delete: PASS theo verified scope
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R11 — kế hoạch riêng
Remote CI: historical PASS theo commit d1c0beaa...; không có run mới nếu R11 chỉ sửa docs
```

Không ghi `Full Phase 4 PASS`. Dùng:

```text
Phase 4 Workstream A: PASS
Phase 4 overall: PARTIAL theo verified scope
```

## 9. Acceptance matrix R11

| Capability | R10 status | R11 decision | Reopen condition |
|---|---|---|---|
| Live graph modify | PASS | Giữ PASS | Regression fail |
| Live graph delete | PASS | Giữ PASS | Regression fail |
| Rename graph publication | DEFERRED | Giữ DEFERRED | Requirement/repro + plan |
| Tests relation direction | PASS audit | Giữ PASS audit | Schema change |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative contract |
| Scale/FULLTEXT | DEFERRED | Giữ DEFERRED | SLO/load/query-plan |
| Cursor/cache | DEFERRED | Giữ DEFERRED | Requirement/degradation |
| CLI/HTTP parity | PASS | Giữ PASS | Regression |
| Remote CI code SHA | PASS historical | Giữ historical evidence | Code/workflow commit mới |
| MCP | OUT OF SCOPE R10 | OUT OF SCOPE R11 | Kế hoạch riêng của người dùng |

## 10. Release decision rules

### R11 closure hợp lệ

```text
Phase 4 Workstream A modify/delete: PASS theo verified scope
```

### R11 overall status

```text
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Scale/FULLTEXT/cursor/cache: DEFERRED
MCP: OUT OF SCOPE R11
Phase 4 overall: PARTIAL theo verified scope
```

### BLOCKED

```text
MCP bị trộn vào R11 trái scope
modify/delete regression fail
rename claim PASS từ filesystem evidence בלבד
tests relation claim PASS từ FK בלבד
FULLTEXT/cache/cursor thêm không có trigger/evidence
stale/deleted target trả current
secret trong diagnostic
report claim Full Phase 4 PASS
```

## 11. Thứ tự thực hiện R11

```text
1. Giữ MCP ngoài toàn bộ scope R11.
2. Không sửa Workstream A đã PASS.
3. Xác nhận không có trigger/repro mới cho rename/tests relation/scale/cursor/cache.
4. Nếu không có trigger, tạo closure/handoff maintenance report.
5. Chạy git diff --check và kiểm tra documentation consistency.
6. Không tạo remote CI run mới cho docs-only R11.
7. Nếu có code ngoài ý muốn, tách/loại trước khi commit.
8. Viết revision-11-rp.md với status tách biệt.
```

## 12. Kết luận

R10 đã chốt final closure theo verified scope. R11 chỉ nên duy trì handoff, không thêm feature:

```text
live graph modify/delete: PASS
rename graph publication: DEFERRED
tests relation semantics: DEFERRED
scale/FULLTEXT/cursor/cache: DEFERRED
MCP: kế hoạch riêng, OUT OF SCOPE R11
```

Chỉ mở revision/workstream mới khi có product requirement, production reproduction hoặc evidence kỹ thuật tương ứng. ForgeRust deterministic Code Index/Code Graph tiếp tục là source of truth cho các thay đổi tương lai.
