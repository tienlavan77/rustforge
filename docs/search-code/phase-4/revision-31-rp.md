# Revision 31 — Release Hardening Report

Ngày thực hiện: 2026-12-03

## Kết quả triển khai

R31 giữ nguyên scope đã xác minh ở R29/R30, bổ sung regression cho error propagation và chạy validation deterministic tuần tự. Không thêm MCP, không mở lại subprocess blocker và không thay đổi relation semantics đã PASS.

### Error propagation

Đã thêm test `production_worker_error_does_not_complete_job` trong `tests/worker_watcher.rs`.

Test enqueue một path không hợp lệ qua `IndexJobQueue`, gọi `index_worker::process_once`, rồi xác nhận:

```text
process_once trả Err
job status = failed
processed_at vẫn NULL
error_message có giá trị
không có job completed giả
```

Điều này chứng minh lỗi production index đi qua `queue.fail`, không complete job và không publish thành công giả. Test không dùng direct mutation vào `code_index_tests`.

### Transaction/retry audit

Đã kiểm tra các boundary production:

- `replace_file` bao transaction cho file, symbol, graph facts và test relation.
- `transaction.commit()` xảy ra trước `queue.complete()` trong `process_once`.
- Lỗi index được chuyển thành `queue.fail()`.
- Lock contention retry release transaction trước backoff.
- Reconciliation dùng version/lease guard và retry bounded.

Phân loại cuối:

```text
happy-path idempotency: PASS
lock-contention retry: PASS
error propagation: PASS
failure-injection rollback atomicity: PARTIAL/BLOCKED
```

Codebase chưa có test-only fault injection convention tại boundary giữa relation mutation và commit. R31 không thêm hook production tùy tiện; vì vậy không claim failure-injection atomicity đầy đủ.

### MariaDB contention

Targeted và full suite được chạy tuần tự với `--test-threads=1`; tất cả đều PASS. Lần chạy song song trước đó từng gặp deadlock 1213 ở test graph multi-relation, nhưng test chạy lại độc lập và full suite tuần tự đều PASS. Hiện không có assertion failure reproducible ở product path.

Kết luận: đây là transient test-environment contention được giảm thiểu bằng validation protocol, chưa đủ evidence để đánh dấu product deadlock.

## Regression matrix

| Capability | Status |
|---|---|
| R29 in-process mutation matrix | PASS |
| Domain current/stale/delete guards | PASS |
| CLI/HTTP `relation=tests` parity | PASS |
| Auth/project scope parity | PASS |
| Happy-path idempotency | PASS |
| Lock-contention retry | PASS |
| Error propagation không complete job giả | PASS |
| Failure-injection rollback atomicity | PARTIAL/BLOCKED — chưa có convention |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |

## Validation evidence

Đã chạy thành công:

```text
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Kết quả targeted:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
full all-targets tuần tự: PASS
phase3 validation: PASS
```

`ignored` duy nhất là subprocess relation test đã được R30 chốt BLOCKED ngoài release scope; không tính là PASS capability.

Remote CI exact SHA chưa được xác nhận trong workspace này vì R31 chưa thực hiện commit/push. Không ghi nhận remote CI là PASS.

## Release decision

**R31: RELEASE-READY THEO VERIFIED IN-PROCESS/DOMAIN SCOPE — PASS có giới hạn.**

Phase 4 broader overall vẫn là **PARTIAL** vì failure-injection atomicity chưa có convention, subprocess watcher relation nằm ngoài release scope và rename graph publication còn DEFERRED. Các giới hạn này đã được chốt rõ, không còn để subprocess blocker ở trạng thái DEFERRED mơ hồ.
