# R5 Implementation Report — Code Index và Code Graph

> Date: 2026-12-01
>
> Source: [docs/code-index-graph-issue-r5.md](code-index-graph-issue-r5.md)
>
> Status: R5 P0 compare-and-publish/retry foundation implemented; semantic release gate chưa đạt.

## Đã triển khai

### Compare-and-publish snapshot

- Reconciliation job claim mang theo `base_index_version` và `base_graph_version`.
- Reconcile snapshot kiểm tra version hiện tại trước khi xử lý.
- Publish dùng điều kiện `project_id + index_version + graph_version`.
- Batch có snapshot cũ bị từ chối với lỗi stale snapshot/publish.
- `graph_version` không được phép lùi.
- Metadata tách `index_version`, `graph_version` và `resolver_version`.

### Reconciliation consumer

- Consumer đọc durable job queue.
- Job pending/expired lease được claim theo project scope.
- Job complete/fail dọn lease.
- Worker gọi consumer trong runtime loop.
- Job deduplication vẫn phân biệt `requested_index_version`.

### Full validation correction

Đã sửa `tests/appsettings_api.rs` để tạo Admin token thật cho các request ghi AppSettings, giữ đúng contract Authentication/RBAC.

Validation liên quan:

```text
cargo fmt --check                 PASS
cargo check --all-targets         PASS
cargo test --lib                  PASS (32 tests)
cargo test --test appsettings_api PASS
cargo test --test file_service    PASS (12 tests)
cargo test --test worker_watcher  PASS
```

## R5 còn pending

- Test concurrency thật với hai batch A/B và crash giữa edge/publish.
- Retry deadlock/lock wait timeout với backoff và jitter.
- Ambiguous candidate persistence.
- Rust semantic resolver đầy đủ theo module/binding/receiver.
- Reverse invalidation snapshots cho rename/delete/export/signature.
- Graph API callees/references/dependencies/tests/impact/trace hoàn chỉnh.
- Migration up/down test trên database riêng.
- Full `cargo test --all-targets` cần chạy lại sau khi toàn bộ integration suite ổn định.

## Kết luận

R5 đã hoàn thiện phần **compare-and-publish và full validation correction foundation**. Chưa gọi là production-ready vì concurrency acceptance, bounded deadlock retry, semantic resolver và ambiguous evidence vẫn chưa đạt Definition of Done.
