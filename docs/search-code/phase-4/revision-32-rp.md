# Revision 32 — Release Evidence Report

Ngày thực hiện: 2026-12-03

## Scope audit

R32 không mở feature mới. Commit release giữ các thay đổi đã xác minh cho:

- in-process tests-relation lifecycle;
- CLI/HTTP `relation=tests` parity;
- retry và error propagation;
- migration evidence cho tests relation;
- giới hạn subprocess, rename và failure-injection.

Không thêm MCP, subprocess workaround, speculative failure hook hoặc nới search guard.

Working tree đã được kiểm tra bằng `git diff --check`; branch release riêng là `ci/phase3-search-validation`, không phải `main`.

## Local release validation

Đã chạy trên working tree trước commit:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1: 8 passed, 1 ignored
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1: 16 passed
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1: 5 passed
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
./scripts/validate-search-phase3.sh: PASS
```

Test ignored duy nhất trong worker watcher là subprocess relation test đã được chốt `BLOCKED / OUT OF CURRENT RELEASE SCOPE`; test migration isolated database cũng giữ trạng thái ignored theo yêu cầu fixture riêng. Không tính ignored test là capability PASS.

MariaDB readiness hoạt động và toàn bộ validation tuần tự đạt kết quả yêu cầu. Các cảnh báo compiler/dependency hiện có không làm test thất bại.

## Commit evidence

```text
branch: ci/phase3-search-validation
release commit: eef15b0306649cb881e4df3678283fb43e03af1d
message: chore: close phase 4 verified search release scope
```

Commit có release scope và attribution theo policy. Không chứa secret, token, password hoặc credential URI.

## Remote CI evidence

Remote workflow đã chạy đúng commit cuối:

```text
remote CI exact SHA: PASS
run ID/URL: https://github.com/tienlavan77/rustforge/actions/runs/47016849573
job ID/URL: https://github.com/tienlavan77/rustforge/actions/runs/47016849573/job/143948336789
headSha match: PASS — eef15b0306649cb881e4df3678283fb43e03af1d
workflow conclusion: success
MariaDB readiness gate: success
validation gate: success
```

Remote evidence được xác nhận từ workflow run và job exact SHA.

## Acceptance matrix

| Capability | Final status |
|---|---|
| In-process tests relation lifecycle | PASS |
| Current/stale/delete semantics | PASS |
| CLI/HTTP parity | PASS |
| Auth/project isolation | PASS |
| Happy-path idempotency | PASS |
| Lock-contention retry | PASS |
| Error propagation | PASS |
| Failure-injection rollback | PARTIAL/BLOCKED — chưa có convention |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |
| Remote CI exact SHA | PASS |

## Release boundary

**Verified in-process/domain release scope: PASS locally.**

**Remote release evidence: PASS** — workflow chạy đúng exact SHA, MariaDB readiness và validation gate đều success.

**Phase 4 broader overall: PARTIAL** do failure-injection rollback, subprocess watcher relation và rename graph publication vẫn ngoài verified scope.
