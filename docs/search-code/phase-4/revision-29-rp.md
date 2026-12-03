# Revision 29 — Tests Relation Mutation Matrix Report

Ngày thực hiện: 2026-12-03

Revision này đã bổ sung một acceptance test in-process dùng cùng production path: `FileService` → `IndexJobQueue` → `index_worker::process_once` → graph reconciliation. Test không ghi trực tiếp vào bảng `code_index_tests`; SQL trong test chỉ dùng để đọc evidence và dọn fixture.

## Kết quả ma trận

| Case | Evidence / kiểm tra | Status |
|---|---|---|
| Initial relation | Hai project được tạo qua fixture; source và test được ghi bằng `FileService`; relation có `resolution_status=resolved`, target hint `src/auth.rs`, snapshot test/source đầy đủ. | **PASS** |
| Modify test giữ hint | Ghi test bytes mới với expected checksum cũ; worker index lại; test snapshot đổi, source snapshot giữ nguyên, relation vẫn resolved. | **PASS** |
| Modify test bỏ hint | Re-index file không còn `#[forgerust_test]`; relation cũ bị loại khỏi projection, không resolver bằng basename, symbol hoặc path similarity. | **PASS** |
| Modify source | Ghi source bytes mới qua checksum guard; source re-index làm relation resolve lại với source snapshot mới, test snapshot không đổi giả. | **PASS** |
| Delete test | Xóa qua `FileService::delete_file`, enqueue delete và xử lý production worker; FK/projection không còn relation current tới test. | **PASS** |
| Delete source | Xóa source qua `FileService`, xử lý delete production job; relation tới source không còn trong project A. | **PASS** |
| Re-index/retry idempotency | Re-index cùng test bytes lần hai; logical identity `(project, test_file, test_name, target_hint)` vẫn chỉ có một row. | **PASS — happy path** |
| Project isolation | Project B có fixture và relation tương tự; mọi mutation/delete của A không đổi checksum, status hoặc snapshot của B. | **PASS** |
| Publication/search | Helper drain reconciliation sau mutation; graph publication và checksum guards của search tiếp tục PASS qua `search_code` và `search_api`. | **PASS — domain path** |
| CLI/HTTP parity | Search CLI/HTTP parity hiện có PASS trong `tests/search_api.rs`; parity riêng cho endpoint tests-relation chưa có fixture R29. | **DEFERRED** |
| Subprocess watcher relation | Acceptance in-process đã PASS; test subprocess relation vẫn `#[ignore]` vì worker subprocess hiện chưa tạo row `code_index_tests` ổn định. | **DEFERRED/BLOCKED** |

## Code đã triển khai

- `tests/worker_watcher.rs`
  - thêm `index_via_production`, `read_test_relation` và test `production_worker_tests_relation_mutation_matrix`;
  - dùng fixture riêng cho Project A/B, FileService cho mọi thao tác file, queue và production worker cho mọi lần index/delete;
  - kiểm tra initial, giữ/bỏ hint, source mutation, delete hai endpoint, idempotency và cross-project isolation.
- Các parser, repository, search và worker thay đổi từ các revision trước được giữ nguyên; không thêm MCP hoặc bypass FileService.

## Validation

Đã chạy thành công:

```text
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Kết quả chính: worker watcher `7 passed, 1 ignored`; search code `16 passed`; search API `4 passed`; toàn bộ test targets và validation phase 3 đều PASS. Các cảnh báo compiler hiện có không làm test thất bại.

## Giới hạn còn lại

- Subprocess watcher relation mutation vẫn cần sửa production subprocess path trước khi bỏ `ignored`.
- Failure-injection retry atomicity chưa được chứng minh; chỉ happy-path idempotency đã PASS.
- Rename-specific tests hiện thuộc watcher/graph scope khác, không được claim là tests-relation rename PASS trong revision này.

## Trạng thái Revision 29

**In-process tests-relation mutation matrix: COMPLETE/PASS.**

**Phase 4 overall: PARTIAL**, do subprocess relation, failure-injection retry và relation-specific CLI/HTTP parity còn deferred.
