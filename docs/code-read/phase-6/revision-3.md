# Code Read Phase 6 — Revision 3: Hoàn tất acceptance daemon/bridge

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-2.md`  
> Trạng thái: **IMPLEMENTATION ACCEPTANCE GUIDE — PHASE 6 ĐANG PARTIAL**

## 1. Kết luận từ report

Revision 2 đã có bounded local Unix IPC slice:

```text
forgerust mcp daemon --project-id <id> --socket <socket>
forgerust mcp bridge --project-id <id> --socket <socket> --request '<json>'
```

Đã implement:

```text
one daemon-owned Arc<CodeCache>
newline-framed JSON protocol
64 KiB maximum frame
16 concurrent client handlers
10-second request deadline
trusted project validation
caller scope override rejection
FileService + read_with_cache
stale socket cleanup
owner-only Unix socket permissions
Ctrl-C endpoint cleanup
bounded public error names
```

Evidence hiện tại:

```text
cargo test --lib modules::tools::code_read_daemon ...
2 passed, 0 failed, 0 ignored

cargo check --all-targets: PASS
cargo fmt: PASS
git diff --check: PASS
```

Nhưng report phân loại đúng là **PARTIAL**. Các acceptance gap còn lại:

```text
one daemon + two independent clients thật
cache-hit sharing measurement
restart/reconnect
malformed-frame subprocess test
timeout subprocess test
live code_search -> code_read daemon handoff
```

Revision 3 hướng dẫn hoàn tất các gap này. Không mở HTTP, persistent/distributed cache, HA, remote CI hoặc production SLO.

## 2. Mục tiêu Revision 3

Chứng minh process boundary thật:

```text
daemon process
  owns one Arc<CodeCache>

client process A ─┐
client process B ─┴─> Unix socket daemon
```

Sau Revision 3, acceptance target phải phân biệt được:

```text
protocol unit PASS
single daemon/client PASS
multi-process shared owner PASS
restart/reconnect PASS
code_search -> code_read through daemon PASS
```

Không được gọi hai request trong cùng process là cross-process evidence.

## 3. Workflow bắt buộc trước khi chỉnh code/test

Tiếp tục dùng workflow lặp:

```text
code_search -> code_read -> đọc daemon entrypoint/handler/request types
             -> code_search -> code_read -> đọc CLI daemon/bridge caller
             -> code_search -> code_read -> đọc CodeCache/read_with_cache tests
             -> sửa tối thiểu
             -> code_search -> code_read -> verify symbol/caller/test mới
```

Các điểm phải xác minh từ source hiện hành:

```text
src/modules/tools/code_read_daemon.rs
src/cli/commands/mcp.rs
src/cli/command.rs
src/main.rs / bootstrap entrypoint
src/modules/tools/code_read.rs
src/modules/files/service.rs
test target hiện có cho daemon/bridge
```

Không đoán JSON field, socket lifecycle, process command hoặc trusted project policy từ tài liệu cũ nếu source hiện tại đã thay đổi.

## 4. Xây acceptance harness ba process

### 4.1. Fixture

Tạo disposable fixture với:

```text
project A
project B
project-relative source có cùng path nhưng content/checksum khác
một database/schema theo Settings hiện hành
một Unix socket path riêng, owner-only
```

Source phải được tạo qua production `FileService` boundary. Nếu cần search result, index bằng production path được test contract hỗ trợ; không tự fabricate `SearchResponse` trong acceptance test.

### 4.2. Khởi động daemon thật

Dùng đúng CLI hiện hành:

```text
forgerust mcp daemon --project-id <trusted-project> --socket <socket>
```

Kiểm tra:

```text
child process đã start
socket xuất hiện đúng path
permission/owner đúng policy
daemon chưa nhận request trước ready
stdout/stderr không trộn protocol hoặc secret
```

Mỗi test phải có bounded startup timeout và cleanup. Nếu daemon không ready, test phải fail/block rõ ràng, không retry vô hạn.

### 4.3. Hai client process độc lập

Không gọi bridge helper hai lần trong cùng test process rồi claim hai clients nếu helper chỉ là function call. Acceptance phải tạo hai child process độc lập hoặc một harness chứng minh rõ hai OS process riêng:

```text
client A -> bridge request
client B -> bridge request
```

Hai client cùng kết nối một socket daemon. Cả hai phải gửi trusted context hợp lệ và nhận response đúng request ID.

## 5. Cache shared-owner acceptance

### 5.1. Warm/read sequence

```text
1. Client A đọc (project A, src/shared.rs).
2. Xác nhận response có content/checksum đúng.
3. Client B đọc cùng (project A, src/shared.rs).
4. Xác nhận response giống nhau và request đi qua cùng daemon.
```

Để chứng minh cache hit, ưu tiên một test-only counter/diagnostic seam an toàn ở daemon:

```text
FileService read count hoặc bounded cache hit/miss counter
```

Counter không được log raw source, path tuyệt đối, credentials hoặc nội dung file. Nếu chưa có seam đo hit, chỉ claim:

```text
same-daemon cross-process response PASS
cache-hit measurement NOT VERIFIED
```

Không suy ra cache hit chỉ vì response giống nhau.

### 5.2. Project isolation

Dùng cùng relative path nhưng khác project:

```text
project A/src/shared.rs -> content A, checksum A
project B/src/shared.rs -> content B, checksum B
```

Sequence:

```text
client A warm project A
client B read project B
```

Assert:

```text
B không nhận content/checksum của A
cache key giữ project_id
caller project_id khác trusted context -> project_context_mismatch
FileService root confinement vẫn được áp dụng
```

## 6. Live `code_search -> code_read` qua daemon

Nếu daemon/bridge expose cả hai operation, test phải dùng live result:

```text
client A -> code_search(query unique fixture symbol)
       <- path/start_line/end_line/sha256 thật
client A -> code_read bằng đúng metadata trên
       <- bounded content/checksum/range
```

Không hard-code:

```text
path
line numbers
sha256
source excerpt
```

Nếu architecture hiện tại chỉ daemonize `code_read`, không được giả vờ gọi đây là full live handoff. Khi đó ghi rõ:

```text
code_read daemon transport: PASS/PARTIAL
code_search -> code_read daemon handoff: NOT OPENED
```

Không mở rộng daemon scope ngoài kế hoạch chỉ để làm status xanh.

## 7. Restart và reconnect

### 7.1. Daemon restart

```text
1. Start daemon D1.
2. Client A đọc và warm cache.
3. Stop D1 bounded.
4. Start daemon D2 trên endpoint hợp lệ.
5. Client B reconnect.
6. Đọc lại cùng file.
```

Expected contract hiện tại:

```text
cache D1 mất sau restart
D2 cold miss là expected
content/checksum vẫn đúng qua FileService
client không dùng response cũ từ D1
```

Không claim persistence vì persistent cache ngoài scope.

### 7.2. Connection failure

Test:

```text
socket không tồn tại
daemon bị kill giữa request
daemon đóng listener
client timeout
```

Assert:

```text
bounded daemon_unavailable/timeout/protocol error
không panic
không hang vô hạn
không false success
không leak socket path tuyệt đối hoặc secret
```

## 8. Malformed frame và timeout subprocess

Các test phải đi qua process thật, không chỉ gọi parser function:

```text
invalid JSON line
unknown protocol version
frame đúng/ vượt 64 KiB
missing request_id
unknown operation
invalid project context
request giữ connection quá deadline
```

Assert error name/code bounded theo protocol contract. Frame lỗi không làm daemon chết ngoài policy đã định nghĩa; một client lỗi không làm hỏng các client khác.

Nếu timeout được tạo bằng fault seam, seam phải chỉ dành cho test, bounded và không làm thay đổi production success path.

## 9. Shutdown và cleanup

Mỗi test phải:

```text
stop accepting new work
close clients
stop daemon bằng signal/EOF theo contract
wait bounded
assert exit status
assert socket cleanup hoặc stale endpoint policy
redact stderr trước khi report
```

Không để process orphan. Không dùng `kill -9` làm bằng chứng graceful shutdown; chỉ dùng forced kill trong failure/restart test và ghi đúng classification.

## 10. Validation commands

Giữ toàn bộ regression evidence của Phase 5 và daemon unit:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Chạy thêm test target cross-process đã xác minh:

```text
cargo test --test <verified_code_read_daemon_process> --no-fail-fast -- --nocapture --test-threads=1
```

Nếu một target chưa tồn tại, ghi `NOT VERIFIED`; không thay bằng unit test rồi claim process acceptance.

## 11. Evidence classification

Report sau Revision 3 phải tách:

```text
Phase 5 in-process: PASS
Phase 5 MCP stdio: PASS
Phase 6 daemon unit/protocol: PASS/PARTIAL
Phase 6 one daemon + one client: PASS/PARTIAL
Phase 6 one daemon + two clients: PASS/NOT VERIFIED
Phase 6 cache-hit measurement: PASS/NOT VERIFIED
Phase 6 project isolation: PASS/FAIL
Phase 6 restart/reconnect: PASS/FAIL/NOT VERIFIED
Phase 6 malformed-frame/timeout subprocess: PASS/FAIL/NOT VERIFIED
Phase 6 code_search -> code_read through daemon: PASS/NOT VERIFIED
HTTP: OUT OF SCOPE
persistent/distributed cache: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Classification tổng thể:

```text
PASS    -> daemon thật, hai client process thật, shared owner/isolation và required failure flows đã verified
PARTIAL -> daemon local slice PASS nhưng một hoặc nhiều acceptance gap còn lại
FAIL    -> runtime assertion đã chạy và thất bại
BLOCKED -> thiếu prerequisite rõ ràng
```

Không đổi `PARTIAL` thành `PASS` chỉ vì:

```text
2 daemon unit tests PASS
Phase 5 stdio PASS
hai requests trả cùng content
```

## 12. Definition of Done

Phase 6 Revision 3 hoàn tất khi:

```text
1. Một daemon process thật được start và stop bounded.
2. Hai client OS process thật cùng kết nối một daemon.
3. Daemon là owner duy nhất của Arc<CodeCache>.
4. Cache hit/miss sharing được đo bằng safe evidence hoặc được ghi NOT VERIFIED.
5. Cross-project same-relative-path isolation PASS.
6. Trusted project override rejection PASS.
7. Live code_search -> code_read handoff qua daemon PASS nếu scope expose cả hai.
8. Restart/reconnect và cache-cold semantics PASS.
9. Malformed frame, oversized frame và timeout subprocess PASS.
10. Một client lỗi không làm daemon/client khác hỏng ngoài contract.
11. Shutdown/endpoint cleanup PASS.
12. Không bypass FileService, shared domain hoặc bounded limits.
13. Report tách Phase 5, Phase 6 và các scope ngoài phạm vi.
```

## 13. Handoff

Theo report hiện tại, Phase 6 vẫn ở trạng thái:

```text
daemon/bridge: implemented local slice
cross-process shared-cache: PARTIAL / NOT VERIFIED
```

Sau khi Definition of Done đạt mới ghi:

```text
Phase 6 cross-process shared-cache acceptance: PASS
```

HTTP, persistent/distributed cache, HA, remote CI và production SLO vẫn không được suy ra từ Phase 6 local Unix IPC evidence.
