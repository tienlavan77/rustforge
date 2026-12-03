# Revision 41 Git — R1 Implementation Report

Ngày thực hiện: 2026-12-03

## Đã triển khai

### Migration

Đã thêm:

```text
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Bảng `project_git_integrations` có `project_id` là primary key, foreign key tới `projects(id)` với `ON DELETE CASCADE`, remote/transport/branch/status fields và timestamp verification. Không có field password, token, PAT, OAuth token, refresh token hoặc private key. Legacy `projects.git_repository_url` được giữ nguyên.

### Domain persistence

Đã thêm:

```text
src/modules/git/repository.rs
```

Model `ProjectGitIntegration` và repository functions đều bind `project_id`:

```text
upsert_for_project
find_by_project_id
```

Repository chỉ lưu metadata không bí mật. `transport` được suy ra từ remote HTTPS/SSH đã validate.

### CLI workflow

Sau khi `git init`/remote verification thành công, CLI upsert metadata với:

```text
install_status = initialized hoặc already_initialized
authentication_status = not_checked
identity_status = not_checked
github_email_verification_status = not_checked
```

`--dry-run` không persist. Remote chỉ được lưu sau `remote add` và `remote get-url` verification. Không commit/push, không sửa legacy column, không thêm credential.

## Tests

Đã thêm `tests/git_metadata.rs` kiểm tra:

- migration tạo bảng và repository upsert/read;
- Project A không đọc được row Project B;
- row có remote credential-free đúng transport/status;
- schema không có các secret column dự kiến;
- cleanup qua project foreign-key scope.

## Validation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1: 7 passed
cargo test --test git_service --no-fail-fast -- --test-threads=1: 3 passed
cargo test --test git_metadata --no-fail-fast -- --test-threads=1: 1 passed
```

Warnings hiện có (`find_by_slug`, unused test variable, unused dependency) không làm test thất bại.

## Chưa triển khai trong R1

```text
SSH config/known_hosts inspection
credential provider/remote network verification
Git commit/push
GitHub OAuth/device/account verification
system Git package installation
legacy URL backfill
```

## Acceptance

```text
Git metadata migration: PASS theo local database integration
project-scoped persistence: PASS
legacy column preserved: PASS
secret schema guard: PASS
R41 local Git behavior: PASS theo targeted regression
Git metadata persistence: PASS local
remote CI: chưa chạy trong R1
```

Không claim remote CI hoặc full workspace PASS từ các targeted checks này.
