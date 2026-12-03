# Revision 41 Git — R2 Implementation Report

Ngày thực hiện: 2026-12-03

## Files changed

Đã cập nhật:

```text
src/modules/git/error.rs
src/modules/git/service.rs
tests/git_service.rs
tests/git_metadata.rs
```

Đã giữ migration, repository persistence và CLI workflow R1; không mở commit/push hoặc credential acquisition.

## Integrity changes

### Existing repository handling

- `.git` directory hiện được verify bằng `git rev-parse --show-toplevel` trước khi trả `already_initialized`.
- `.git` file được phân loại là worktree pointer và trả typed `WorktreePointer`; không overwrite.
- `.git` symlink tiếp tục bị reject.
- Existing remote không bị `set-url` hoặc overwrite; remote conflict trả `RemoteExists`.
- Remote mới chỉ được lưu metadata sau `remote add` và `remote get-url` verification.

### Persistence and compatibility

- Metadata upsert vẫn bind `project_id` và không dùng URL làm authorization scope.
- Database failure được map thành typed `GitError::Persistence` thay vì success giả.
- Dry-run không mutate Git và không persist metadata.
- Legacy `projects.git_repository_url` không bị sửa/xóa.
- Foreign-key cascade được kiểm tra khi project bị xóa.

### Status and secret boundary

Metadata vẫn dùng `initialized`/`already_initialized`, `authentication_status=not_checked`, `identity_status=not_checked`. Không lưu password, token, PAT, OAuth, refresh token hoặc private key. Output/error không trả raw credential.

## Tests

Đã bổ sung:

- worktree pointer không bị ghi đè;
- remote name conflict không overwrite remote hiện có;
- Project Git metadata cascade theo project delete;
- R1 project isolation và secret schema guard vẫn giữ nguyên.

## Validation

Đã chạy thành công:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test git_service --no-fail-fast -- --test-threads=1: 4 passed
cargo test --test git_metadata --no-fail-fast -- --test-threads=1: 2 passed
```

Warnings hiện có về `find_by_slug`, test variable và unused dependency không làm test thất bại.

Chưa chạy full all-targets hoặc remote CI trong R2; không claim các gate đó là PASS.

## Chưa triển khai

```text
SSH config/known_hosts inspection
credential provider/remote network verification
GitHub/OAuth identity verification
commit/push
legacy URL backfill/reconciliation helper
fault injection cho database-upsert failure
```

Failure sau filesystem success và database upsert hiện được trả lỗi persistence rõ ràng, không xóa `.git`; test fault injection database chưa có seam nên chưa claim rollback/compensation tự động.

## Acceptance

```text
persistence ordering: PASS theo production CLI sequence
partial/error không success giả: PASS ở Git operation errors
idempotency/conflict semantics: PASS
legacy compatibility: PASS — column preserved
project isolation: PASS
secret-free schema/output: PASS
R1 regression: PASS
Git metadata integrity: PASS local targeted scope
remote CI: chưa chạy
```
