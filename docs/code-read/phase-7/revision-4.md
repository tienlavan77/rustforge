# Code Read Phase 7 — Revision 4: Final gate local validation và rollout boundary

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-7/revision-3.md`  
> Trạng thái: **LOCAL VALIDATION PASS — ROLLOUT/PRODUCTION CHƯA VERIFIED**

## 1. Kết luận nghiệm thu từ report

Report hiện có evidence tốt cho targeted local validation:

```text
code_read_benchmark: 4 passed, 0 failed, 0 ignored
Phase 5 MCP regression: PASS
Phase 6 daemon/cross-process regression: PASS
cargo check --all-targets: PASS
cargo fmt --check: PASS
git diff --check: PASS
```

Phase 7 local scope đã PASS cho các scenario đã thực sự chạy:

```text
local correctness: PASS
bounded performance smoke: PASS
hard-cap/accounting smoke: PASS
cache hit/miss: PASS
project-key concurrency: PASS
TTL-zero/bounded sweep: PASS
oversized/no-partial-entry: PASS
```

Tuy nhiên chưa thể gọi toàn bộ Phase 7 là production/rollout PASS vì report vẫn giữ:

```text
watcher/index/graph publication: NOT VERIFIED hoặc OUT OF SCOPE
full repository status: không claim
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
HTTP/distributed durability: OUT OF SCOPE
```

## 2. Kết luận hiện tại

Phân loại chính xác:

```text
Phase 7 local targeted validation: PASS
Phase 7 bounded benchmark: PASS
Phase 7 hard-cap/accounting: PASS
Phase 7 production rollout: NOT VERIFIED
Phase 7 production SLO: NOT CLAIMED
Phase 7 overall: PARTIAL nếu rollout là requirement bắt buộc
```

Nếu Phase 7 chỉ được định nghĩa là validation local và benchmark bounded, có thể đóng scoped Phase 7. Nếu “rollout” là phần bắt buộc của product acceptance, cần thực hiện rollout smoke riêng trước khi đóng toàn bộ phase.

## 3. Final local gate

Không cần thêm production code chỉ để tăng số PASS. Khi không có code change, giữ evidence hiện tại và không lặp full suite vô ích.

Nếu có code change trong cache, daemon, MCP hoặc benchmark, chạy:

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

Báo cáo riêng:

```text
passed
failed
ignored
filtered
warnings
exit status
```

Không coi ignored test là PASS. Không gộp known unrelated failures vào code-read acceptance.

## 4. Rollout smoke còn thiếu

Nếu cần hoàn tất rollout boundary ở local/staging-like scope, dùng binary thật và kiểm tra:

```text
1. Build binary từ commit hiện hành.
2. Start daemon bằng binary mới.
3. Kết nối MCP stdio client.
4. Chạy initialize/tools/list/call.
5. Kết nối bridge client.
6. Chạy code_read và stats.
7. Restart daemon.
8. Reconnect client.
9. Đọc lại current content sau cold cache.
10. Kiểm tra socket cleanup và exit status.
```

Ghi exact:

```text
binary/commit
configuration không chứa secret
endpoint mode
client version
request sequence
startup/reconnect status
shutdown status
```

Nếu chỉ chạy local, classification phải là:

```text
local rollout smoke: PASS
production rollout: NOT VERIFIED
```

Không dùng local smoke để claim production deployment, availability hoặc SLO.

## 5. Security và observability gate

Trước khi đóng local gate, kiểm tra output của:

```text
MCP errors
bridge errors
daemon stderr
stats response
startup/shutdown logs
benchmark diagnostics
```

Không được leak:

```text
raw source ngoài response contract
DATABASE_URL
password/token/Authorization header
absolute project root không cần thiết
full unbounded request body
stack trace trong public error
```

Metrics chỉ nên chứa bounded metadata:

```text
operation
hit/miss count
timeout/error count
safe project identifier theo policy
bounded latency sample
```

## 6. Không mở rộng scope ngầm

Phase 7 local validation không được biến thành evidence cho:

```text
SourceWatcher index/graph publication
rename migration
HTTP behavior
persistent cache durability
multi-host distributed cache
HA
remote CI
production SLO
```

Nếu cần một trong các capability trên, mở workstream/plan riêng và định nghĩa acceptance trước khi code.

## 7. Evidence format cuối phase

Report cuối nên ghi rõ:

```text
Phase 5 MCP stdio regression: PASS
Phase 6 daemon/cross-process regression: PASS
Phase 7 local correctness: PASS
Phase 7 bounded performance smoke: PASS
Phase 7 hard-cap/accounting: PASS
Phase 7 local rollout smoke: PASS/NOT VERIFIED
watcher/index/graph publication: NOT VERIFIED/OUT OF SCOPE
full repository: NOT CLAIMED
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```

Không dùng một nhãn `Phase 7 PASS` không có scope, vì dễ làm người đọc hiểu nhầm là production acceptance.

## 8. Definition of Done

### Scoped local Phase 7

```text
1. Regression gates Phase 5/6 vẫn PASS.
2. Benchmark có 4 tests PASS.
3. Hard-cap/accounting và oversized rejection PASS.
4. Bounded concurrency/project isolation PASS.
5. TTL-zero và bounded sweep PASS.
6. Timing chỉ được report như local smoke.
7. Diagnostics/fixtures không leak source hoặc credentials.
8. Passed/failed/ignored/warnings được tách.
9. Remote/production claims không vượt evidence.
```

### Full Phase 7 nếu rollout là bắt buộc

Thêm:

```text
10. Binary local/staging-like rollout smoke đã chạy.
11. MCP stdio và daemon bridge reconnect sau rebuild/restart PASS.
12. Exact binary/commit/configuration được ghi.
13. Rollback/restart limitation được ghi.
```

Ngay cả khi các mục trên đạt, vẫn không claim production SLO hoặc remote CI nếu chưa có evidence tương ứng.

## 9. Kết luận và handoff

Theo report hiện tại:

```text
Phase 7 local targeted validation: PASS
Phase 7 bounded benchmark: PASS
Phase 7 hard-cap/accounting: PASS
```

Chưa thể gọi toàn bộ Phase 7 là production/rollout PASS. Có thể đóng **scoped local Phase 7**; rollout smoke, remote CI và production SLO vẫn giữ trạng thái riêng.

Handoff:

```text
local validation/benchmark: PASS
production rollout: NOT VERIFIED
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```
