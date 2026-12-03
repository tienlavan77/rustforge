# Giai đoạn 4 Revision 23 — Live Worker Go/No-Go Report

Ngày: 2026-12-02

## Quyết định

`Live worker relation wiring`: **BLOCKED**.

R23 không chuyển blocker sang `DEFERRED` vô thời hạn. Production indexing boundary đã PASS ở R21, nhưng subprocess worker vẫn không tạo `code_index_tests` row trong live harness.

## Evidence

Production boundary baseline:

```text
parse_scanned_file -> replace_file
source-before-test: PASS
test-before-source: PASS
idempotent relation: PASS
```

Live subprocess:

```text
FileService writes: PASS
file rows: PASS
worker job observed: PASS/PARTIAL
code_index_tests row: MISSING
parsed_tests_count runtime: UNKNOWN
replace_tests_count runtime: UNKNOWN
publication/search live relation: UNKNOWN
```

Live test tiếp tục `ignored` vì first missing boundary chưa được quan sát trực tiếp; không direct INSERT và không claim worker PASS.

## First missing boundary

```text
worker subprocess -> index_job/replace_file observer
```

Cụ thể: chưa có runtime evidence chứng minh worker binary gọi `replace_file` với `tests_count=1`. Code locations cần tiếp tục instrument:

```text
src/worker/index_worker.rs: index_job
src/modules/code_index/index_repository.rs: replace_file_once
```

Next single fix:

```text
nối một observer runtime có thể đọc được từ subprocess (tracing test writer hoặc bounded diagnostic channel), sau đó thu parsed_tests_count/replace_tests_count/result trước khi sửa SQL hoặc worker loop.
```

## Scope giữ nguyên

- R21 production relation boundary: **PASS**.
- R23 worker subprocess relation creation: **BLOCKED**.
- Source-trigger/publication/search live relation: **DEFERRED**.
- Mutation modify/delete relation: **DEFERRED**.
- Existing live graph modify/delete: **PASS**.
- Rename graph publication: **DEFERRED**.
- MCP: **OUT OF SCOPE R23**.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Search code: **16 passed**
- Worker relation live test: ignored with explicit blocker

## Release decision

R23 không đạt GO. Không mở R24 mutation. Không thêm migration/helper/search guard mới cho tới khi runtime observer chứng minh boundary worker → `replace_file`.
