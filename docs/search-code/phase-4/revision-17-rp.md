# Giai đoạn 4 Revision 17 — Runtime Diagnostics and Relation Identity Report

Ngày: 2026-12-02

## Đã triển khai

- Thêm unique logical identity migration cho `code_index_tests`:

```text
(project_id, test_file_id, test_name, target_path_hint)
```

- Giữ pending evidence project/path scoped và source nullable.
- Resolved upsert dùng cùng target hint, source endpoint và idempotent update.
- Database runtime xác nhận migration `20261202000300` đã apply và unique index tồn tại.
- Search fixture regression giữ current/stale/delete guards.
- Không thêm MCP.

## Runtime diagnosis

Database hiện có schema:

```text
code_index_tests.source_file_id: nullable
code_index_tests.target_path_hint: present
uq_code_index_tests_identity: present
```

Các fixture search chạy lại thành công:

```text
search_code: 14 passed
```

Live worker relation harness vẫn chưa chứng minh initial relation row được tạo bởi worker trong thời gian polling; test tiếp tục `ignored` để tránh claim giả. Đây là blocker còn lại ở worker job/parser/relation lifecycle, không phải idempotency schema nữa.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
```

## Acceptance matrix

| Capability | R17 status | Evidence |
|---|---|---|
| Migration runtime/schema | PASS | Migration applied + unique index inspected |
| Logical relation identity | PASS implementation | Unique project/test/name/target hint |
| Idempotent resolved upsert | PASS implementation | Upsert uses stable target hint |
| Pending evidence persistence | PASS implementation | Nullable source + target hint |
| Current/stale/delete search semantics | PASS | 14 search tests |
| Worker initial relation creation | DEFERRED | Live polling chưa quan sát row production |
| Source-trigger resolution runtime | DEFERRED | Chưa có live relation row để assert |
| Worker mutation propagation | DEFERRED | Initial lifecycle chưa PASS |
| Existing live graph modify/delete | PASS | Worker watcher regression |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R17 | Explicit scope lock |

## Release decision

`Schema/identity/idempotency`: **PASS implementation**.

`Search relation semantics`: **PASS theo fixture scope**.

`Worker initial tests relation lifecycle`: **DEFERRED**.

`Live worker tests-relation mutation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
