# Giai đoạn 4 Revision 14 — Live Tests Relation Mutation Report

Ngày: 2026-12-02

## Đã triển khai

- Thêm production invalidation helper trong `index_repository`:
  - khi file endpoint được re-index, quan hệ `code_index_tests` cùng project bị đánh dấu `stale` với reason `endpoint_file_changed`;
  - khi file endpoint bị remove, quan hệ cũng bị invalidated trước hard-delete projection;
  - mọi query bind `project_id` và `file_id`.
- Giữ current search guard hai phía checksum/index/publication từ R13.
- Thêm live worker harness cho test relation endpoint mutation. Harness đã chạy tới stage worker mutation nhưng relation row fixture được tạo sau initial worker indexing, nên không có production relation lifecycle để worker cập nhật; test được đánh dấu `ignored` với lý do cụ thể, không claim PASS giả.
- Không thêm MCP.

## Test evidence

Current/stale/delete fixture tests tiếp tục PASS:

```text
14 search_code tests passed
stale test checksum bị loại
stale source checksum bị loại
delete test/source endpoint bị loại khỏi exact result
```

Worker regression:

```text
4 active worker watcher tests passed
1 live tests-relation mutation test ignored
```

Ignore reason:

```text
worker tests-relation snapshot propagation needs dedicated production relation creation lifecycle
```

Đây là evidence rằng worker hiện chưa tự tạo relation `code_index_tests` từ test fixture sau startup; không gọi fixture DB trực tiếp là live propagation PASS.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed, 1 ignored
./scripts/validate-search-phase3.sh: PASS
```

Full validation không có failure; ignored test được ghi rõ và không tính là PASS capability.

## Acceptance matrix

| Capability | R14 status | Evidence |
|---|---|---|
| Tests relation current semantics | PASS | R12/R13 fixtures |
| Stale test/source checksum filtering | PASS | R13 tests |
| Delete test/source filtering | PASS | R13 tests |
| Production invalidation helper | PASS implementation | Re-index/remove endpoint invalidation |
| Live worker test-relation modify propagation | PARTIAL/DEFERRED | Dedicated E2E ignored: relation lifecycle chưa được worker tạo/update |
| Live worker existing graph modify/delete | PASS | 4 active worker watcher tests |
| CLI/HTTP shared domain path | PASS | Existing parity/API tests |
| Rename graph publication | DEFERRED | No requirement/atomic contract |
| MCP | OUT OF SCOPE R14 | Explicit scope lock |

## Release decision

`Tests relation current/stale/delete semantics`: **PASS theo verified fixture scope**.

`Production invalidation path`: **PASS implementation**.

`Live worker tests-relation mutation propagation`: **PARTIAL/DEFERRED** vì worker hiện chưa có lifecycle tạo relation từ test fixture để E2E modify/delete assertion chạy thành công.

`Live graph modify/delete existing relations`: **PASS**.

`Rename graph publication`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R14**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
