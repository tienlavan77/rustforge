# Giai đoạn 4 Revision 24 — Worker Production Entrypoint Report

Ngày: 2026-12-02

## Quyết định phương án

R24 sử dụng **Phương án B — production worker entrypoint in-process**. Subprocess stderr/tracing chưa đủ reliable để truyền `parsed_tests_count` về integration test, nên acceptance gọi đúng `forgerust::worker::index_worker::process_once` production path, không copy logic và không direct INSERT relation.

Scope này chứng minh production worker indexing path; subprocess watcher wiring vẫn được tách riêng.

## Đã triển khai

- Thêm test `production_worker_entrypoint_creates_tests_relation`:
  - tạo project/root qua FileService;
  - ghi source/test fixture qua FileService;
  - enqueue production `rebuild` jobs;
  - gọi `index_worker::process_once` production entrypoint;
  - assert `code_index_tests` row resolved, source ID và target hint.
- Giữ parser target hint và production `replace_file` transaction.
- Không thêm MCP.

## Acceptance evidence

```text
production worker entrypoint: PASS
source/test jobs: production queue claim/process
parsed test target: #[forgerust_test = "src/auth.rs"]
relation row: created by replace_file production path
resolution_status: resolved
source_file_id: present
target_path_hint: src/auth.rs
```

Live OS subprocess test vẫn chưa chứng minh relation row; test downstream giữ `ignored`. Đây là khác biệt scope có chủ đích:

```text
production worker path: PASS
subprocess watcher relation wiring: DEFERRED/BLOCKED
```

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher --no-fail-fast: 5 passed, 1 ignored
cargo test --test search_code --no-fail-fast: 16 passed
```

## Acceptance matrix

| Capability | R24 status | Evidence |
|---|---|---|
| Production worker entrypoint | PASS | In-process `process_once` production test |
| Parsed test candidate reaches index path | PASS | Target hint fixture |
| `code_index_tests` row created by worker path | PASS | No direct relation INSERT |
| Source/test relation resolved | PASS | source_file_id + status resolved |
| Idempotent production boundary | PASS | R21 production test |
| Subprocess OS worker relation wiring | DEFERRED/BLOCKED | stderr observer not reliable; existing live test ignored |
| Publication/search live relation | PARTIAL | Production row PASS; subprocess/publication chain not fully asserted |
| Existing live graph modify/delete | PASS | Active watcher tests |
| Mutation tests relation | DEFERRED | R25 scope |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R24 | Explicit scope lock |

## Release decision

`Production worker indexing path`: **PASS**.

`Initial tests relation creation via production worker`: **PASS**.

`Subprocess watcher relation wiring`: **DEFERRED/BLOCKED**.

`Live tests-relation mutation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
