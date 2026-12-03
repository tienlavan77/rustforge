# Giai đoạn 4 Revision 16 — Deferred Test Relation Resolution Report

Ngày: 2026-12-02

## Đã triển khai

- Bổ sung migration `20261202000200_add_test_target_evidence`:
  - `target_path_hint`;
  - pending index theo project/path;
  - cho phép `source_file_id` nullable để lưu unresolved evidence.
- Parser target hint R15 tiếp tục dùng attribute authoritative `#[forgerust_test = "src/auth.rs"]`.
- `replace_file` lưu unresolved test evidence khi source chưa tồn tại.
- Thêm `resolve_pending_test_relations` khi source file được index, bind `project_id + target_path_hint` và upsert source checksum/status/version.
- Relation resolved insert chuyển sang idempotent `ON DUPLICATE KEY UPDATE`.
- Không thêm MCP.

## Kết quả runtime

Search fixture regression vẫn PASS:

```text
search_code: 14 passed
```

Live worker vertical slice initial relation vẫn chưa tạo được relation trong polling, nên test được giữ `ignored` với lý do cụ thể:

```text
production relation creation still needs worker fixture diagnostics
```

Không bỏ ignore và không dùng direct INSERT để claim worker lifecycle PASS.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed, 1 ignored
```

## Acceptance matrix

| Capability | R16 status | Evidence |
|---|---|---|
| Parser authoritative target hint | PASS | R15 parser + attribute |
| Persist unresolved target evidence | PASS implementation | `target_path_hint` migration/insert |
| Deferred exact resolution helper | PASS implementation | Project/path scoped source trigger |
| Idempotent resolved upsert | PASS implementation | Duplicate update contract |
| Current/stale/delete search semantics | PASS | 14 fixture tests |
| Worker initial relation creation | DEFERRED | Live harness still does not observe row |
| Worker mutation propagation | DEFERRED | Depends on initial lifecycle |
| Existing live graph modify/delete | PASS | Active worker tests |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R16 | Explicit scope lock |

## Release decision

`Persist authoritative evidence`: **PASS implementation**.

`Deferred resolver/upsert`: **PASS implementation**.

`Worker initial tests relation creation`: **DEFERRED** vì live fixture chưa quan sát được relation row; cần chẩn đoán worker job failure/order tiếp theo.

`Live worker tests-relation mutation propagation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
