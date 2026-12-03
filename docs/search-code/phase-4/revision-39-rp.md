# Revision 39 — Search-Code Continuation Skill Guidance

Ngày thực hiện: 2026-12-03

## Phạm vi

R39 cập nhật skill để hỗ trợ các thay đổi search-code sau release freeze. Không mở capability mới và không sửa production Rust, test, migration hoặc MCP.

## Skill đã cập nhật

Đã thêm reference:

```text
.agents/skills/forgerust-coder/references/search-code-continuation.md
```

Reference này quy định:

- đọc target source, production path và reproduction trước khi code;
- xác định workstream và acceptance contract;
- giữ `project_id`, FileService, checksum, transaction, publication và search guards;
- tách watcher, durable job, worker, indexing transaction, reconciliation, publication và search/API;
- không complete job trước commit và không bỏ `#[ignore]` khi thiếu evidence;
- gate mở subprocess, failure-injection, rename và scalability theo requirement/evidence cụ thể;
- yêu cầu reproduction tối thiểu cho correctness regression;
- chọn validation theo boundary và phân biệt local/remote, in-process/subprocess evidence.

Đã liên kết reference này từ:

- `.agents/skills/forgerust-coder/SKILL.md`;
- `.agents/skills/rust-review/SKILL.md`;
- `.agents/skills/README.md`.

## Code và capability status

```text
production Rust changes: none
tests/migrations changes: none
new search capability: not claimed
MCP changes: none
```

R39 chỉ thay đổi skill/documentation. Không rerun Rust suite và không dùng baseline cũ để claim validation mới.

## Baseline được tham chiếu

```text
Verified in-process/domain release scope: PASS
Phase 4 broader overall: PARTIAL
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Ignored subprocess relation và isolated migration test vẫn không được tính là capability PASS.

## Workstream boundaries

| Workstream | Trạng thái | Điều kiện mở |
|---|---|---|
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE | Requirement OS-level và complete event/job/process/relation/publication/search evidence. |
| Failure-injection rollback | PARTIAL/BLOCKED | Fault-injection seam/test-only provider được chấp nhận. |
| Rename graph publication | DEFERRED | Atomic rename contract được chốt. |
| Search scalability | NOT OPENED | Có SLO/workload, corpus, query plan và latency baseline. |
| Search correctness regression | NOT OPENED | Có reproduction tối thiểu và production path cụ thể. |
| MCP | OUT OF SCOPE | Chỉ theo MCP plan riêng. |

## Kết luận

**R39: SEARCH-CODE CONTINUATION GUIDANCE — ACCEPTED.**

**Verified in-process/domain release scope: PASS.**

**Phase 4 broader overall: PARTIAL.** Không mở implementation revision tiếp theo nếu chưa có trigger hợp lệ.
