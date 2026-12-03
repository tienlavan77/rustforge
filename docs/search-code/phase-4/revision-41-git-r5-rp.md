# Revision 41 Git — R5 Acceptance Report

Ngày thực hiện: 2026-12-03

## Scope

R5 là revision nghiệm thu R4, không mở capability Git mới. Không triển khai commit/push, credential acquisition, SSH inspection, OAuth, GitHub verification hoặc system Git installation.

## Fault-injection evidence

Test:

```text
tests/git_persistence_failure.rs
git_install_reports_database_divergence_without_rollback
```

Test dùng `GitService::install_with_store` production path với `FailingStore` chỉ thay metadata persistence boundary. Git subprocess thật chạy trong temporary canonical root trước khi store trả lỗi deterministic.

Đã chứng minh:

```text
Git init thành công
metadata upsert trả GitError::Persistence
service không trả success
.git vẫn tồn tại
git rev-parse --show-toplevel đúng canonical root
filesystem không rollback giả
error không chứa token/password
không có metadata success row từ failing store
project_id được truyền qua seam
```

State được gọi đúng là `partial filesystem/database divergence reported`, không phải automatic rollback.

## R1–R4 regression

```text
git_service: 4 passed
git_metadata: 4 passed
git_persistence_failure: 1 passed
CLI parser: 7 passed
```

Các behavior R1–R4 tiếp tục PASS:

- real `git init`;
- dry-run/confirmation;
- repeated install idempotency;
- unsafe credential URL rejection;
- worktree pointer/symlink rejection;
- remote conflict không overwrite;
- project-scoped metadata và cascade;
- legacy URL reconciliation/idempotency;
- secret schema/output guard.

## Full local validation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1: 7 passed
cargo test --test git_service --no-fail-fast -- --test-threads=1: 4 passed
cargo test --test git_metadata --no-fail-fast -- --test-threads=1: 4 passed
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1: 1 passed
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full suite có 2 ignored tests:

```text
graph_reconciliation isolated migration: requires R6_ISOLATED_DATABASE_URL
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Ignored không được tính là capability PASS. Warnings pre-existing gồm `find_by_slug`, unused test variable và unused dependency.

## Database and security evidence

- Migration tạo bảng project-scoped với FK/cascade và không có secret columns.
- Repository mọi query bind `project_id`.
- Legacy reconciliation reject credential URL, không xóa legacy column.
- Fault error bounded, không trả raw environment, private key hoặc credential URL.
- Không gọi remote network, không push/fetch và không overwrite remote.

## Remote CI

```text
remote CI: NOT RUN
```

Local validation không được gọi là remote evidence.

## Final status

```text
Git metadata fault injection: PASS local
Git metadata integrity R5: PASS local
R1–R4 regression: PASS
full local validation: PASS
remote CI: NOT RUN
```

Known limitation còn lại là các capability ngoài scope Git install (SSH/credential/OAuth/commit/push) và hai ignored test fixture như đã ghi trên.
