# Code Read Phase 7 — Revision 2: Review local validation và bounded benchmark

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-7/revision-1.md`  
> Trạng thái: **TARGETED LOCAL VALIDATION PASS — PRODUCTION ROLLOUT CHƯA CLAIM**

## 1. Kết luận từ report

Revision 1 đã thêm target benchmark local bounded:

```text
tests/code_read_benchmark.rs
```

Các scenario đã chạy:

```text
cold insertion timing
warm lookup timing
process-local hit/miss counters
eight concurrent project-scoped keys với cùng relative path
zero-TTL expiration
one-entry bounded sweep
```

Fixtures không chứa project source hoặc credentials và không claim production percentile/SLO.

## 2. Evidence hiện tại

```text
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
3 passed, 0 failed, 0 ignored

cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
9 passed, 0 failed, 0 ignored

cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored

cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored

cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
8 passed, 0 failed, 0 ignored

cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
1 passed, 0 failed, 0 ignored

cargo check --all-targets  PASS
cargo fmt --check        PASS
git diff --check         PASS
```

## 3. Acceptance classification

Theo report, Phase 7 hiện đạt:

```text
Phase 7 local correctness: PASS
Phase 7 bounded performance smoke: PASS
Phase 5 MCP regression: PASS
Phase 6 daemon/cross-process regression: PASS
```

Đây là targeted local evidence cho các scenario đã chạy, không phải repository-wide hoặc production acceptance.

## 4. Review invariants cần giữ

### 4.1. Benchmark không được biến thành SLO

Các timing hiện tại chỉ là local smoke measurement:

```text
không gọi là production latency
không gọi là production p95/p99
không gọi là throughput SLO
không so sánh giữa máy/config khác nhau nếu chưa ghi điều kiện
```

Mỗi benchmark report phải ghi:

```text
binary/commit
fixture size
project count
concurrency
warmup/sample count
timeout
hit/miss delta
latency summary
machine/config limitation
```

### 4.2. Project isolation

Benchmark cùng relative path phải tiếp tục bind:

```text
(project_id, normalized_relative_path)
```

Không dùng response giống nhau để suy ra cache sharing nếu chưa có counter/process evidence. Không để benchmark đọc source ngoài `FileService` boundary trong live acceptance path.

### 4.3. Cache hard cap và accounting

Các benchmark bổ sung phải assert:

```text
accounted_bytes <= MAX_CACHE_BYTES
oversized file không tạo partial entry
capacity rejection không bypass cache
LRU eviction không trả stale content
concurrent insert không làm accounting âm/overflow
```

Không tạo fixture đủ lớn để gây OOM. Mọi concurrency, allocation và timeout phải bounded.

### 4.4. Freshness/watcher boundary

Nếu mở thêm test refresh:

```text
TTL/fingerprint cache refresh: có thể claim khi test trực tiếp PASS
SourceWatcher event: chỉ claim nếu watcher boundary thật được chạy
index/graph publication: không claim từ cache refresh đơn lẻ
```

Không gộp watcher publication, rename migration hoặc graph visibility vào Phase 7 local benchmark nếu chưa có evidence riêng.

## 5. Validation tiếp theo

Không cần lặp full suite chỉ để tăng số PASS khi không có code change. Nếu sửa benchmark hoặc production code, chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thay đổi MCP registration/server, chạy thêm:

```bash
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
```

Báo riêng:

```text
passed
failed
ignored
filtered
warnings
exit status
```

## 6. Các validation còn chưa mở

Report hiện tại vẫn giữ các giới hạn:

```text
watcher/index/graph publication: NOT CLAIMED
full repository status: chưa được biến thành targeted PASS
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
HTTP: OUT OF SCOPE
distributed durability: OUT OF SCOPE
```

Không gọi Phase 7 là production-ready chỉ vì benchmark target có 3 tests PASS. Không dùng local test để claim remote CI hoặc production behavior.

## 7. Rollout smoke nếu được yêu cầu sau này

Nếu cần kiểm tra local binary rollout, phải tách thành acceptance riêng:

```text
build binary mới
start daemon bằng binary mới
client MCP stdio initialize/tools/list/call
client bridge code_read/stats
restart daemon
reconnect client
verify current content và cold-cache semantics
```

Ghi exact binary/commit/configuration. Nếu không có deployment environment thật, classification là:

```text
local rollout smoke: PASS/NOT VERIFIED
production rollout: NOT VERIFIED
```

Không ghi production SLO hoặc production readiness từ smoke test local.

## 8. Definition of Done Revision 2

Revision 2 review hoàn tất khi:

```text
1. Benchmark target PASS được ghi đúng scope.
2. Hit/miss, concurrency, TTL zero và bounded sweep evidence được giữ.
3. Phase 5/6 regression commands được xác định.
4. Hard-cap/accounting/isolation invariants không bị nới lỏng.
5. Timing không bị trình bày như production SLO.
6. Watcher/index/graph publication được tách khỏi cache benchmark.
7. Passed/failed/ignored/warnings được báo riêng.
8. Remote CI, production rollout và production SLO không bị claim.
9. Không thêm test unbounded hoặc fixture chứa source/credentials thật.
```

## 9. Kết luận và handoff

Theo report:

```text
Phase 7 local correctness and bounded performance smoke: PASS
```

Phase 7 có thể tiếp tục với các workstream riêng nếu sản phẩm yêu cầu:

```text
local rollout smoke
watcher refresh benchmark
memory near-cap benchmark
```

Nhưng các workstream đó phải có acceptance contract và evidence riêng. Trạng thái cuối hiện tại vẫn là:

```text
local targeted validation: PASS
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```
