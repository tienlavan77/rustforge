# Giai đoạn 4 Revision 2 — Implementation Report

Ngày: 2026-12-02

## Root cause FileNotFound

`FileNotFound` xảy ra ở bước ghi fixture target, trước khi watcher/worker có thể xử lý event. `FileService::write_file` resolve parent path trước khi parent `src/` tồn tại; `path_policy::resolve` yêu cầu parent canonicalize được nên trả `FileNotFound`.

Đã sửa tối thiểu:

- `FileService::write_file` tạo parent directory qua boundary FileService trước khi resolve file path.
- Live graph fixture tạo project root bằng `FileService::create_project_root` trước khi spawn worker.
- Fixture tạo `src/lib.rs` để khai báo module graph (`functions`, `service`), tránh chờ relation không có module evidence.
- Polling target checksum có `expected_sha` ở mutation phase, không chấp nhận revision cũ.
- Publication poll trả `graph_version` thật, không dùng `max(index_version, graph_version)` để che sai lệch.
- Test diagnostic giữ project/path/error context mà không in secret.

## Live graph Case A — Modify target

Đã chạy thành công production path:

```text
FileService write source/target/module
-> watcher event
-> code_index_jobs
-> worker claim/index/complete
-> reconciliation
-> publication current
-> CodeSearchTool related read
```

Assertions đã PASS:

```text
initial resolved import current
old target checksum captured
modify target through FileService
new target checksum persisted
new graph publication version > old version
search related returns new target checksum
search related returns new graph_version
```

Runtime test: `live_worker_publishes_new_graph_revision` — **PASS**.

## Other watcher evidence

`tests/worker_watcher.rs`:

```text
live_worker_publishes_new_graph_revision: PASS
watcher_handles_checksum_race_and_rename: PASS
running_worker_indexes_create_modify_delete: PASS
```

Case B delete target chưa mở trong R2; Case C rename tiếp tục dùng watcher regression hiện có, chưa được dùng để tuyên bố graph publication semantics.

## Tests relation audit

`code_index_tests` vẫn giữ `DEFERRED`:

```text
test_file_id -> code_index_files.id: verified
source_file_id -> code_index_files.id: verified
project_id scope: verified
resolution/publication/version/checksum semantics: chưa có
RelatedResult direction/API mapping: chưa có
```

Schema audit: [tests-relation-schema-audit.md](tests-relation-schema-audit.md).

Không thêm tests relation vào default search/API và không tạo mock resolved row.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 3 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
./scripts/validate-search-phase3.sh: PASS
cargo test --all-targets --no-fail-fast: PASS
```

Full suite không có failure; migration test isolated tiếp tục `ignored` theo thiết kế.

## Remote CI

Remote GitHub Actions chưa thể xác minh trong môi trường hiện tại vì `gh` không được cài và không có runtime credential/access. Trạng thái giữ `BLOCKED/PENDING`; không tuyên bố remote PASS.

## Acceptance decision

| Capability | Status | Evidence |
|---|---|---|
| Watcher filesystem/index flow | PASS | 3 worker watcher tests |
| Live graph publication N → N+1 | PASS | Modify target E2E test |
| New checksum evidence | PASS | FileService + search related assertion |
| New graph publication evidence | PASS | Graph version increase and response assertion |
| Stale old edge filtering | PASS by publication/current guard | Search uses current publication guard |
| Tests relation schema direction | PASS audit | Migration/repository mapping |
| Tests relation semantics | DEFERRED | Missing authoritative publication/checksum/response contract |
| Delete target graph revision | DEFERRED | Case B not implemented in R2 |
| Remote CI runtime | BLOCKED/PENDING | GitHub access unavailable |

`Live graph revision E2E`: **PASS for Case A modify**.

`Tests relation semantics`: **DEFERRED**.

`Giai đoạn 4 Revision 2`: **PARTIAL**, vì delete-target E2E, tests relation semantics và remote CI runtime chưa có evidence tương ứng.
