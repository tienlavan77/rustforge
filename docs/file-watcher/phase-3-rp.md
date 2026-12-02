# Báo cáo nghiệm thu Phase 3 — File Watcher

Ngày: 2026-12-01
Kết quả: COMPLETED

## Implementation

- Queue dedup theo project/path cho job pending/processing.
- Watcher đọc checksum hiện tại qua FileService trước khi enqueue.
- Delete event giữ checksum NULL.
- Watcher recursive, exclude và protected `.forgerust` path.
- Worker xử lý create/modify/delete qua durable queue.

## Tests

```text
running_worker_indexes_create_modify_delete: PASS
watcher_handles_checksum_race_and_rename: PASS
file_service suite: PASS
r14_candidate_lifecycle: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

Test checksum race xác nhận revision mới được index thay revision cũ. Test rename xác nhận file cũ bị remove và file mới được index.

## Project 10 operational smoke

Đã dừng worker cũ trước clean rebuild để tránh lock cạnh tranh.

```text
project index rebuild --project-id 10 --clean: PASS
files queued: 145
worker activate: PASS
index queue pending/processing: 0/0
reconciliation queue pending/processing: 0/0
index_version: 190
graph_version: 7
metadata: ready
worker deactivate graceful: PASS
```

Project 10 sau nghiệm thu đã được đưa về trạng thái stopped; server không bị dừng.

## Definition of Done

- Recursive watcher: PASS.
- Create/modify/delete: PASS.
- Rename: PASS.
- Exclude/protected path: PASS.
- Checksum race: PASS.
- Queue dedup: PASS.
- Durable recovery: PASS.
- Worker scope: PASS.
- Graceful shutdown: PASS.
- Full regression: PASS.

## Chuyển phase

Phase 3 File Watcher đã hoàn thành. Phase tiếp theo là:

```text
Phase 4 — Project API
```
