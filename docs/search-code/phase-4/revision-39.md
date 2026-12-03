# Giai đoạn 4 — Revision 39
## Hướng dẫn tiếp tục search-code sau release freeze

> Ngày: 2026-12-03
>
> Phạm vi: tiếp tục search-code sau khi đã hoàn tất bộ ForgeRust skills. R39 không tự mở lại production implementation nếu chưa có requirement hoặc reproduction mới. Tài liệu này xác định các workstream có thể mở và evidence bắt buộc trước khi code.

## 1. Trạng thái baseline

Release contract hiện tại vẫn giữ nguyên:

```text
Verified in-process/domain release scope: PASS
Phase 4 broader overall: PARTIAL
```

Baseline đã được xác nhận:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Không dùng baseline này để claim validation mới nếu có production/test/migration change sau release commit.

Các boundary chưa được nghiệm thu đầy đủ:

```text
failure-injection rollback: PARTIAL/BLOCKED
subprocess watcher relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
rename graph publication: DEFERRED
MCP: OUT OF SCOPE
```

## 2. Quy tắc bắt buộc trước khi code

Mọi implementation search-code tiếp theo phải:

1. Đọc target source, production path và report/reproduction liên quan.
2. Xác định rõ workstream và acceptance contract trước khi sửa.
3. Dùng `forgerust-coder`, `rust-best-practices` và `rust-review`.
4. Không suy luận relation từ basename, symbol name, path similarity hoặc candidate đầu tiên.
5. Bind `project_id` ở mọi query, mutation, delete và related query.
6. Dùng `FileService` cho project-relative filesystem access.
7. Giữ tách biệt:

```text
watcher event
-> durable job
-> worker claim/lease
-> indexing transaction
-> reconciliation
-> graph publication
-> search/API visibility
```

8. Không complete job trước transaction commit.
9. Không trả stale, ambiguous, unresolved, unsupported hoặc deleted relation như current/resolved.
10. Không tạo live relation bằng direct SQL trong acceptance test.
11. Giữ CLI và HTTP trên shared:

```text
SearchRequest -> code_search::search -> SearchResponse
```

12. Không bỏ `#[ignore]` nếu chưa chứng minh đầy đủ capability.
13. Không thêm MCP trong Phase 4 search-code.

## 3. Workstream ưu tiên nếu có requirement mới

### Workstream A — Subprocess watcher relation

Chỉ mở khi có requirement OS-level cụ thể hoặc reproduction cho thấy in-process PASS chưa đủ.

#### Production path cần kiểm tra

```text
src/worker/file_watcher.rs
src/worker/index_worker.rs
src/modules/code_index/job_queue.rs
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
```

#### Không được chỉ kiểm tra

```text
watcher event đã nhận
process đã start
process_once trả true
file row đã tồn tại
```

Các dấu hiệu trên không tự chứng minh relation đã được tạo hoặc published.

#### Acceptance bắt buộc

```text
watcher event
-> durable source/test jobs
-> terminal job status
-> worker binary/process identity
-> parsed TestCandidate evidence
-> authoritative code_index_tests row do subprocess
-> checksum/version evidence
-> graph publication
-> search/API visibility
```

Phải ghi rõ process nào tạo row và quan sát row bằng project-scoped query. Không dùng direct `INSERT code_index_tests` để làm fixture cho live acceptance.

Không chuyển test từ `#[ignore]` sang PASS trước khi toàn bộ chain trên được chứng minh.

### Workstream B — Failure-injection rollback

Chỉ mở sau khi repository chấp nhận một fault-injection seam:

```text
test-only transaction fault provider
hoặc existing repository failure seam
```

Không thêm hook production speculative chỉ để làm test xanh.

#### Acceptance bắt buộc

```text
forced failure trong indexing transaction
-> file/index facts rollback
-> relation facts rollback
-> publication không expose partial current state
-> job không completed giả
-> retry được
-> retry không duplicate logical relation
```

Phải kiểm tra cả lỗi trước và sau khi relation facts được ghi. Mọi assertion phải bao gồm job state, file row, facts, relation row, publication và search visibility phù hợp.

### Workstream C — Rename graph publication

Chỉ mở khi product requirement chốt atomic rename semantics.

Trước khi code phải chốt:

```text
old identity
new identity
watcher event ordering
job coalescing
source/test relation path snapshots
checksum transitions
publication atomicity
behavior khi old path bị delete trước new path
```

Không suy ra tests-relation rename từ capability graph rename khác. Phải có acceptance riêng cho relation `test_file_id -> source_file_id` và endpoint evidence.

### Workstream D — Search scalability

Các cải tiến FULLTEXT, cursor, cache hoặc query optimization chỉ mở khi có evidence:

```text
SLO hoặc workload requirement
representative query corpus
query-plan/profile evidence
current latency/throughput baseline
bounded degradation contract
```

Không đổi deterministic ordering, project scope, relation guards hoặc authorization để đạt benchmark.

Nếu thêm cursor/cache:

- cursor phải bind project/query/filter/sort contract;
- cache key phải bao gồm project scope và mọi filter ảnh hưởng kết quả;
- invalidation phải gắn với index/publication version;
- stale cache không được trả kết quả current giả;
- giới hạn query, result, timeout và related expansion vẫn giữ nguyên.

### Workstream E — Search correctness regression

Nếu xuất hiện regression, trước khi sửa phải ghi:

```text
minimal reproduction
input/query/project
expected result
actual result
affected commit/branch
production path
current/stale/publication state
```

Các regression ưu tiên:

- cross-project leakage;
- stale/deleted relation được trả current;
- checksum hoặc publication version mismatch vẫn lọt qua;
- CLI và HTTP semantic payload khác nhau;
- worker complete job trước commit hoặc nuốt lỗi;
- retry tạo duplicate logical relation;
- query ordering không deterministic;
- limit/timeout bị vượt bound.

## 4. Thiết kế validation theo boundary

### Parser-only change

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Phải chứng minh parser candidate/evidence; không claim resolved relation.

### Index/relation change

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Phải kiểm tra project isolation, idempotency, checksum, stale/delete, publication và relation direction khi bị ảnh hưởng.

### CLI/HTTP change

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
```

Phải so sánh semantic result qua shared domain path; không thêm adapter-specific SQL.

### Worker/watcher change

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Phải báo cáo riêng:

```text
passed
failed
ignored
in-process evidence
subprocess evidence
remote CI evidence
```

Sau production code change, cần remote CI run khớp exact commit SHA khi release evidence được yêu cầu.

## 5. Review checklist trước khi chấp nhận code

### Must fix

- query/update/delete/relation không bind `project_id`;
- bypass `FileService` hoặc root confinement;
- resolved relation không có authoritative evidence;
- stale/ambiguous/unresolved/deleted relation trả current;
- complete job trước commit;
- swallow index/relation error;
- retry duplicate relation;
- bypass checksum/version/publication guard;
- CLI/HTTP semantic divergence;
- direct live relation SQL;
- secret leakage.

### Should fix

- unbounded query, related expansion, polling, timeout hoặc retry;
- mutation không invalidate/revalidate dependent relation;
- test chỉ assert file row mà không assert job/relation/publication/search;
- ignored test reason không rõ hoặc đã stale;
- error thiếu project/path/job-stage context.

### Consider

- nondeterministic ordering;
- thiếu bilingual summary/function documentation;
- duplicate repository/query logic;
- clippy/rustfmt issue không ảnh hưởng integrity;
- documentation claim vượt evidence.

## 6. Quyết định R39

R39 là implementation guidance, không phải capability PASS mới:

```text
R39: SEARCH-CODE CONTINUATION GUIDANCE
production code change: none in R39
new search capability: not claimed
verified baseline: referenced, not rerun
```

Chỉ mở revision implementation tiếp theo khi có một trigger cụ thể:

```text
subprocess watcher requirement
accepted fault-injection seam
atomic rename requirement
search scalability SLO/query-plan evidence
reproducible search correctness regression
```

Khi chưa có trigger, giữ release freeze và không lặp lại implementation investigation đã đóng.
