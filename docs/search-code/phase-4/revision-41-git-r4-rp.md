# Revision 41 Git — R4 Implementation Report

Ngày thực hiện: 2026-12-03

## Fault-injection seam

Đã thêm boundary `GitMetadataStore` trong `src/modules/git/service.rs`:

- production `SqlxGitMetadataStore` gọi repository SQLx thật;
- test có `FailingStore` deterministic, chỉ inject lỗi tại `upsert`;
- GitService vẫn chạy Git subprocess thật trước khi gọi store;
- không dùng global mutable flag, environment switch hoặc mock toàn bộ GitService.

## Acceptance evidence

Test `git_install_reports_database_divergence_without_rollback` chứng minh:

```text
Git init chạy thành công trong temporary canonical root
metadata store trả lỗi injected sau filesystem success
GitError::Persistence được trả ra
không trả success giả
.git vẫn tồn tại
git rev-parse --show-toplevel vẫn đúng root
error bounded và không chứa token/password
không có database success row vì store không persist
```

Behavior được gọi đúng là partial filesystem/database divergence được report; không giả rollback filesystem.

## Legacy reconciliation

R3 reconciliation tiếp tục PASS:

- valid legacy URL tạo row `needs_reconciliation`;
- credential URL bị reject;
- chạy lặp không duplicate;
- project scope và cascade giữ nguyên.

## Validation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1: 1 passed
cargo test --test git_service --no-fail-fast -- --test-threads=1: 4 passed
cargo test --test git_metadata --no-fail-fast -- --test-threads=1: 4 passed
```

Warnings pre-existing (`find_by_slug`, unused test variable, unused dependency) không làm test thất bại. Full all-targets và remote CI chưa chạy trong R4; không claim remote evidence.

## Known limitations

```text
fault-injection seam chỉ chứng minh divergence/error propagation, không tự compensation filesystem;
SSH/credential/OAuth/GitHub verification chưa triển khai;
commit/push/system Git installation ngoài scope;
```

## Acceptance

```text
production GitService path: PASS
database-upsert fault injection: PASS local
typed persistence error/no false success: PASS
filesystem remains verified after failure: PASS
legacy reconciliation: PASS local
R1/R2/R3 targeted regression: PASS
full workspace: NOT RUN in R4
remote CI: NOT RUN
Git metadata integrity R4: PASS local targeted scope
```
