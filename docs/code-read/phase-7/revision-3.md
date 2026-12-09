# Code Read Phase 7 — Revision 3: Review hard-cap/accounting và final local gate

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-7/revision-2.md`  
> Trạng thái: **TARGETED LOCAL VALIDATION PASS — CHƯA CLAIM PRODUCTION**

## 1. Kết luận từ report

Revision 2 đã bổ sung hard-cap/accounting smoke case vào:

```text
tests/code_read_benchmark.rs
```

Case mới kiểm tra:

```text
oversized entry bị reject
không tạo partial cache entry
bounded entries hiện có vẫn đọc được khi cache gần capacity
```

Combined benchmark coverage hiện tại:

```text
hit/miss
project-key concurrency
TTL zero
bounded sweep
hard-cap/accounting
oversized rejection
```

Evidence:

```text
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored
```

Report xác nhận các targeted Phase 5/6 gates vẫn PASS và không bị benchmark-only update thay đổi.

## 2. Acceptance classification

Phase 7 hiện đạt:

```text
local correctness: PASS
bounded performance smoke: PASS
hard-cap/accounting smoke: PASS
Phase 5 MCP regression: PASS
Phase 6 daemon/cross-process regression: PASS
```

Đây là local targeted evidence cho synthetic bounded fixtures. Không được mở rộng thành:

```text
production latency/SLO
production memory profile
remote CI PASS
full repository PASS
watcher/index/graph publication PASS
production rollout PASS
```

## 3. Hướng dẫn review benchmark

### 3.1. Hard cap

Mọi benchmark/implementation mới phải giữ invariant:

```text
accounted_bytes <= MAX_CACHE_BYTES
```

Kiểm tra cả:

```text
full_content bytes
line-offset metadata
key/path bytes
entry metadata
LRU eviction
```

Không chỉ đo `content.len()` nếu accounting contract đã bao gồm metadata.

### 3.2. Oversized rejection

Khi file hoặc entry vượt giới hạn:

```text
return bounded capacity/oversized error
không insert partial content
không bypass cache để trả response
entry cũ hợp lệ không bị corrupt
```

Test phải đọc lại bounded entry đã tồn tại sau rejection để chứng minh cache vẫn nhất quán.

### 3.3. Concurrency

Fixture concurrency phải ghi rõ:

```text
number of tasks/clients
number of projects
same/different relative paths
timeout
expected hit/miss/accounting result
```

Không coi concurrent response thành evidence project isolation nếu không assert `project_id`, checksum và content marker riêng cho từng project.

### 3.4. Timing

Timing chỉ dùng để phát hiện regression thô:

```text
cold insertion smoke
warm lookup smoke
refresh/TTL smoke nếu có
```

Không dùng một local run để kết luận p95/p99, throughput SLO hoặc production latency. Machine/configuration phải được ghi nếu timing được report.

## 4. Validation matrix cần giữ

Nếu có code change ở cache/benchmark/daemon:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu không có code change, không cần lặp toàn bộ suite chỉ để tăng số PASS. Ghi evidence hiện có và giới hạn của nó.

Báo riêng:

```text
passed
failed
ignored
filtered
warnings
exit status
```

## 5. Scope boundary

Phase 7 benchmark hiện kiểm tra cache/domain/daemon local boundaries. Không gộp các stage sau:

```text
SourceWatcher event
index job
parser/index transaction
reconciliation
publication
search/API visibility
```

Nếu cần mở watcher benchmark, phải có test target và contract riêng cho:

```text
cached modify refresh
uncached modify policy
exact delete eviction
refresh failure/no stale fallback
event ordering/retry
```

Nếu cần benchmark search/index/graph, phải ghi version/checksum/publication evidence riêng; không suy ra từ CodeCache timing.

## 6. Diagnostics và fixture safety

Synthetic fixtures phải:

```text
bounded size
không chứa credentials
không chứa production source nhạy cảm
project-scoped
được cleanup sau test
```

Logs/metrics/errors không được chứa:

```text
raw source ngoài response contract
DATABASE_URL
password/token/Authorization header
absolute root không cần thiết
unbounded request body
```

`code_search` location evidence phải được kiểm tra lại qua source read theo workflow project; không dùng search result như source content.

## 7. Evidence report format

Revision tiếp theo của report nên ghi:

```text
code_read_benchmark: PASS — 4 passed, 0 failed, 0 ignored
hard-cap/accounting: PASS
oversized/no-partial-entry: PASS
bounded concurrency: PASS
TTL-zero/bounded sweep: PASS
Phase 5 regression: PASS
Phase 6 regression: PASS
```

Và giữ:

```text
watcher/index/graph publication: NOT VERIFIED/OUT OF SCOPE
full repository: không claim nếu chưa chạy/đạt
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
HTTP/distributed durability: OUT OF SCOPE
```

## 8. Definition of Done

Revision 3 review hoàn tất khi:

```text
1. Benchmark có 4 passing tests.
2. Hard-cap/accounting invariant được assert.
3. Oversized rejection không tạo partial entry.
4. Existing bounded entry vẫn readable sau rejection.
5. Concurrency/project key/TTL/sweep scenarios vẫn PASS.
6. Phase 5/6 targeted regression không bị ảnh hưởng.
7. Timing không bị trình bày thành production SLO.
8. Synthetic fixture và diagnostics không leak source/credentials.
9. Watcher/index/publication evidence không bị gộp.
10. Remote CI/production rollout/full repository classification trung thực.
```

## 9. Kết luận và handoff

Theo report hiện tại:

```text
Phase 7 local correctness: PASS
Phase 7 bounded performance smoke: PASS
Phase 7 hard-cap/accounting smoke: PASS
```

Phase 7 có thể chuyển sang final local gate nếu không còn benchmark scenario bắt buộc khác. Nếu sản phẩm cần rollout thật hoặc production SLO, đó là workstream riêng và cần workload/baseline/evidence tương ứng.

Trạng thái còn lại:

```text
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```
