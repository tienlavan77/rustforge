# Code Read Phase 6 — Revision 6: Final gate và đóng scoped daemon acceptance

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-5.md`  
> Trạng thái: **SCOPED ACCEPTANCE COMPLETE — DAEMON `code_read`/`stats` PASS**

## 1. Kết luận từ report

Revision 5 đã hoàn tất các gap runtime của daemon/bridge trong scope hiện tại:

```text
bridge contract: code_read + stats
one daemon + two independent clients: PASS
shared cache hit/miss: PASS — one miss, one hit
project isolation: PASS
restart/cold cache: PASS
malformed/oversized frame: PASS
timeout subprocess: PASS
forced-kill recovery: PASS
graceful SIGTERM/socket cleanup: PASS
```

Evidence:

```text
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
1 passed, 0 failed, 0 ignored

cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
3 passed, 0 failed, 0 ignored

cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored

cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
8 passed, 0 failed, 0 ignored

cargo check --all-targets  PASS
cargo fmt --check        PASS
git diff --check         PASS
```

Report cũng xác nhận:

```text
code_search -> code_read through daemon: NOT OPENED by contract
HTTP/persistent/distributed/HA: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

## 2. Kết luận acceptance

Phase 6 đã hoàn tất ở **scoped daemon acceptance**:

```text
Phase 6 daemon-owned code_read cache: PASS
Phase 6 cross-process shared-cache: PASS
Phase 6 two-client process isolation: PASS
Phase 6 restart/failure lifecycle: PASS
```

Không coi `code_search -> code_read through daemon` là failure, bởi vì bridge contract hiện tại cố ý không expose daemon-side `code_search`. `code_search -> code_read` đã được kiểm tra và PASS ở Phase 5 MCP stdio; Phase 6 chỉ chịu trách nhiệm đưa `code_read` và shared cache qua Unix IPC.

## 3. Contract đã đóng

### 3.1. Daemon ownership

```text
daemon process
  -> one Arc<CodeCache>
  -> all accepted Unix-socket clients
```

Client không được tạo authoritative cache riêng hoặc bypass daemon bằng direct filesystem read.

### 3.2. Transport

```text
newline-framed JSON
versioned request
bounded non-empty request ID
maximum 64 KiB frame
maximum 16 concurrent handlers
ten-second request deadline
bounded public error names
```

Oversized frame phải được drain/reject bounded; malformed client không làm daemon chết ngoài contract.

### 3.3. Security and scope

```text
trusted project_id validated by daemon
caller project override rejected
cache key includes project_id + normalized relative path
FileService remains source boundary
Unix socket owner-only policy preserved
stats does not expose source, absolute roots or credentials
```

### 3.4. Lifecycle

```text
stale socket cleanup before bind
bounded readiness/startup
SIGTERM and Ctrl-C shutdown
socket cleanup after graceful stop
forced kill returns bounded client failure
restart creates cold process-local cache
reconnect reads current content through FileService
```

## 4. Những gì không được suy ra

Từ Phase 6 scoped PASS không được suy ra:

```text
HTTP support
persistent/disk cache
multi-host distributed cache
HA/leader election
production SLO
remote CI PASS
watcher/index/graph publication
rename migration
```

Cũng không được nói rằng daemon hỗ trợ `code_search`. Hiện tại:

```text
MCP stdio process: code_search + code_read PASS ở Phase 5
Unix daemon bridge: code_read + stats PASS ở Phase 6
Unix daemon-side code_search: NOT OPENED
```

## 5. Hướng dẫn code sau final gate

Không thêm production code Phase 6 nếu không có requirement mới hoặc reproduction deterministic. Mọi thay đổi tương lai phải bắt đầu bằng:

```text
code_search -> code_read -> xác minh symbol/caller hiện hành
             -> reproduction
             -> thay đổi nhỏ nhất
             -> code_search -> code_read -> xác minh lại
```

Nếu chạm daemon/bridge, phải giữ:

```text
FileService boundary
trusted project scope
bounded frame/request/response
bounded timeout and concurrency
one daemon-owned CodeCache
no stale fallback after refresh failure
safe socket ownership/cleanup
```

Không mở `code_search` vào daemon chỉ để làm cho một checklist đầy đủ hơn. Chỉ mở khi product contract thật sự yêu cầu search và read dùng chung daemon transport.

## 6. Nếu tương lai cần daemon-side `code_search`

Đây là workstream riêng, không thuộc final gate hiện tại. Khi mở lại, cần một revision/plan mới với:

```text
bounded SearchRequest transport
trusted project scope for search
shared code_search::search domain path
live search metadata handoff
path/start_line/end_line/sha256 preservation
code_read request through same daemon
cross-project search/read isolation
```

Acceptance khi đó phải dùng process thật:

```text
client A -> daemon code_search
       <- live path/start_line/end_line/sha256
client B/A -> daemon code_read
       <- bounded content/checksum/range
```

Không hard-code search result hoặc biến Phase 5 stdio evidence thành daemon evidence.

## 7. Evidence report format sau khi đóng Phase 6

Report nên giữ bảng cuối cùng:

```text
Phase 5 in-process MCP: PASS
Phase 5 MCP stdio code_search -> code_read: PASS
Phase 6 daemon unit/protocol: PASS — 3 tests
Phase 6 daemon + two independent clients: PASS — 1 process test
Phase 6 shared cache hit/miss: PASS — one miss, one hit
Phase 6 project isolation: PASS
Phase 6 restart/cold cache: PASS
Phase 6 malformed/oversized frame: PASS
Phase 6 timeout subprocess: PASS
Phase 6 forced-kill recovery: PASS
Phase 6 daemon-side code_search: NOT OPENED by contract
HTTP: OUT OF SCOPE
persistent/distributed cache: OUT OF SCOPE
HA: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Nếu report gọi “overall Phase 6” là `PARTIAL`, phải ghi rõ đó chỉ là do một người đọc mong đợi daemon-side `code_search`, không phải do failure trong scoped `code_read` daemon contract.

## 8. Definition of Done

Scoped Phase 6 được đóng khi:

```text
1. Một daemon process thật sở hữu một Arc<CodeCache.
2. Hai client process độc lập dùng cùng Unix socket.
3. Client A warm và client B hit cùng project/path.
4. Hit/miss counter chứng minh shared owner.
5. Project isolation và caller override rejection PASS.
6. Malformed/oversized frame PASS.
7. Timeout subprocess PASS.
8. Forced-kill recovery PASS.
9. SIGTERM/socket cleanup PASS.
10. Restart cold-cache/current-content PASS.
11. FileService/shared domain/bounded limits không bị bypass.
12. Phase 5 regression vẫn PASS.
13. Daemon-side code_search được ghi rõ NOT OPENED, không bị claim ngầm.
14. HTTP, persistent/distributed cache, HA, remote CI và production SLO không bị claim.
```

## 9. Handoff

Phase 6 bàn giao:

```text
scoped daemon-owned CodeCache
cross-process code_read bridge
shared hit/miss evidence
project isolation
bounded Unix IPC
restart/reconnect/failure semantics
socket lifecycle and cleanup
```

Kết luận cuối:

```text
Phase 6 scoped code_read daemon acceptance: PASS
Phase 6 cross-process shared-cache acceptance: PASS
Phase 6 daemon-side code_search: NOT OPENED
```

Nếu cần daemon-side search về sau, mở một workstream mới với contract và acceptance riêng; không hồi tố thay đổi phạm vi của Phase 6 hiện tại.
