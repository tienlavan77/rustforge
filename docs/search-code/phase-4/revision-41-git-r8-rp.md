# Revision 41 Git — R8 Implementation and Acceptance Report

Ngày thực hiện: 2026-12-03

## R7 status

`revision-41-git-r7-rp.md` không tồn tại trong workspace. R4–R6 implementation/report đã tồn tại và được audit trực tiếp; R8 không tạo seam thứ hai.

## Fault-injection implementation

R4 seam được giữ nguyên:

```text
GitMetadataStore trait
SqlxGitMetadataStore -> production SQLx repository
FailingStore -> test-only deterministic failure
GitService::install_with_store -> real Git filesystem path then metadata store
```

Không có global mutable flag, environment switch hoặc mock toàn bộ GitService. `project_id` được truyền qua metadata và bind trong repository.

## Fault-injection evidence

Command:

```bash
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
```

Kết quả: **1 passed**.

Assertions:

```text
temporary canonical root chưa có .git
git init chạy thật
metadata store fail sau filesystem success
GitError::Persistence được assert
.git vẫn tồn tại
git rev-parse --show-toplevel đúng root
không success giả
project_id đúng
error không chứa token/password
```

State được báo là `partial filesystem/database divergence reported`, không tự xóa `.git` và không gọi là rollback.

## Regression results

```text
CLI parser: 7 passed
git_service: 4 passed
git_metadata: 4 passed
git_persistence_failure: 1 passed
```

R1–R6 regression giữ nguyên: dry-run, confirmation, init/idempotency, worktree/symlink guard, remote conflict, unsafe URL, project isolation, cascade, legacy reconciliation và secret guard.

## Validation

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

Full suite có 2 ignored test đã có lý do:

```text
graph_reconciliation isolated migration: requires R6_ISOLATED_DATABASE_URL
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Warnings pre-existing (`find_by_slug`, unused test variable, unused dependency) không làm test thất bại.

## Remote and limitations

```text
remote CI: NOT RUN
```

SSH/credential/OAuth/GitHub verification, commit/push và system Git installation vẫn ngoài scope.

## Final status

```text
Git metadata fault injection: PASS local
Git metadata integrity R8: PASS local
R1–R6 regression: PASS
full local validation: PASS
remote CI: NOT RUN
```
