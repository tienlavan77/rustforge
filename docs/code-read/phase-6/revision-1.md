# Code Read Phase 6 — Revision 1: Kế hoạch daemon/bridge cross-process cache

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/plan.md`, `docs/code-read/phase-5/revision-4.md`  
> Trạng thái: **IMPLEMENTATION PLAN — CHƯA CLAIM RUNTIME**

## 1. Điều kiện mở Phase 6

Phase 5 đã hoàn tất ở targeted MCP scope:

```text
MCP in-process registration/dispatch: PASS
MCP subprocess/stdio skills workflow: PASS
MCP subprocess/stdio code_search -> code_read: PASS
```

Evidence Phase 5 hiện tại:

```text
mcp_stdio: 4 passed, 0 failed, 0 ignored
mcp::server: 9 passed, 0 failed, 0 ignored
code_read integration: 8 passed, 0 failed, 0 ignored
```

Vì vậy có thể mở Phase 6 để lập kế hoạch và triển khai daemon/bridge. Tuy nhiên Phase 6 là workstream mới; không được suy ra cross-process behavior từ evidence process-local của Phase 5.

## 2. Mục tiêu Phase 6

Đưa shared `CodeCache` từ process-local MCP/server scope sang một daemon/bridge owner duy nhất để nhiều client/process có thể dùng chung semantics:

```text
client process A ─┐
client process B ─┼─> daemon/bridge ─> FileService + shared CodeCache
client process C ─┘
```

Mục tiêu chính:

```text
one daemon-owned cache authority
trusted project/session forwarding
bounded request/response protocol
cross-process cache hit/miss behavior
freshness/eviction/update semantics qua bridge
failure/restart/reconnect behavior
```

Phase 6 không thay đổi contract nền của `code_read`; bridge chỉ cung cấp transport/process boundary cho domain path đã được Phase 5 kiểm chứng.

## 3. Acceptance boundary

### 3.1. Trong phạm vi

- Xác định transport hiện có hoặc chọn IPC phù hợp với project.
- Daemon lifecycle: start, ready, shutdown, restart.
- Client-to-daemon request routing.
- Trusted project/session context propagation.
- `code_search` và `code_read` qua bridge nếu bridge expose cả hai.
- Shared `CodeCache` ownership trong daemon process.
- Project/path key isolation:

```text
(project_id, normalized_relative_path)
```

- Cache hit/miss giữa hai client process.
- TTL/fingerprint stale reload qua daemon.
- SourceWatcher refresh/eviction tới daemon-owned cache nếu watcher cùng boundary.
- Bounded errors, timeouts, cancellation và backpressure.
- Daemon failure, reconnect và cache loss/rebuild semantics.
- Cross-process integration tests với disposable fixtures.

### 3.2. Ngoài phạm vi

```text
HTTP exposure
persistent/disk cache
multi-host distributed cache
leader election/high availability
remote CI
production SLO
full rename migration
index/graph publication chưa có contract
```

Không biến daemon bridge thành một database/cache persistence layer. Không thêm HTTP chỉ để thử cross-process behavior.

## 4. Invariants bắt buộc

### 4.1. Cache ownership

```text
client process không sở hữu authoritative CodeCache
daemon process sở hữu một Arc<CodeCache>
client không tạo cache riêng để bypass bridge
```

Nếu client có read-through local cache, đó phải là policy riêng được ghi rõ; không gọi local cache là shared-cache evidence.

### 4.2. FileService boundary

Mọi source read/fingerprint/exclusion/path confinement vẫn đi qua `FileService` trong daemon/domain path:

```text
client request
  -> bridge validation
  -> trusted scope resolution
  -> daemon domain handler
  -> read_with_cache(daemon-owned Arc<CodeCache>)
  -> FileService on miss/stale
```

Không cho client gửi absolute path hoặc raw filesystem command. Không cho bridge thêm SQL riêng để đọc source.

### 4.3. Project isolation

Mọi request phải mang trusted context hoặc session binding rõ ràng:

```text
client identity/session
  -> authorized project_id
  -> normalized relative path
  -> cache key (project_id, path)
```

Caller-supplied project override khác trusted context phải bị reject hoặc policy trusted context phải thắng một cách explicit. Không dùng path giống nhau giữa hai project để suy ra cache hit.

### 4.4. Freshness

Daemon phải giữ semantics Phase 3/4:

```text
TTL expiration -> FileService reload
fingerprint change -> atomic replacement
cached modify/create -> refresh cached entry
delete -> exact project/path eviction
refresh failure -> evict/no stale fallback
```

Không claim watcher publication hoặc rename migration nếu identity/order contract chưa được mở.

## 5. Cần locate trước khi code

Dùng workflow lặp bắt buộc:

```text
code_search -> code_read -> xác định current server/bootstrap/client boundary
             -> code_search -> code_read -> xác định lifecycle/config/tests
             -> code_search -> code_read -> verify callers and project scope
```

Các symbol/boundary cần locate từ source hiện hành:

```text
src/main.rs / bootstrap startup
MCP server process entrypoint
AppState và Arc<CodeCache> owner
CodeCache / read_with_cache
FileService
Session/project context
existing CLI MCP client commands
worker/daemon lifecycle nếu có
shutdown/cancellation hooks
```

Không chọn socket/path/serialization format chỉ từ tên file. Ghi rõ lý do chọn transport sau khi đọc current CLI/config/lifecycle contract.

## 6. Thiết kế transport tối thiểu

Transport phải có:

```text
request id
protocol/version
operation name
trusted session/project context
bounded path/line/checksum fields
deadline/timeout
structured error code
```

Response phải phân biệt:

```text
success
invalid request
project context mismatch
not found
stale/checksum mismatch
capacity rejection
timeout
daemon unavailable
internal bounded error
```

Không trả:

```text
absolute project root
raw daemon internals
stack trace
DATABASE_URL
Authorization header
secret/token/password
```

### Protocol design checklist

- Request/response framing không bị trộn với logs.
- Maximum frame/request/response bytes được giới hạn.
- Unknown operation/version fail closed.
- Request ID không bị reuse gây nhầm response.
- Client timeout không để daemon task chạy vô hạn.
- Cancellation không để lock hoặc cache mutation ở trạng thái dở dang.
- Backpressure được giới hạn; không unbounded queue.
- Shutdown báo rõ in-flight request behavior.

## 7. Lifecycle và ownership

### Daemon startup

```text
load settings
  -> initialize database/FileService
  -> create one CodeCache
  -> bind IPC endpoint
  -> publish ready state
  -> accept clients
```

Ready chỉ được claim sau khi daemon có thể phục vụ request thật. Endpoint phải có ownership/permission policy; không dùng predictable world-writable socket nếu không có authorization.

### Shutdown

```text
stop accepting new requests
  -> bounded drain/cancel in-flight requests
  -> stop watcher/refresh producers
  -> release cache/resources
  -> remove endpoint/lock safely
  -> exit status recorded
```

Không spawn detached daemon task không có owner, cancellation hoặc cleanup evidence.

### Restart

Phase 6 phải quyết định và test rõ:

```text
restart mất process-local cache -> cold miss là expected
restart có persistent cache -> ngoài scope, không claim
client reconnect -> trusted context được revalidated
stale response từ daemon cũ -> bị reject qua generation/connection identity
```

## 8. Test plan

### 8.1. Single client through daemon

```text
start daemon
wait ready
client initialize/connect
code_search
code_read live handoff
shutdown client and daemon
```

Đây là regression qua transport, không thay thế Phase 5 stdio test.

### 8.2. Two clients, one cache owner

```text
start daemon
client A code_read(project A, path)
client B code_read(project A, same path)
assert daemon-side shared cache hit semantics
```

Không dùng chỉ hai requests trong cùng process làm bằng chứng. Phải có hai client process riêng và một daemon process riêng.

### 8.3. Project isolation

```text
project A/path same-relative-name != project B/path
client A cannot request project B
cache hit from A must never serve B
caller project override -> context mismatch
```

Test cả database scope, FileService root confinement và cache key.

### 8.4. Freshness/update/eviction

```text
client A warms file
modify source through FileService or verified watcher path
client B reads same key -> new content/checksum
remove source
next read -> bounded missing/evicted result
refresh failure -> no stale fallback
```

Nếu watcher không chạy qua daemon boundary, chỉ claim explicit refresh API behavior; không claim event-driven publication.

### 8.5. Failure/restart

```text
daemon unavailable before request
request timeout
malformed/oversized frame
daemon killed during request
daemon restart
client reconnect
stale connection/generation
```

Assert no panic, no hangs beyond bounded timeout, no leaked secrets/source/root path, and no false success.

### 8.6. Capacity/concurrency

```text
concurrent clients read same uncached file
no duplicate unsafe replacement
hard cap remains <= MAX_CACHE_BYTES
oversized file rejected without partial entry
LRU/freshness metadata remains valid
```

Không giữ cache mutex qua async FileService read. Không dùng load test vô hạn; concurrency count và timeout phải bounded.

## 9. Evidence commands và classification

Validation tối thiểu sau implementation:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Thêm exact daemon/bridge integration target sau khi locate/implement:

```text
cargo test --test <verified-daemon-target> --no-fail-fast -- --nocapture --test-threads=1
```

Report phải tách:

```text
in-process
subprocess/stdio
client process -> daemon process
same-daemon two-client shared cache
failure/restart
HTTP
remote CI
production SLO
```

Classification:

```text
PASS       -> daemon và ít nhất hai client process thật đã chứng minh shared owner/key/isolation
PARTIAL    -> single client bridge PASS, two-client shared cache chưa PASS
FAIL       -> đã chạy nhưng runtime assertion thất bại
BLOCKED    -> transport/fixture/prerequisite chưa sẵn sàng
NOT CLAIMED -> HTTP/distributed/persistent/production behavior
```

## 10. Definition of Done

Phase 6 Revision 1 plan được chuyển thành implementation-ready khi:

```text
1. Transport và daemon entrypoint được xác minh từ source/config hiện hành.
2. Ownership của CodeCache và lifecycle daemon được chỉ rõ.
3. Trusted project/session forwarding contract được viết và testable.
4. Request/response/error/timeout/frame limits được định nghĩa.
5. FileService và shared domain path không bị bypass.
6. Có test hai client process riêng cùng dùng một daemon.
7. Có test project isolation với cùng relative path khác project.
8. Có test cache hit/miss, TTL/fingerprint refresh và delete eviction ở daemon scope.
9. Có test daemon unavailable/restart/reconnect/cancellation.
10. Có test capacity/concurrency không partial entry hoặc vượt hard cap.
11. Shutdown/cleanup/endpoint ownership được kiểm tra.
12. Evidence không trộn với Phase 5 stdio, HTTP hoặc remote CI.
```

## 11. Handoff

Phase 5 đã bàn giao:

```text
MCP registration/catalog/schema
trusted scope policy
code_search -> code_read stdio handoff
process-local CodeCache semantics
```

Phase 6 nhận trách nhiệm:

```text
daemon-owned shared cache
cross-process client/daemon protocol
trusted context forwarding
shared hit/miss and invalidation evidence
restart/failure semantics
```

Chỉ sau khi các test cross-process đạt mới được ghi trong report:

```text
Phase 6 cross-process shared-cache acceptance: PASS
```

Trước thời điểm đó, mọi claim Phase 6 phải giữ là `PLAN`, `NOT VERIFIED` hoặc classification cụ thể theo evidence.
