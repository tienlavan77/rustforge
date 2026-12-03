# Giai đoạn 4 Revision 27 — Modify-Test Mutation Report

Ngày: 2026-12-03

## Đã triển khai

- Giữ initial relation baseline qua production `replace_file`/worker entrypoint.
- Giữ bounded production worker drain helper và FileService mutation boundary.
- Bổ sung/check lại stage lifecycle cho mutation fixture.
- Không direct relation SQL và không thêm MCP.

## Runtime result

Modify-test mutation acceptance chưa chạy tới mutation assertion ổn định. Hai live mutation tests vẫn được phân loại riêng:

```text
live_worker_invalidates_tests_relation_after_endpoint_modify: ignored
reason: worker job completes but code_index_tests row is absent; production relation insert stage remains blocked

production_worker_updates_tests_relation_after_test_modify: ignored
reason: mutation fixture requires worker-managed source/test file lifecycle
```

Current production boundary tests vẫn PASS; mutation fixture chưa đủ baseline relation row do worker lifecycle.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 16 passed
cargo test --test worker_watcher --no-fail-fast: 5 passed, 2 ignored
```

## Acceptance matrix

| Capability | R27 status | Evidence |
|---|---|---|
| Initial production relation | PASS | Production worker entrypoint |
| Current/stale/delete fixture semantics | PASS | Search relation tests |
| Modify test mutation | DEFERRED | Baseline worker relation row chưa ổn định |
| Modify source mutation | DEFERRED | Downstream Case A |
| Delete test/source mutation | DEFERRED | Downstream Case A |
| In-process worker drain helper | PASS implementation | Uses production process/reconcile |
| Subprocess watcher mutation | DEFERRED/BLOCKED | Separate observer scope |
| Existing live graph modify/delete | PASS | Active worker tests |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R27 | Explicit scope lock |

## Release decision

`Initial relation`: **PASS**.

`Modify-test relation mutation`: **DEFERRED**.

`Modify-source/delete relation mutation`: **DEFERRED**.

`Subprocess watcher mutation`: **DEFERRED/BLOCKED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
