# R4 Implementation Report — Code Index và Code Graph

> Date: 2026-12-01
>
> Source: [docs/code-index-graph-issue-r4.md](code-index-graph-issue-r4.md)
>
> Status: R4 P0 reconciliation consumer foundation implemented; release gate chưa đạt.

## Đã triển khai

### Durable reconciliation consumer

- Thêm `ReconciliationJob` model.
- Thêm `claim_job()` với project scope, pending/expired lease và max attempts.
- Thêm `complete_job()` và `fail_job()` với lease cleanup.
- Thêm `process_reconciliation_once()` để worker xử lý durable reconciliation job.
- Worker gọi reconciliation consumer trong runtime loop.

### Snapshot/version metadata

Đã thêm migration:

```text
migrations/20261201001100_add_graph_snapshot_versions.up.sql
migrations/20261201001100_add_graph_snapshot_versions.down.sql
```

Bổ sung:

```text
code_graph_reconciliation_jobs.base_index_version
code_graph_reconciliation_jobs.base_graph_version
code_graph_reconciliation_jobs.resolver_version
code_graph_reconciliation_jobs.max_attempts
code_index_metadata.graph_version
code_index_metadata.resolver_version
```

Graph metadata hiện tách `index_version` và `graph_version` khi publish reconciliation.

### Validation

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --lib               PASS (32 tests)
cargo test --test file_service PASS (12 tests)
cargo test --test worker_watcher PASS
```

Migration R4 đã chạy thành công trên MariaDB hiện tại.

## R4 còn pending

- Compare-and-publish đầy đủ bằng điều kiện `base_index_version + base_graph_version`.
- Test concurrency: batch cũ không ghi đè batch mới.
- Deadlock/lock wait retry với backoff và jitter.
- Ambiguous candidate persistence.
- Rust semantic resolver hoàn chỉnh.
- Reverse invalidation cho rename/export/signature snapshot.
- Graph API trace/impact/callees/dependencies/tests đầy đủ.
- Migration up/down test trên database riêng.
- Sửa `tests/appsettings_api.rs` để full test suite pass với Admin token.

## Kết luận

R4 hiện đạt **P0 durable reconciliation consumer và version metadata foundation**. Chưa được gọi là trustworthy semantic graph hoặc production-ready graph cho tới khi compare-and-publish, concurrency tests, bounded deadlock retry và semantic acceptance fixtures hoàn tất.
