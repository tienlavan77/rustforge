# Giai đoạn 4 Revision 13 — Tests Relation Stale/Delete Hardening Report

Ngày: 2026-12-02

## Đã triển khai

- Audit R12 mutation/current guard path.
- Giữ `tests` ngoài default relation expansion; chỉ truy vấn explicit `relation=tests`.
- Bổ sung current guard hai phía:
  - test checksum snapshot phải khớp test file hiện tại;
  - source checksum snapshot phải khớp source file hiện tại;
  - publication metadata ready/current;
  - index version khớp.
- Thêm fixture tests stale test checksum.
- Thêm fixture tests stale source checksum.
- Thêm fixture tests xóa test endpoint.
- Thêm fixture tests xóa source endpoint.
- Giữ project scope và không resolve bằng tên file/symbol.
- Không tạo MCP code/dependency/test.

## Test evidence

Các test mới PASS:

```text
tests_relation_rejects_stale_test_checksum
tests_relation_rejects_stale_source_checksum
tests_relation_disappears_after_endpoint_delete
```

Current relation regression tiếp tục PASS:

```text
tests_relation_returns_authoritative_direction_and_scope
```

Kết quả chứng minh:

```text
stale test snapshot -> không trả resolved/current
stale source snapshot -> không trả resolved/current
delete test file -> relation biến mất khỏi exact result
delete source file -> relation biến mất khỏi exact result
```

Các mutation fixture dùng database/index relation contract thật; chưa claim watcher E2E riêng cho `code_index_tests` vì worker production path hiện chưa cập nhật snapshot tests relation sau mọi mutation.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
cargo test --test search_api --no-fail-fast: 4 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed
./scripts/validate-search-phase3.sh: PASS
```

Full suite không có failure; migration isolated test tiếp tục `ignored` theo contract.

## Acceptance matrix

| Capability | R13 status | Evidence |
|---|---|---|
| Current tests relation semantics | PASS | Direction, project, checksum/version fixture |
| Stale test checksum filtering | PASS | Dedicated test |
| Stale source checksum filtering | PASS | Dedicated test |
| Delete test endpoint filtering | PASS | Dedicated test |
| Delete source endpoint filtering | PASS | Dedicated test |
| Live worker tests-relation mutation propagation | PARTIAL/DEFERRED | Worker path chưa được chứng minh cập nhật snapshot tests relation sau mutation |
| CLI/HTTP parity foundation | PASS | Shared SearchRequest/SearchResponse + API regression |
| Live graph modify/delete existing relations | PASS | 4 worker watcher tests |
| Rename graph publication | DEFERRED | No requirement/atomic contract |
| MCP | OUT OF SCOPE R13 | Explicit scope lock |

## Release decision

`Tests relation current/stale/delete search semantics`: **PASS theo verified fixture scope**.

`Tests relation live worker mutation propagation`: **PARTIAL/DEFERRED** vì chưa có E2E watcher → worker → tests snapshot update/invalidation → API assertion.

`Live graph modify/delete existing graph relations`: **PASS**.

`Rename graph publication`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R13**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
