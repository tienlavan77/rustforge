# Revision 34 — Phase 4 Release Freeze and Handoff

Ngày thực hiện: 2026-12-03

R34 là documentation-only release freeze. Không sửa production code, parser, repository, search guard, worker, migration hoặc MCP.

## Release baseline

R32/R33 baseline đã được xác nhận:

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

Local evidence của baseline:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Ignored subprocess relation test và isolated migration test không được tính là capability PASS.

## Verified release scope

Các capability đã khóa ở trạng thái PASS:

- production in-process worker/index lifecycle;
- initial, modify test giữ/bỏ target hint, modify source;
- delete test/source;
- happy-path idempotency và Project A/B isolation;
- current/stale/delete publication và search guards;
- CLI/HTTP `relation=tests` parity;
- auth/project scope;
- lock-contention retry;
- error propagation không complete job giả.

Contract vẫn giữ hướng `test_file_id -> source_file_id`, explicit target hint, project-scoped resolution và checksum snapshots hai phía.

## Out-of-scope boundary

| Capability | Status |
|---|---|
| Failure-injection rollback | PARTIAL/BLOCKED — chưa có fault-injection convention |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |

Không bỏ `#[ignore]` subprocess test, không suy ra subprocess PASS từ in-process evidence và không thêm hook speculative.

## Conditional backlog triggers

### B1 — Subprocess watcher relation

Chỉ mở khi có requirement OS-level và observer/receipt convention được chấp nhận, kèm source/test job terminal, worker identity, relation row do subprocess tạo và publication/search evidence.

### B2 — Failure-injection rollback

Chỉ mở khi repository chấp nhận test-only provider hoặc transaction fault seam. Acceptance phải chứng minh rollback file/relation/facts, job không complete giả, không publish partial state và retry không duplicate.

### B3 — Rename graph publication

Chỉ mở khi có requirement atomic rename; phải chốt old/new identity, watcher ordering, coalescing, relation snapshots và publication atomicity trước khi code.

### B4 — MCP

Chỉ mở theo MCP plan riêng, ngoài Phase 4 release chain.

Regression thật sau baseline phải mở issue/revision mới với reproduction; không sửa âm thầm trong R34.

## Code-change status

```text
R34 production code changes: none
R34 test changes: none
R34 migration changes: none
R34 documentation deliverable: revision-34-rp.md
```

Do R34 không đổi code/test, không chạy lại full suite; report tham chiếu local và remote evidence của baseline exact SHA ở trên.

## Final decision

**Verified in-process/domain release scope: PASS.**

**Phase 4 broader overall: PARTIAL** theo failure-injection rollback, subprocess watcher relation và rename graph publication đã công khai.

R34 hoàn tất freeze/handoff. Revision implementation mới chỉ mở khi một backlog trigger hoặc regression thật xuất hiện.
