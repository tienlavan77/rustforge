# R3 Implementation Report — Code Index và Code Graph

> Date: 2026-12-01
>
> Source requirements: [docs/code-index-graph-issue-r3.md](code-index-graph-issue-r3.md)
>
> Status: R3 P0 queue reliability foundation implemented; production-ready chưa đạt.

## 1. Validation baseline

Đã chạy:

```text
cargo fmt --check          PASS
cargo check --all-targets  PASS
cargo test --all-targets   PARTIAL
```

`cargo test --all-targets` còn fail tại:

```text
tests/appsettings_api.rs
expected: 201 Created
actual:   401 Unauthorized
```

Nguyên nhân là test cũ gọi API ghi AppSettings mà không cung cấp Admin access token. Đây là lỗi/độ lệch của test Authentication, không phải lỗi Code Index/Graph. Các test Code Index/Graph, watcher, worker lifecycle, project isolation và server shutdown đã pass trong các lượt kiểm tra riêng.

## 2. R3 P0 đã triển khai

### 2.1. Durable graph reconciliation queue

Đã thêm migration:

```text
migrations/20261201000900_create_graph_reconciliation_jobs.up.sql
migrations/20261201000900_create_graph_reconciliation_jobs.down.sql
```

Bảng queue hỗ trợ:

```text
project_id
scope_kind
path
requested_index_version
status
attempts
locked_at
completed_at
error_message
```

`GraphReconciliationService::enqueue_job` deduplicate theo:

```text
project_id + scope_kind + path + active status
```

Mọi enqueue vẫn bind project scope.

### 2.2. Index job lease và crash recovery foundation

Đã thêm migration:

```text
migrations/20261201001000_add_code_index_job_lease.up.sql
migrations/20261201001000_add_code_index_job_lease.down.sql
```

Đã thêm vào `code_index_jobs`:

```text
locked_at
max_attempts
idx_code_index_jobs_lease
```

Queue claim hiện xử lý:

- Job `pending`.
- Job `processing` đã quá lease 60 giây.
- Job chưa vượt `max_attempts` mặc định là 4.

Khi complete/fail/skip, lease được xóa.

### 2.3. Worker integration

Sau khi file projection commit, worker:

```text
replace file projection
  -> enqueue graph reconciliation job
  -> reconcile project graph
```

Luồng vẫn giữ:

- `project_id` scope.
- checksum-aware indexing.
- transaction cho file projection.
- receipt completed/failed.

## 3. Các claim R3 đã kiểm chứng

| Claim | Kiểm tra | Kết quả |
|---|---|---|
| Worker gọi reconciliation | `src/worker/index_worker.rs` | Đã có code path |
| Resolution metadata được ghi | `graph_reconciliation.rs` + migration | Đã có code path |
| Target đổi có thể chuyển stale | `invalidate_dependents` | Đã có foundation |
| Reconciliation job được enqueue | `enqueue_job` | Đã có code path |
| Queue có project scope | job queries | Đã bind scope |
| Graph version được lưu | `code_index_metadata` | Đã có foundation |
| Crash recovery cho index job | lease + attempts | Đã có foundation |
| Full semantic correctness | fixture đầy đủ | Chưa đạt |
| Batch cũ không ghi đè batch mới | compare-and-publish | Chưa đạt |
| Deadlock retry bounded | backoff/jitter | Chưa đạt |

## 4. Các phần R3 còn pending

### Semantic correctness

- Rust resolver đầy đủ cho module, alias, binding, receiver và trait dispatch.
- Lưu ambiguous candidate list thay vì chỉ giữ target null.
- Evidence alias/type/module đầy đủ cho từng edge.
- JavaScript/TypeScript package exports, tsconfig aliases và re-export resolution.
- PHP PSR-4/class resolution.
- CSS asset resolution có evidence.

### Reconciliation reliability

- Reconciliation consumer độc lập đọc queue.
- Snapshot `base_index_version`.
- Compare-and-publish chống batch cũ ghi đè graph mới.
- Idempotency test theo cùng snapshot.
- Retry deadlock/lock wait timeout với backoff và jitter giới hạn.

### Reverse invalidation

- Rename/delete cần lưu `target_path_snapshot`, `target_symbol_key_snapshot`, `target_sha256_snapshot`.
- Target export/signature change phải queue callers, references và tests.
- Stale edge phải được queue re-resolve hoàn chỉnh, không chỉ đánh dấu stale.

### Graph API

- `callees`.
- `references`.
- `dependencies`.
- `tests`.
- `impact`.
- `trace` có `max_depth`, `max_nodes`, `max_edges`, `timeout` và `truncated`.

### Test và vận hành

- Fixture matrix đầy đủ cho Rust, TypeScript, PHP và CSS.
- Migration up/down test trên database riêng.
- Worker crash recovery integration test.
- Concurrent reconciliation test.
- Project 10 large rebuild smoke test không deadlock không kiểm soát.
- Sửa `tests/appsettings_api.rs` để tạo Admin token trước khi ghi settings.

## 5. Kết luận

R3 đã hoàn thành phần P0 về durable queue và crash-recovery foundation cho index/reconciliation. R3 chưa đạt mức `trustworthy semantic graph` hoặc `production-ready graph` vì semantic resolver, version protection, bounded deadlock retry và acceptance fixture vẫn chưa hoàn tất.

Trạng thái chính xác:

```text
R3 P0 queue reliability foundation: implemented
R3 semantic graph: pending
R3 production readiness: pending
```
