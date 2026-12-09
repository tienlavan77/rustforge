# Code Read Checksum Repair — Implementation Report

Ngày cập nhật: 2026-12-08

## Kết quả

Đã triển khai kế hoạch trong `docs/code-read/repair/fix-checksum.md`. MCP
`code_read` và daemon bridge hiện dùng strict indexed-read path: source chỉ được
trả thành công khi checksum hiện tại qua `FileService` khớp checksum snapshot
trong `code_index_files` của cùng `project_id` và exact relative path.

## Thay đổi chính

- Thêm `FileService::indexed_checksum(project_id, path)` với query exact path và
  bind project scope.
- Thêm `read_indexed_with_cache()` cho MCP/daemon; cache không thể biến index
  snapshot cũ thành current content.
- Thêm lỗi bounded `IndexFileNotFound` và `StaleIndex`.
- MCP map lỗi thành `index_not_found` và `stale_index`, không trả source trong
  error response.
- Giữ `expected_sha256` là evidence handoff, không phải authorization.
- Giữ `Session.project_id`, FileService root confinement và cache key project
  isolation.
- Cập nhật daemon acceptance fixture để mô phỏng file đã được index trước khi
  kiểm tra cache hit.

## Regression tests

Đã thêm kiểm tra:

1. File đã index H1 nhưng FileService hiện là H2 -> `StaleIndex`, không trả
   content thành công.
2. File chưa có row `code_index_files` -> `IndexFileNotFound`.
3. Project isolation, cache freshness và MCP search-to-read tiếp tục chạy qua
   production path.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
code_read: 10 passed, 0 failed, 0 ignored
mcp_stdio: 4 passed, 0 failed, 0 ignored
code_read_daemon_process: 1 passed, 0 failed, 0 ignored
```

Các warning compiler hiện tại là warning tồn tại trước đó, không làm fail
validation. Chưa claim remote CI, production rollout hoặc SLO.

## Acceptance

```text
indexed checksum lookup scoped by project/path: PASS
current checksum from FileService: PASS
stale index cannot return successful content: PASS
missing index row is bounded error: PASS
MCP/daemon error mapping: PASS
CodeCache freshness and project isolation: PASS
worker refresh after source change: NOT VERIFIED in this local report
remote CI/production evidence: NOT VERIFIED
```

Agent hoặc host gặp `stale_index` phải chạy lại `code_search`, chờ worker/index
commit nếu file vừa thay đổi, rồi gọi `code_read` bằng metadata revision mới.

## Revision 1 — worker refresh validation

Đã đọc `docs/code-read/repair/fix-checksum-r1.md` và giữ nguyên strict indexed
checksum contract. Không dùng PID hoặc trạng thái worker làm bằng chứng checksum;
worker phải đọc source qua FileService và commit projection vào
`code_index_files`.

Validation production worker/watcher:

```text
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
8 passed, 0 failed, 1 ignored
```

Các test PASS gồm worker index create/modify/delete, checksum race/rename,
graph publication, production worker entrypoint, lỗi worker không complete job,
và test relation mutation/update. Một test bị ignore vì production relation row
vẫn thiếu; không tính ignored là PASS.

Checksum repair regression sau R1:

```text
code_read: 10 passed, 0 failed, 0 ignored
mcp_stdio: 4 passed, 0 failed, 0 ignored
code_read_daemon_process: 1 passed, 0 failed, 0 ignored
cargo fmt --check: PASS
cargo check --all-targets: PASS
```

Trạng thái R1 (cập nhật sau khi sửa production relation path và hoàn thiện E2E worker refresh -> MCP):

### Thay đổi bổ sung cho R1

1. **`src/modules/code_index/index_repository.rs`**
   - Không xóa `code_index_tests` trong `delete_file_edges`; thay bằng `delete_removed_test_relations` để chỉ xóa quan hệ khi candidate test biến mất hoặc đổi/bỏ `target_path_hint`, giữ nguyên row đã đánh dấu `stale`.
   - `resolve_pending_test_relations` chỉ tự chuyển row `resolution_status='unresolved'` sang `resolved`, không tự ghi đè row `stale` khi source endpoint đổi.
   - `replace_file_once` không short-circuit bỏ qua re-index cùng checksum nếu file test đang có quan hệ `stale` cần refresh.
2. **`tests/worker_watcher.rs`**
   - Gỡ `#[ignore]` khỏi `live_worker_invalidates_tests_relation_after_endpoint_modify`, sửa fixture để mutate `src/auth.rs` và xác minh quan hệ chuyển sang `stale` qua worker live.
   - Cập nhật `production_worker_tests_relation_mutation_matrix` kiểm tra đúng 2 bước: sửa `src/auth.rs` -> relation chuyển `stale`, re-index `tests/auth.rs` -> relation chuyển `resolved` với checksum source mới.
3. **`tests/mcp_stdio.rs`**
   - Nâng cấp `binary_code_search_to_code_read_handoff` trên project disposable (không dùng project 10): ghi H1 qua `FileService` -> enqueue `IndexJobQueue` -> chạy `index_worker::run_until_idle` -> assert job `completed` và `code_index_files.sha256 == H1` -> MCP `code_search` -> `code_read` trả H1 (`stale_against_index=false`) -> sửa source sang H2 qua `FileService` -> MCP `code_read` trả `stale_index` không có `result` -> enqueue & chạy worker -> assert job `completed` và `code_index_files.sha256 == H2` -> MCP `code_search` trả H2 -> MCP `code_read` trả H2 (`stale_against_index=false`).

### Validation mới nhất

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --lib mcp::server: 10 passed, 0 failed, 0 ignored
cargo test --test code_read: 10 passed, 0 failed, 0 ignored
cargo test --test code_read_benchmark: 4 passed, 0 failed, 0 ignored
cargo test --test code_read_daemon_process: 1 passed, 0 failed, 0 ignored
cargo test --test worker_watcher: 9 passed, 0 failed, 0 ignored
cargo test --test mcp_stdio: 4 passed, 0 failed, 0 ignored
git diff --check: PASS
```

Ghi nhận riêng kết quả suite mở rộng `search_code`:

```text
cargo test --test search_code: 15 passed, 1 failed, 0 ignored
  - failed (unrelated): cli_search_json_process_smoke ("Project command failed: Project root is missing")
```

Trạng thái R1 hiện tại:

```text
strict indexed read and project/path lookup: PASS
missing row -> index_not_found: PASS
checksum mismatch -> stale_index without successful content: PASS
worker/watcher production indexing & relation invalidation suite: PASS (9 passed, 0 failed, 0 ignored)
disposable E2E FileService -> worker -> DB job/checksum -> MCP code_search -> code_read (H1 -> stale_index -> H2): PASS
remote CI/production rollout/SLO: NOT VERIFIED
```
