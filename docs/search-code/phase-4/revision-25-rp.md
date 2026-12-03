# Giai đoạn 4 Revision 25 — Tests Relation Mutation Report

Ngày: 2026-12-03

## Đã triển khai

- Thêm bounded production worker drain helper dùng `process_once` và `process_reconciliation_once` thật.
- Thêm mutation fixture cho test endpoint qua FileService và production `replace_file` path.
- Giữ snapshot checksum hai phía và current/stale guards.
- Không direct INSERT/UPDATE relation trong mutation test.
- Không thêm MCP.

## Runtime result

Mutation fixture test hiện vẫn `ignored` vì FileService/worker-managed fixture lifecycle trả `FileNotFound` trước khi mutation assertion chạy. Không dùng lỗi này để claim mutation PASS.

Production initial relation creation và relation fixture semantics tiếp tục PASS theo R24/R21; mutation runtime cần fixture root/worker lifecycle ổn định trước khi bật.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
```

Mutation test:

```text
production_worker_updates_tests_relation_after_test_modify: ignored
reason: mutation fixture requires worker-managed source/test file lifecycle
```

## Acceptance matrix

| Capability | R25 status | Evidence |
|---|---|---|
| Initial production relation creation | PASS | R24 production worker entrypoint |
| Current/stale/delete fixture semantics | PASS | R13–R21 search tests |
| Bounded production drain helper | PASS implementation | Uses process_once/reconciliation |
| Modify test relation mutation | DEFERRED | Fixture FileNotFound before mutation stage |
| Modify source relation mutation | DEFERRED | Downstream of modify fixture |
| Delete test/source relation mutation | DEFERRED | Downstream of modify fixture |
| Idempotency | PASS boundary | R21 production relation test |
| Subprocess watcher relation mutation | DEFERRED/BLOCKED | Separate from in-process path |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R25 | Explicit scope lock |

## Release decision

`Initial relation creation`: **PASS**.

`Mutation production worker path`: **DEFERRED** vì fixture lifecycle chưa tạo được worker-managed mutation file ổn định.

`Subprocess watcher mutation`: **DEFERRED/BLOCKED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
