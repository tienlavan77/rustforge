# Revision 41 Git — R6 Verification Report

Ngày thực hiện: 2026-12-03

## R5 evidence

Report R5 tồn tại tại:

```text
docs/search-code/phase-4/revision-41-git-r5-rp.md
```

R5 đã ghi fault-injection local PASS, nhưng chưa claim remote CI.

## Seam audit

Đã xác minh:

- production CLI khởi tạo `SqlxGitMetadataStore` thật;
- `FailingStore` chỉ được truyền từ test;
- không có global mutable switch hoặc environment flag;
- `GitService::install_with_store` chạy Git subprocess thật trước metadata upsert;
- metadata persistence bind `project_id` ở repository;
- không commit/push, không network credential và không overwrite remote.

## Fault-injection evidence

Test:

```text
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
```

Kết quả: **1 passed**.

Assertions đã xác nhận:

```text
Git init chạy thật trong canonical temporary root
metadata store fail deterministic sau filesystem success
GitError::Persistence được trả
service không success giả
.git vẫn tồn tại
git rev-parse --show-toplevel đúng root
project_id đi qua seam
error không chứa token/password
```

Đây là `partial filesystem/database divergence reported`, không phải automatic rollback.

## Regression evidence

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
CLI parser: 7 passed
git_service: 4 passed
git_metadata: 4 passed
git_persistence_failure: 1 passed
```

R1–R5 behavior được giữ: dry-run, confirmation, init/idempotency, worktree/symlink guard, remote conflict, project isolation, cascade, legacy reconciliation và secret guard.

## Full local validation

Đã chạy:

```text
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Kết quả full suite có các ignored test được ghi rõ:

```text
graph_reconciliation migration: requires R6_ISOLATED_DATABASE_URL
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Ignored không được tính là capability PASS. Warnings pre-existing gồm `find_by_slug`, unused test variable và unused dependency.

## Remote evidence

```text
remote CI: NOT RUN
```

Không claim exact SHA hoặc remote-verified status.

## Final status

```text
R5 report: PRESENT
Git metadata fault injection: PASS local
Git metadata integrity R6: PASS local
R1–R5 regression: PASS
full local validation: PASS
remote CI: NOT RUN
```

Known limitations: SSH/credential/OAuth/GitHub verification, commit/push và system Git installation vẫn ngoài scope; two ignored fixtures vẫn giữ nguyên trạng thái đã công bố.
