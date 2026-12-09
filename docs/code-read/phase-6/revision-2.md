# Code Read Phase 6 — Revision 2: Hướng dẫn implementation daemon/bridge

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-1.md`  
> Trạng thái: **IMPLEMENTATION GUIDE — CROSS-PROCESS CACHE CHƯA VERIFIED**

## 1. Kết luận từ report

Phase 5 đã PASS đúng targeted scope:

```text
MCP in-process: 9 passed, 0 failed, 0 ignored
MCP stdio: 4 passed, 0 failed, 0 ignored
code_search -> code_read live handoff: PASS
code_read integration: 8 passed, 0 failed, 0 ignored
```

Nhưng report xác nhận Phase 6 hiện chỉ là kế hoạch:

```text
daemon/bridge runtime: NOT IMPLEMENTED
cross-process shared-cache acceptance: NOT VERIFIED
transport/lifecycle contract: PLAN ONLY
HTTP/persistent/distributed cache: OUT OF SCOPE
```

Do đó Revision 2 phải tập trung vào implementation daemon/bridge thật, không mở rộng sang HTTP hoặc distributed cache.

## 2. Mục tiêu implementation

Xây một daemon/bridge có một cache owner duy nhất:

```text
client process A ─┐
client process B ─┼─> daemon process ─> AppState -> Arc<CodeCache>
MCP/CLI client C ─┘                         -> FileService
```

Mục tiêu tối thiểu:

```text
1. daemon có entrypoint/lifecycle rõ ràng;
2. client kết nối qua transport bounded;
3. trusted project/session context được forward;
4. daemon gọi shared code_search/code_read domain path;
5. hai client process độc lập dùng cùng cache owner;
6. project isolation không bị mất ở bridge;
7. failure/restart/reconnect được xử lý bounded;
8. evidence được phân biệt khỏi Phase 5 stdio.
```

## 3. Workflow bắt buộc trước khi sửa code

Dùng workflow lặp, không chỉ search một lần:

```text
code_search -> code_read -> locate current MCP/bootstrap/client/AppState paths
             -> code_search -> code_read -> trace callers/lifecycle/config
             -> understand/change
             -> code_search -> code_read -> verify changed symbols/callers/tests
```

Các boundary cần xác minh từ source hiện hành:

```text
src/main.rs
src/bootstrap/startup.rs
src/app_state.rs
src/modules/mcp/server.rs
src/modules/tools/code_read.rs
src/cli/commands/mcp.rs
src/modules/projects/worker_manager.rs
src/worker/context.rs
```

Không tự đoán transport, socket path, command name hoặc project resolution policy. Nếu repository chưa có daemon contract, ghi decision trước khi code:

```text
transport
framing
endpoint ownership
authentication/trusted context
startup readiness
shutdown
restart generation
```

## 4. Kiến trúc tối thiểu được khuyến nghị

### 4.1. Daemon owner

Daemon phải khởi tạo một lần:

```text
Settings
  -> database pool
  -> FileService
  -> AppState
      -> Arc<CodeCache>
  -> trusted session/project resolver
  -> bounded IPC listener
```

Mọi request `code_read` server-aware phải dùng cache do daemon sở hữu:

```text
bridge request
  -> validate bounded input
  -> resolve trusted project/session
  -> ReadCodeRequest
  -> read_with_cache(daemon Arc<CodeCache>)
  -> FileService on miss/stale
```

Không làm các việc sau:

```text
CodeCache::new() trong mỗi request
client tự đọc filesystem
client tự chạy SQL
adapter gọi uncached read() để né daemon
cache key chỉ dùng path, bỏ project_id
```

### 4.2. Client/bridge adapter

Client chỉ nên:

```text
connect
  -> negotiate protocol/version
  -> attach trusted context
  -> send bounded request
  -> await bounded response
  -> map daemon error
  -> reconnect hoặc fail closed
```

Client không được tự quyết định project scope dựa trên path. Caller-supplied `project_id` khác trusted context phải bị reject hoặc bị override theo policy explicit.

## 5. Transport contract

Transport có thể là IPC/stdio bridge/socket tùy contract hiện hành, nhưng phải định nghĩa rõ:

```text
protocol version
request_id
operation
trusted session/project context
path/start_line/end_line/expected_sha256
query/search limits
timeout/deadline
response/error envelope
```

Giới hạn bắt buộc:

```text
maximum frame bytes
maximum request bytes
maximum response bytes
maximum concurrent in-flight requests
bounded queue length
bounded timeout
```

Lỗi phải machine-readable và không leak:

```text
invalid_request
project_context_mismatch
path_rejected
not_found
stale_or_checksum_mismatch
capacity_rejected
daemon_unavailable
timeout
protocol_error
internal_error
```

Không trả absolute root, stack trace, `DATABASE_URL`, authorization header, password, token hoặc raw source ngoài response contract.

## 6. Lifecycle implementation

### 6.1. Startup/readiness

```text
parse settings
  -> initialize DB/FileService
  -> create AppState + one Arc<CodeCache>
  -> bind endpoint with ownership/permissions
  -> publish ready only after dependencies are usable
  -> accept requests
```

Ready signal phải có test. Không để client gửi request trước khi daemon đã sẵn sàng.

Endpoint phải tránh race và hijacking:

```text
unique runtime endpoint
owner check/permission check
stale endpoint cleanup có kiểm soát
no world-writable predictable socket
```

### 6.2. Shutdown

```text
stop accepting new calls
  -> reject new requests bounded
  -> drain/cancel in-flight work
  -> stop watcher/producer tasks
  -> remove endpoint/lock
  -> exit status
```

Không spawn detached task không có owner hoặc cancellation path. Timeout shutdown phải làm test fail rõ ràng, không nuốt timeout.

### 6.3. Restart/reconnect

Cache là process-local theo daemon:

```text
daemon restart -> cache cold/mất là expected
persistent cache -> không triển khai Phase 6
client reconnect -> revalidate trusted context
old connection/generation response -> reject
```

Dùng generation/connection identity nếu protocol cần chống response cũ tới client mới.

## 7. Handoff domain và freshness

### 7.1. `code_search -> code_read`

Nếu bridge expose cả hai tool, giữ nguyên handoff:

```text
client code_search
  -> daemon shared SearchRequest -> code_search::search
  -> client receives path/start_line/end_line/sha256
client code_read
  -> daemon trusted ReadCodeRequest -> read_with_cache
```

Không transform làm mất checksum, line range hoặc project identity.

### 7.2. Cache freshness

Daemon phải giữ semantics đã PASS ở Phase 3/4:

```text
TTL expired -> reload through FileService
fingerprint changed -> atomic replacement
cached modify/create -> refresh cached entry
delete -> exact (project_id, normalized_path) eviction
refresh failure -> evict/no stale fallback
```

Nếu watcher chưa được nối vào daemon, chỉ claim explicit refresh/TTL behavior. Không claim event-driven watcher publication.

## 8. Test implementation bắt buộc

### 8.1. Daemon smoke

```text
start daemon thật
wait ready bounded
connect one client
initialize/health or protocol handshake
code_search
code_read live handoff
EOF/shutdown
```

Phải là process boundary thật, không import/call internal function để thay thế.

### 8.2. Hai client, một cache owner

```text
start exactly one daemon process
start client process A
start client process B
A code_read(project A, path)
B code_read(project A, same path)
assert both responses correct
assert daemon cache owner is shared
```

Nếu cần chứng minh cache hit, dùng safe server-side counter/diagnostic seam; không log raw content. Hai requests trong cùng một client process không đủ evidence.

### 8.3. Cross-project isolation

```text
project 1: src/shared.rs
project 2: src/shared.rs
warm project 1
request project 2
assert content/checksum không bị lấy từ project 1
caller override -> context mismatch
```

Kiểm tra cả FileService root và `CodeCacheKey`.

### 8.4. Refresh/eviction

```text
warm cache từ client A
modify qua FileService/verified watcher boundary
read từ client B -> content/checksum mới
remove source
read lại -> bounded missing/evicted result
refresh lỗi -> không trả stale content
```

### 8.5. Failure/restart

```text
daemon unavailable
malformed/oversized frame
request timeout
daemon chết giữa request
client reconnect
daemon restart/cache cold
stale connection response
```

Assert không panic, không hang, không false success và diagnostics không leak secrets/root/source.

### 8.6. Capacity/concurrency

```text
many bounded clients đọc cùng file uncached
hard cap không vượt MAX_CACHE_BYTES
oversized file bị reject không tạo partial entry
LRU/accounting/fingerprint metadata vẫn đúng
```

Không giữ cache lock qua async FileService read. Số client, timeout và queue đều bounded.

## 9. Validation sau khi code

Giữ regression của Phase 5:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Chạy thêm exact daemon target sau khi tạo/locate:

```text
cargo test --test <verified_daemon_target> --no-fail-fast -- --nocapture --test-threads=1
```

Report tách riêng:

```text
Phase 5 in-process
Phase 5 stdio
Phase 6 single-client bridge
Phase 6 two-client shared-cache
Phase 6 project isolation
Phase 6 freshness/eviction
Phase 6 failure/restart
HTTP
remote CI
production SLO
```

## 10. Evidence classification

```text
PASS       -> daemon thật + hai client process thật + shared owner/isolation đã verified
PARTIAL    -> single-client bridge PASS nhưng chưa chứng minh hai client dùng chung cache
FAIL       -> đã chạy nhưng runtime assertion thất bại
BLOCKED    -> thiếu transport/fixture/prerequisite
NOT VERIFIED -> chưa chạy process boundary thật
NOT CLAIMED  -> HTTP, persistent/distributed cache, remote CI, production SLO
```

Không cập nhật report thành Phase 6 PASS chỉ vì:

```text
CodeCache unit test PASS
Phase 5 stdio PASS
hai requests trong cùng process PASS
```

## 11. Definition of Done

Phase 6 implementation hoàn tất khi:

```text
1. Daemon entrypoint/transport/lifecycle được xác minh và chạy thật.
2. Một daemon duy nhất sở hữu Arc<CodeCache>.
3. Hai client process độc lập cùng gửi request qua daemon.
4. Shared cache hit/miss được chứng minh bằng evidence an toàn.
5. (project_id, normalized_relative_path) isolation được kiểm tra.
6. Trusted project/session forwarding và override rejection được kiểm tra.
7. code_search -> code_read handoff qua bridge hoạt động nếu bridge expose tools.
8. TTL/fingerprint/refresh/eviction semantics không regression.
9. Timeout/cancellation/backpressure/frame limit bounded.
10. Daemon shutdown/restart/reconnect không panic hoặc hang.
11. Không bypass FileService/shared domain path.
12. Report tách Phase 5 và Phase 6 evidence.
13. Không claim HTTP, persistent/distributed cache, remote CI hoặc production SLO.
```

## 12. Handoff

Hiện tại handoff chỉ là implementation guidance:

```text
Phase 6 daemon/bridge runtime: NOT IMPLEMENTED
Phase 6 cross-process shared-cache: NOT VERIFIED
```

Chỉ khi toàn bộ Definition of Done đạt mới cập nhật report:

```text
Phase 6 cross-process shared-cache acceptance: PASS
```
