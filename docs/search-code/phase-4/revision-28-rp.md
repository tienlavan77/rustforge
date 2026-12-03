# Giai đoạn 4 Revision 28 — Baseline Worker Relation Report

Ngày: 2026-12-03

## Đã triển khai

- Giữ production API baseline R24/R21.
- Giữ worker-managed mutation fixture lifecycle và FileService write/read assertions.
- Bật lại `production_worker_updates_tests_relation_after_test_modify` sau khi fixture có source/test write/read hợp lệ.
- Không direct relation SQL và không thêm MCP.

## Runtime result

Production modify-test relation test hiện PASS trong in-process production path:

```text
initial source/test relation current
FileService write test bytes mới với expected checksum
read-back checksum mới
replace_file production path
relation test snapshot mới
source snapshot giữ nguyên
```

Subprocess watcher relation test vẫn ignored riêng:

```text
live_worker_invalidates_tests_relation_after_endpoint_modify
reason: worker job completes but code_index_tests row is absent; production relation insert stage remains blocked
```

R28 đã đóng baseline/mutation in-process vertical slice; chưa claim subprocess watcher relation wiring.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher --no-fail-fast: 6 passed, 1 ignored
cargo test --test search_code --no-fail-fast: 16 passed
```

## Acceptance matrix

| Capability | R28 status | Evidence |
|---|---|---|
| Fixture root/write/read | PASS | FileService assertions |
| Initial production relation | PASS | Production worker entrypoint |
| In-process modify test relation | PASS | `production_worker_updates_tests_relation_after_test_modify` |
| Test checksum snapshot update | PASS | Old/new snapshot assertion |
| Source snapshot preservation | PASS | Source checksum unchanged |
| In-process modify source | DEFERRED | Next vertical slice |
| In-process delete test/source | DEFERRED | Next vertical slice |
| Subprocess watcher mutation | DEFERRED/BLOCKED | Dedicated live test remains ignored |
| Existing graph modify/delete | PASS | Worker regression |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R28 | Explicit scope lock |

## Release decision

`Initial relation baseline`: **PASS**.

`In-process modify-test mutation`: **PASS**.

`Modify-source/delete mutation`: **DEFERRED**.

`Subprocess watcher relation mutation`: **DEFERRED/BLOCKED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
