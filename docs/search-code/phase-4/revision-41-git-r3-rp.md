# Revision 41 Git — R3 Implementation Report

Ngày thực hiện: 2026-12-03

## Files changed

```text
src/cli/commands/git.rs
src/modules/git/repository.rs
src/modules/git/service.rs
tests/git_metadata.rs
```

## Đã triển khai

### Persistence error propagation

CLI không còn biến mọi Git service error thành `Persistence`. Lỗi từ `GitService` được giữ đúng typed error; chỉ database upsert failure sau Git operation mới được map thành `GitError::Persistence`.

Workflow vẫn giữ thứ tự:

```text
resolve + authorize project
-> verify canonical project root
-> Git operation + verification
-> metadata upsert by project_id
-> result
```

Không xóa `.git` hoặc remote khi persistence thất bại; đây là filesystem/database divergence, không phải rollback. Chưa có deterministic fault-injection seam cho database failure, nên không claim compensation hoặc fault-path PASS.

### Legacy URL reconciliation

Đã thêm `reconcile_legacy_for_project`:

- bind `project_id` khi đọc legacy project URL và integration row;
- không backfill từ migration;
- không tạo row nếu legacy URL null/rỗng;
- validate transport và reject embedded credentials;
- tạo row `needs_reconciliation` nếu legacy URL hợp lệ và chưa có integration row;
- không overwrite verified integration;
- URL conflict trả lỗi;
- giữ `projects.git_repository_url` nguyên trạng;
- reconciliation idempotent theo project primary key.

Reconciliation không xác minh remote auth hoặc GitHub identity.

## Tests và evidence

`git_metadata` hiện có 4 tests:

- project-scoped upsert/read và secret schema guard;
- cascade khi xóa project;
- legacy URL reconciliation idempotent;
- legacy URL chứa credential bị reject trước persistence.

`git_service` giữ 4 tests PASS, gồm init/dry-run/confirmation/idempotency, unsafe remote, worktree pointer và remote conflict.

## Validation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test git_service --no-fail-fast -- --test-threads=1: 4 passed
cargo test --test git_metadata --no-fail-fast -- --test-threads=1: 4 passed
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full suite vẫn giữ ignored tests đã có cho isolated migration fixture và subprocess tests-relation; không tính ignored vào capability PASS. Warnings pre-existing gồm `find_by_slug`, unused test variable và unused dependency.

```text
remote CI: NOT RUN
```

## Acceptance

```text
persistence ordering/error typing: PASS
legacy reconciliation: PASS local database integration
project isolation and secret guard: PASS
R1/R2 regression: PASS
full local validation: PASS
database-upsert deterministic fault injection: PARTIAL / not implemented
Git metadata integrity R3: PARTIAL
```

R3 chưa claim full acceptance vì deterministic database-upsert fault-injection seam còn thiếu. Không thêm commit/push, credential acquisition, SSH inspection, remote authentication, GitHub verification hoặc system Git installation.
