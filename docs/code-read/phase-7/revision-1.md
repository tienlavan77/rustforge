# Code Read Phase 7 — Revision 1: Kế hoạch validation, benchmark và rollout

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/plan.md`, `docs/code-read/phase-6/revision-7.md`  
> Trạng thái: **IMPLEMENTATION PLAN — VALIDATION/ROLLOUT CHƯA ĐÓNG**

## 1. Điều kiện mở Phase 7

Phase 6 đã nghiệm thu ở scoped contract:

```text
Phase 6 daemon-owned code_read cache: PASS
Phase 6 cross-process shared-cache: PASS
Phase 6 two-client process acceptance: PASS
Phase 6 lifecycle/failure acceptance: PASS
```

Evidence nền:

```text
Phase 5 MCP stdio code_search -> code_read: PASS — 4 tests
Phase 6 daemon unit/protocol: PASS — 4 tests
Phase 6 daemon + two independent clients: PASS — 1 process test
shared cache hit/miss: PASS — one miss, one hit
project isolation: PASS
restart/cold cache: PASS
timeout subprocess: PASS
forced-kill recovery: PASS
```

Vì vậy Phase 7 có thể mở cho validation, benchmark và rollout. Phase 7 không được hồi tố thay đổi acceptance scope của Phase 6 và không được biến local benchmark thành production SLO.

## 2. Mục tiêu Phase 7

Thu thập evidence có thể lặp lại cho:

```text
correctness regression
cache hit/miss behavior
concurrent reads
watcher/refresh interaction
TTL expiration and bounded sweep
memory/accounting near hard limit
MCP/daemon protocol compatibility
security-safe logging/metrics
binary rebuild/install/reconnect
```

Kết quả phải trả lời được:

```text
code_read có đúng sau các phase trước không?
hiệu năng local thay đổi thế nào giữa miss/hit?
concurrency có vượt hard cap hoặc tạo partial entry không?
rollout/reconnect có giữ protocol contract không?
log/metric có leak source hoặc credential không?
```

Không đặt mục tiêu đo production SLO nếu chưa có production workload, baseline và remote evidence.

## 3. Phạm vi

### 3.1. Trong phạm vi

- Regression validation cho Phase 1–6.
- Benchmark local bounded cho hit/miss, concurrency, refresh, TTL và memory.
- Protocol compatibility của MCP stdio và Unix daemon bridge.
- Kiểm tra binary rebuild và client reconnect.
- Redaction audit cho logs, errors, stats và diagnostics.
- Report passed/failed/ignored theo từng boundary.

### 3.2. Ngoài phạm vi

```text
production deployment tự động
production SLO claim
remote CI PASS nếu chưa có run/SHA trực tiếp
multi-host distributed benchmark
HA/leader election
persistent cache durability
HTTP rollout
```

Phase 6 daemon contract hiện chỉ expose `code_read` và `stats`; không thêm daemon-side `code_search` trong Phase 7 nếu không có product requirement mới.

## 4. Validation matrix

### 4.1. Code quality và build

Chạy và ghi exact result:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
```

Nếu thay đổi Rust production code, cân nhắc thêm clippy theo policy repository; không biến warning không liên quan thành acceptance failure nếu không ảnh hưởng boundary đang kiểm tra.

### 4.2. Phase regression

Giữ các targeted gates đã PASS:

```bash
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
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

Ignored test không được tính là PASS. Known unrelated fixture failures phải giữ riêng, không gộp vào code-read acceptance.

### 4.3. Full repository validation

Nếu chạy full suite:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Phân loại chính xác:

```text
local full-suite: PASS/FAIL/PARTIAL
ignored: số lượng + lý do
remote CI: NOT VERIFIED nếu chưa có run trực tiếp
production: NOT CLAIMED
```

Không dùng full-suite result để che targeted failure hoặc ngược lại.

## 5. Benchmark plan

Benchmark phải bounded, deterministic và dùng disposable fixtures. Không benchmark bằng source/secret thật.

### 5.1. Hit/miss baseline

Đo tách biệt:

```text
cold miss -> FileService read + cache insert + excerpt
warm hit -> cache lookup + excerpt
stale/fingerprint reload -> FileService refresh + replacement
TTL expired -> reload path
```

Mỗi scenario cần:

```text
sample count bounded
warmup count rõ ràng
fixture size rõ ràng
project/path key rõ ràng
cache counters trước/sau
latency summary
```

Tối thiểu report:

```text
request count
success/error count
cache hit/miss delta
min/median/p95 nếu sample đủ
max response bytes
```

Không gọi median/p95 là production percentile. Gọi đúng là local benchmark measurement.

### 5.2. Concurrent reads

Kiểm tra:

```text
N bounded clients/tasks đọc cùng uncached key
N bounded clients/tasks đọc cùng cached key
N requests trên nhiều project cùng relative path
```

Assert:

```text
không panic/deadlock
không vượt MAX_CACHE_BYTES
không partial entry
project isolation giữ nguyên
counter/accounting không âm hoặc overflow
```

N không được vô hạn; ghi exact concurrency và timeout. Cache mutex không được giữ qua async FileService I/O.

### 5.3. Watcher/refresh và TTL

Tách các scenario:

```text
cached modify -> refresh đúng content/checksum
uncached modify -> không preload ngoài policy
exact delete -> eviction
refresh failure -> không stale fallback
TTL zero -> immediate expiration
TTL default -> chưa expired trong cửa sổ test
bounded sweep -> chỉ xử lý tối đa limit
```

Nếu watcher publication/index/graph chưa có evidence, chỉ benchmark cache refresh boundary và ghi limitation; không claim end-to-end publication.

### 5.4. Memory gần hard cap

Dùng fixture bounded để kiểm tra:

```text
entries tăng dần tới gần MAX_CACHE_BYTES
oversized single file
entry vừa đủ/ vượt capacity
LRU eviction
key/path/line metadata accounting
```

Assert:

```text
accounted_bytes <= MAX_CACHE_BYTES sau mọi operation thành công
oversized file bị reject không partial insert
capacity rejection không bypass cache
evicted entry không còn trả stale content
```

Không chạy benchmark gây OOM hoặc allocate không bounded chỉ để sát giới hạn.

## 6. Protocol và rollout validation

### 6.1. MCP stdio compatibility

Sau rebuild binary:

```text
initialize
  -> tools/list
  -> code_search
  -> code_read bằng live metadata
  -> EOF shutdown
```

Giữ các assertion của Phase 5:

```text
tool names/schema không duplicate
trusted project scope
bounded errors
stdout chỉ protocol
stderr không leak secrets/source
```

### 6.2. Unix daemon compatibility

Sau rebuild:

```text
start daemon
wait ready
bridge code_read
bridge stats
stop/restart daemon
bridge reconnect
```

Assert:

```text
socket endpoint policy đúng
old socket cleanup đúng
new daemon cache cold nhưng đọc current content
request ID/version/frame limits giữ nguyên
```

Không thay đổi public protocol field hoặc error name mà không ghi compatibility decision.

### 6.3. Binary install/reconnect

Rollout local bounded:

```text
build binary mới
start daemon bằng binary mới
kết nối client hiện hành
chạy smoke code_read
restart daemon
kết nối lại client
```

Ghi exact binary/version/commit nếu có. Không gọi đây là production rollout nếu chỉ chạy local.

Nếu protocol/catalog thay đổi:

```text
version negotiation rõ
unknown version fail closed
client cũ behavior được ghi
migration/rollback policy được ghi
```

## 7. Security/logging/metrics audit

Kiểm tra output của:

```text
MCP errors
bridge errors
daemon stderr
stats response
cache counters
startup/shutdown diagnostics
```

Không được có:

```text
raw source ngoài response contract
DATABASE_URL
password/token/Authorization header
absolute project root nếu không cần
full request body chứa secret
stack trace trong public error
```

Metrics được phép bounded:

```text
request count
hit/miss count
timeout/error count
bounded operation name
safe project identifier theo policy
```

Metrics không được biến thành source dump hoặc path oracle giữa projects.

## 8. Benchmark evidence format

Mỗi benchmark ghi:

```text
scenario
binary/commit identifier
configuration
fixture size/project count
concurrency
warmup/sample count
timeout
hit/miss deltas
latency summary
memory/accounting observation
passed/failed/ignored
known limitation
```

Ví dụ classification:

```text
local correctness: PASS
local performance smoke: PASS
memory hard-cap validation: PASS
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Không ghi “production-ready” chỉ từ benchmark local. Không so sánh các run khác machine/config mà không ghi điều kiện.

## 9. Definition of Done

Phase 7 Revision 1 plan được chuyển thành validation-ready khi:

```text
1. Regression command matrix được xác định.
2. Targeted Phase 5/6 tests được giữ làm mandatory gates.
3. Full-suite/ignored/remote evidence được tách rõ.
4. Hit/miss benchmark scenario được định nghĩa.
5. Concurrent read scenario bounded.
6. Watcher/refresh/TTL scenario tách khỏi index/publication claim.
7. Memory/accounting-near-cap scenario có fixture bounded.
8. MCP stdio và daemon reconnect smoke được định nghĩa.
9. Logs/metrics redaction checklist được định nghĩa.
10. Binary rebuild/install/reconnect evidence format được định nghĩa.
11. Không claim production SLO, remote CI, HTTP hoặc distributed durability.
```

## 10. Handoff

Phase 6 bàn giao:

```text
scoped daemon-owned code_read cache: PASS
cross-process shared cache: PASS
failure/restart lifecycle: PASS
```

Phase 7 nhận trách nhiệm:

```text
regression validation
local bounded benchmark
memory/accounting evidence
protocol compatibility smoke
security-safe diagnostics
controlled local rollout evidence
```

Sau khi các gate Phase 7 đạt, report có thể ghi:

```text
Phase 7 local validation/benchmark: PASS trong phạm vi đã chạy
```

Không được ghi:

```text
remote CI PASS
production SLO PASS
production rollout PASS
```

nếu chưa có evidence tương ứng.
