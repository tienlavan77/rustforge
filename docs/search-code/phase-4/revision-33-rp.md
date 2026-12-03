# Revision 33 — Phase 4 Closure Report

Ngày thực hiện: 2026-12-03

R33 là documentation closure sau khi R32 đã có local validation và remote CI exact SHA. Không sửa production code, parser, repository, search guard, worker hoặc migration; không thêm MCP.

## R32 acceptance baseline

```text
branch: ci/phase3-search-validation
release commit: 9e87fb5dae6e2e6f93eeb7965442ebc2925bba59
remote run: 47017253168
remote job: 143949717719
headSha match: PASS
workflow conclusion: success
MariaDB readiness gate: success
validation gate: success
```

Remote branch ref vẫn trỏ đúng commit baseline. Local baseline từ R32:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Ignored subprocess relation test và isolated migration test không được tính là capability PASS.

## Verified production contract

Tests relation đã release theo contract:

- hướng quan hệ `test_file_id -> source_file_id`;
- target chỉ được resolve từ explicit target hint;
- resolution giữ `project_id` ở mọi query và mutation;
- current/stale/delete guard kiểm tra cả hai endpoint;
- checksum snapshot của test và source được giữ cùng publication/index version;
- unresolved/ambiguous không được trả như resolved/current;
- CLI và HTTP dùng chung `SearchRequest -> code_search::search -> SearchResponse`.

Mutation lifecycle đã verified in-process gồm initial, modify test giữ/bỏ hint, modify source, delete test/source, idempotency happy path, publication/search và Project A/B isolation.

## Deferred backlog và trigger mở

| Item | Status | Chỉ mở khi |
|---|---|---|
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE | Có requirement chứng minh OS subprocess tạo relation, kèm observer/receipt, source/test job terminal, worker identity, relation row và publication/search evidence. |
| Failure-injection rollback | PARTIAL/BLOCKED | Codebase chấp nhận fault-injection seam/test-only provider; khi đó phải chứng minh rollback file/relation/facts, job không complete giả và retry không duplicate. |
| Rename graph publication | DEFERRED | Có requirement atomic rename semantics và chốt old/new identity, watcher ordering, coalescing, relation snapshot và publication atomicity. |
| MCP | OUT OF SCOPE | Chỉ mở theo MCP plan riêng; không trộn vào Phase 4 release branch. |

Không tiếp tục tạo revision chỉ để lặp lại các kết luận trên. Regression thực sau baseline phải mở issue/revision mới với reproduction cụ thể.

## Final acceptance matrix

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

## Release decision

**Verified in-process/domain release scope: PASS.**

**Phase 4 broader overall: PARTIAL** theo các giới hạn đã công khai về failure-injection rollback, subprocess watcher relation và rename graph publication.

R33 hoàn tất hồ sơ acceptance và handoff backlog có điều kiện; không claim vượt quá evidence và không tạo code speculative.
