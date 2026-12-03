# Giai đoạn 4 Revision 12 — Tests Relation Semantics Report

Ngày: 2026-12-02

## Đã triển khai

- Thêm migration `20261202000100_add_tests_relation_evidence` với rollback:
  - `resolution_status`;
  - `resolution_reason`;
  - `test_sha256_snapshot`;
  - `source_sha256_snapshot`;
  - `index_version`;
  - `graph_version`.
- Cập nhật production index insert cho `code_index_tests`:
  - giữ direction `test_file_id -> source_file_id`;
  - bind `project_id`;
  - snapshot checksum của test/source;
  - ghi index version.
- Mở relation filter `tests` trong SearchRequest validation và SearchRepository.
- Mapping `tests` trả test file khi search source file, giữ domain `RelatedResult` hiện có.
- Exact tests relation yêu cầu:
  - cùng project;
  - publication metadata ready/current;
  - index version khớp;
  - test/source checksum snapshot khớp file rows.
- Không đưa `tests` vào default relation expansion; chỉ truy vấn khi `relation=tests` rõ ràng.
- Thêm production database fixture test kiểm tra direction, project scope, checksum, index version và graph version.
- Không tạo MCP code/dependency/test.

## Test evidence

Fixture `tests_relation_returns_authoritative_direction_and_scope` tạo rows thật trong `code_index_files` và `code_index_tests`, sau đó gọi `CodeSearchTool` với `relation=tests`.

Assertions PASS:

```text
source file: src/auth.rs
related test file: tests/auth.rs
direction: test_file_id -> source_file_id
resolution_status: resolved
test/source checksum snapshot: current
index_version: current
graph_version: published
project_id scope: bound
```

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 11 passed
cargo test --test search_api --no-fail-fast: 4 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed
./scripts/validate-search-phase3.sh: PASS
```

Full suite không có failure; migration isolated test tiếp tục `ignored` theo contract.

## Acceptance matrix

| Capability | R12 status | Evidence |
|---|---|---|
| Tests relation schema contract | PASS | Migration + rollback |
| Direction test → source | PASS | Production row fixture |
| Project isolation | PASS | Query binds project_id |
| Current checksum guard | PASS | Snapshot equals current file rows |
| Index/publication guard | PASS | Metadata ready/current + version match |
| RelatedResult mapping | PASS | `relation=tests` returns test path/evidence |
| CLI/HTTP domain foundation | PASS shared domain | Same SearchRequest/SearchResponse path; dedicated HTTP tests remain existing regression |
| Stale/delete semantics | PARTIAL | Current guard implemented; dedicated mutation tests remain next hardening |
| Live graph modify/delete | PASS | Existing worker E2E |
| Rename graph publication | DEFERRED | No requirement/atomic contract |
| MCP | OUT OF SCOPE R12 | Explicit scope lock |

## Release decision

`Tests relation semantics`: **PASS theo verified scope** cho current published relation với checksum/version guards.

`Live graph modify/delete`: **PASS**.

`Rename graph publication`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R12**.

`Phase 4 overall`: **PARTIAL theo verified scope**; tests relation current đã mở, nhưng dedicated stale/delete relation mutation hardening và các capability khác vẫn chưa đóng.
