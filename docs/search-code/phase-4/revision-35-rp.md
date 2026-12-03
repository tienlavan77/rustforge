# Revision 35 — Final Phase 4 Closure

Ngày thực hiện: 2026-12-03

R35 là closure cuối theo release freeze. Không có production code, test, migration hoặc MCP change.

## R34 freeze acceptance

Baseline verified của Phase 4:

```text
branch: ci/phase3-search-validation
release commit: 9e87fb5dae6e2e6f93eeb7965442ebc2925bba59
remote run: 47017253168
remote job: 143949717719
headSha match: PASS
workflow conclusion: success
MariaDB readiness: success
validation gate: success
```

Regression baseline được giữ nguyên:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Ignored subprocess relation test và isolated migration test không được tính vào capability PASS.

## Final verified contract

Verified in-process/domain scope vẫn PASS cho:

- production worker/index lifecycle;
- initial, modify test giữ/bỏ explicit target hint, modify source;
- delete test/source;
- happy-path idempotency và Project A/B isolation;
- current/stale/delete publication và search guards;
- CLI/HTTP `relation=tests` parity;
- auth/project scope;
- lock-contention retry;
- error propagation không complete job giả;
- quan hệ `test_file_id -> source_file_id`, explicit target hint và project-scoped resolution.

## Out-of-scope boundary và trigger mở lại

| Item | Status | Trigger mở lại |
|---|---|---|
| Failure-injection rollback | PARTIAL/BLOCKED | Có fault-injection seam/test-only provider được chấp nhận và yêu cầu chứng minh rollback atomicity. |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE | Có requirement OS-level cùng observer/receipt, job terminal, worker identity, relation row và publication/search evidence. |
| Rename graph publication | DEFERRED | Có requirement atomic rename và contract old/new identity, ordering, coalescing, snapshots, publication. |
| MCP | OUT OF SCOPE | Có MCP plan riêng được kích hoạt. |

Regression sau baseline phải mở issue/revision mới với reproduction cụ thể; không sửa âm thầm trong closure.

## Code-change status

```text
R35 production code changes: none
R35 test changes: none
R35 migration changes: none
R35 documentation deliverable: revision-35-rp.md
```

Không chạy lại full suite vì R35 không đổi code/test; validation và remote evidence được tham chiếu từ baseline exact SHA ở trên.

## Final decision

**Verified in-process/domain release scope: PASS.**

**Phase 4 broader overall: PARTIAL** theo failure-injection rollback, subprocess watcher relation và rename graph publication.

**R35: FINAL CLOSURE / NO-CODE CHANGE.** Không mở revision tiếp theo nếu chưa xuất hiện một backlog trigger hoặc regression thật.
