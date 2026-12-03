# Giai đoạn 4 Revision 15 — Test Relation Production Lifecycle Report

Ngày: 2026-12-02

## Đã triển khai

- Audit parser Rust và bổ sung authoritative test target hint từ attribute:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

- Parser tạo `TestCandidate.target_hint` từ attribute thật; không dùng basename/symbol matching.
- Giữ production index insert direction `test_file_id -> source_file_id`, checksum snapshots, index version và project scope.
- Giữ invalidation endpoint khi re-index/remove file.
- Thêm live worker vertical slice harness để kiểm tra initial relation creation và mutation propagation; harness không được bỏ ignore khi production lifecycle chưa tạo row.
- Không thêm MCP.

## Root cause còn lại

Live worker test đã chạy source/test indexing nhưng không tự sinh `code_index_tests` relation trong thời gian polling. Điều này cho thấy production lifecycle còn gap ở một trong các stage:

```text
parser TestCandidate -> resolver target_hint -> worker index ordering -> code_index_tests insert
```

Relation row không được tạo trực tiếp trong live test để ép PASS. Test vẫn `ignored` với lý do rõ ràng.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed, 1 ignored
```

Ignored test:

```text
live_worker_invalidates_tests_relation_after_endpoint_modify
reason: worker tests-relation snapshot propagation needs dedicated production relation creation lifecycle
```

## Acceptance matrix

| Capability | R15 status | Evidence |
|---|---|---|
| Parser authoritative test hint | PASS implementation | `#[forgerust_test = "src/auth.rs"]` parsing |
| Current/stale/delete fixture semantics | PASS | 14 search tests |
| Production relation insert path | PARTIAL | Insert contract exists, live worker row not observed |
| Worker initial relation creation | DEFERRED | Live harness remains ignored |
| Worker test/source mutation propagation | DEFERRED | Depends on initial lifecycle |
| Endpoint invalidation helper | PASS implementation | Re-index/remove transaction path |
| Existing live graph modify/delete | PASS | Existing worker tests |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R15 | Explicit scope lock |

## Release decision

`Parser target-hint support`: **PASS implementation**.

`Tests relation current/stale/delete fixture semantics`: **PASS**.

`Worker initial tests relation creation`: **DEFERRED** vì live production row chưa được tạo.

`Live worker tests-relation mutation propagation`: **DEFERRED** theo dependency initial lifecycle.

`Phase 4 overall`: **PARTIAL theo verified scope**.
