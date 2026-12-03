# Giai đoạn 4 Revision 1 — Implementation Report

Ngày: 2026-12-02

## Audit và code đã thực hiện

- Audit watcher → durable job → worker claim/index → reconciliation → search.
- Bổ sung E2E harness cho live graph mutation trong `tests/worker_watcher.rs`:
  - tạo target/source qua `FileService`;
  - chờ resolved published import bằng bounded polling;
  - modify target và kiểm tra checksum mới;
  - kiểm tra graph publication revision tăng;
  - gọi `CodeSearchTool` và kiểm tra related target checksum/graph evidence.
- Bổ sung `FileService::create_project_root` và `remove_project_root` để fixture root lifecycle đi qua FileService boundary.
- Harness live graph hiện được đánh dấu `ignored` vì runtime worker fixture trả `FileNotFound` trong môi trường hiện tại; không dùng test fail để tuyên bố live graph PASS.
- Giữ watcher filesystem/index tests hiện có: create/modify/delete, checksum race, rename đều PASS.
- Audit `code_index_tests` và ghi mapping tại [tests-relation-schema-audit.md](tests-relation-schema-audit.md).

## Tests relation decision

`Tests relation: DEFERRED`.

Đã xác minh:

```text
code_index_tests.test_file_id -> code_index_files.id
code_index_tests.source_file_id -> code_index_files.id
project_id scope
resolve_test_source chỉ tạo row từ target hint rõ
```

Chưa xác minh được:

```text
resolution_status/is_broken semantics
index_version/graph_version publication guard
source/test checksum evidence
RelatedResult direction và API contract
```

Vì vậy không đưa tests relation vào default search/API và không tạo mock resolved row.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test worker_watcher -- --nocapture`: **2 passed, 1 ignored**
- Ignore có lý do: live graph publication harness phụ thuộc runtime filesystem/worker fixture và hiện gặp `FileNotFound`; đây là `DEFERRED`, không phải PASS.
- Full Phase 3 regression policy vẫn giữ nguyên; local script trước đó đã PASS.

## Evidence matrix

| Capability | Status | Evidence |
|---|---|---|
| Watcher filesystem/index flow | PASS | Existing worker watcher tests: 2 passed |
| Live graph publication N → N+1 | DEFERRED | E2E harness được tạo nhưng ignored do environment-sensitive FileNotFound |
| New checksum/index evidence | DEFERRED | Harness assertion chưa chạy thành công |
| Tests relation schema direction | PASS audit | Migration + repository inspection |
| Tests relation semantics/publication | DEFERRED | Thiếu fields/response contract |
| Project isolation | PASS existing | Search/candidate/API tests |
| CLI/HTTP parity | PASS existing | Phase 3 parity test |
| Candidate/publication/stale policy | PASS existing | Phase 2 search/graph suite |

## Remote CI

Remote GitHub Actions chưa thể trigger/verify trong môi trường hiện tại vì `gh` không được cài và không có GitHub access runtime. Trạng thái giữ `BLOCKED/PENDING`; không tuyên bố remote PASS.

## Release decision

`Watcher filesystem/index flow`: **PASS**.

`Live graph revision E2E`: **DEFERRED/PARTIAL**.

`Tests relation semantics`: **DEFERRED** với schema audit rõ ràng.

Không mở FULLTEXT, cursor/cache, metrics, LLM hoặc embedding trong Revision 1.
