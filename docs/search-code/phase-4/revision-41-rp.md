# Revision 41 — `forgerust git install` Implementation Report

Ngày thực hiện: 2026-12-03

## Đã triển khai

### CLI contract

Đã thêm command:

```text
forgerust git install [--project-id <id>] [--remote <url>]
  [--remote-name <name>] [--branch <branch>]
  [--dry-run] [--yes] [--json]
```

Command được dispatch qua `src/cli/dispatcher.rs` và adapter tại `src/cli/commands/git.rs`. Project explicit hoặc current registered project được resolve bằng logic project CLI hiện có; root lấy từ database và canonicalize trước khi thao tác.

### Git service boundary

Đã thêm:

```text
src/modules/git/mod.rs
src/modules/git/error.rs
src/modules/git/model.rs
src/modules/git/service.rs
```

`GitService` thực hiện:

- kiểm tra `git --version`;
- chỉ chạy subprocess với `Command::new("git")`, args tách biệt và `current_dir` là canonical project root;
- timeout subprocess 10 giây và giới hạn stderr/stdout evidence;
- nhận diện `.git` đã tồn tại và trả `already_initialized` idempotently;
- từ chối `.git` symlink;
- hỗ trợ `dry-run` và yêu cầu `--yes` trước filesystem mutation;
- chạy `git init --quiet`, hoặc `--initial-branch` khi user chỉ định branch;
- verify lại bằng `git rev-parse --show-toplevel`;
- validate remote credential-free HTTPS/SSH, không chấp nhận URL có username/password hoặc `file://`;
- thêm và verify remote nếu user yêu cầu, không commit/push.

Kết quả JSON/text chỉ trả project/root/status/git_dir/remote/branch/mutated; không trả credential.

### Tests

Đã thêm `tests/git_service.rs` với real Git subprocess:

- dry-run và thiếu confirmation không mutate;
- git init thật thành công và lần chạy thứ hai idempotent;
- remote URL chứa credential bị từ chối trước khi tạo `.git`.

## Validation

Đã chạy thành công:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1: 6 passed
cargo test --test git_service --no-fail-fast -- --test-threads=1: 3 passed
cargo test --test projects_api --no-fail-fast -- --test-threads=1: 5 passed
```

Compiler chỉ còn các warning đã tồn tại như `find_by_slug`, unused test variable và unused dependency; không có test failure.

## Chưa thuộc implementation này

```text
commit/push automation: OUT OF SCOPE
system Git package installation: OUT OF SCOPE
SSH config/known_hosts inspection: chưa triển khai
credential provider/remote network verification: chưa triển khai
ForgeRust database Git metadata migration: chưa thêm, tránh speculative schema
```

`git install` không tự add, commit, push, clone, pull, reset, clean, checkout hoặc overwrite `.git`/remote hiện có.

## Acceptance

```text
forgerust git install: IMPLEMENTED — local/project scope
real Git initialization: PASS
dry-run/confirmation: PASS
idempotency: PASS
unsafe remote rejection: PASS
project/API/search scope: unchanged
```

Không claim remote CI hoặc full workspace validation từ các targeted checks trên. Commit/push và remote CI chỉ thực hiện khi được yêu cầu riêng.
