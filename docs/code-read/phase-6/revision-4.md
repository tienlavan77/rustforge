# Code Read Phase 6 — Revision 4: Hướng dẫn hoàn tất acceptance cross-process

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-3.md`  
> Trạng thái: **ACCEPTANCE GUIDE — PHASE 6 VẪN PARTIAL**

## 1. Kết luận từ report

Revision 3 đã harden local daemon contract:

```text
bounded process-local hit/miss counters
restricted stats operation
non-empty bounded request ID
oversized-frame draining
SIGTERM + Ctrl-C shutdown
endpoint cleanup
```

Validation hiện tại:

```text
cargo test --lib modules::tools::code_read_daemon ...
3 passed, 0 failed, 0 ignored

cargo check --all-targets: PASS
cargo fmt --check: PASS
git diff --check: PASS
```

Nhưng report vẫn phân loại Phase 6 là `PARTIAL` vì chưa có evidence process boundary thật:

```text
three-process harness: NOT VERIFIED
cross-process cache-hit measurement: NOT VERIFIED
project A/B live isolation: NOT VERIFIED
restart/reconnect subprocess evidence: NOT VERIFIED
malformed/oversized/timeout subprocess evidence: NOT VERIFIED
live code_search -> code_read daemon handoff: NOT VERIFIED
```

`stats` chỉ là measurement seam; không được coi là bằng chứng cache hit nếu chưa chạy hai client process độc lập cùng một daemon.

## 2. Mục tiêu Revision 4

Hoàn tất acceptance bằng test thật:

```text
daemon process D owns one Arc<CodeCache>
client process A connects to D
client process B connects to D
A warms (project_id, path)
B reads the same key
stats proves one daemon-owned miss followed by a hit
```

Sau đó kiểm tra isolation, restart, malformed frame, timeout và handoff search/read theo đúng scope mà daemon đang expose.

Không mở HTTP, persistent cache, distributed cache, HA, remote CI hoặc production SLO.

## 3. Quy tắc trước khi sửa test/code

Dùng workflow lặp bắt buộc:

```text
code_search -> code_read -> locate daemon/bridge/stats/test symbols
             -> code_search -> code_read -> trace CLI and lifecycle callers
             -> implement smallest acceptance harness
             -> code_search -> code_read -> verify changed symbols/callers/tests
```

`code_search` kết quả chỉ là location evidence; dùng `code_read` để kiểm tra source thực tế, checksum và line range trước khi chỉnh. Nếu MCP search unavailable, ghi limitation rõ ràng và chỉ dùng fallback hẹp.

Không đổi production behavior nếu chưa có reproduction hoặc acceptance requirement cụ thể.

## 4. Harness ba process bắt buộc

### 4.1. Fixture setup

Tạo disposable fixture qua boundary hiện hành:

```text
project A với src/shared.rs = content A
project B với src/shared.rs = content B
trusted project metadata/database
unique Unix socket
```

Mỗi project dùng cùng relative path nhưng khác content/checksum. Source ghi qua `FileService`; không tạo kết quả đọc bằng raw filesystem rồi dùng làm expected transport result.

### 4.2. Start daemon thật

Dùng CLI đã được report ghi nhận:

```text
forgerust mcp daemon --project-id <trusted-project> --socket <socket>
```

Assert:

```text
child tồn tại
socket ready trong bounded timeout
socket permission đúng policy
stderr/stdout không làm hỏng protocol
```

Dùng cleanup guard để daemon không bị orphan. Startup timeout phải làm test fail/block rõ ràng, không retry vô hạn.

### 4.3. Start hai client process thật

Mỗi client phải là OS subprocess riêng, kết nối cùng socket daemon:

```text
client A -> bridge --socket ... --request ...
client B -> bridge --socket ... --request ...
```

Không coi hai lời gọi helper trong cùng test process là hai client process. Nếu CLI `bridge` chỉ thực hiện một request rồi thoát, chạy nó hai lần với hai child process và giữ daemon sống giữa hai request.

## 5. Chứng minh shared cache bằng `stats`

### 5.1. Baseline

Đọc stats trước khi warm:

```text
stats_before = daemon stats
```

Nếu stats protocol yêu cầu trusted project context, gửi đúng context; không cho caller đọc thông tin project khác.

### 5.2. Warm từ client A

```text
client A -> code_read(project A, src/shared.rs)
```

Assert response:

```text
content/checksum đúng project A
request thành công
```

Đọc stats sau request:

```text
misses tăng đúng theo contract
hits không bị giả định nếu implementation có preloading khác
```

### 5.3. Hit từ client B

```text
client B -> code_read(project A, src/shared.rs)
```

Đọc stats lần nữa và assert theo implementation contract:

```text
hits tăng
không có miss mới cho cùng cache key, nếu không có invalidation/TTL event
response content/checksum vẫn đúng
```

Nếu counter semantics cho phép nhiều misses do race, test phải serialize A trước B hoặc assert bounded range rõ ràng. Không dùng equality mơ hồ để che race.

Stats không được trả raw content, absolute root, credentials hoặc cache internals nhạy cảm.

## 6. Project isolation acceptance

Tạo cùng relative path ở hai project:

```text
A/src/shared.rs -> content A, sha A
B/src/shared.rs -> content B, sha B
```

Sequence:

```text
A warm project A
B read project B
A read project A again
```

Assert:

```text
B nhận content/checksum B, không phải A
A vẫn nhận content/checksum A
cache key bao gồm project_id
caller project override khác trusted context -> project_context_mismatch
stats của A không bị dùng làm bằng chứng cho B
```

Test traversal, absolute path và missing path qua client process thật. Error phải bounded và không leak filesystem root.

## 7. Restart/reconnect acceptance

```text
1. Start daemon D1.
2. Client A đọc file và warm cache.
3. Gửi SIGTERM hoặc shutdown theo contract.
4. Assert D1 exit bounded và socket cleanup đúng policy.
5. Start daemon D2 cùng endpoint hợp lệ.
6. Client B reconnect.
7. Đọc lại file.
8. Assert content/checksum đúng qua FileService.
```

Expected:

```text
D2 có cache process-local mới
D2 cold miss là expected
không claim persistent cache
client không nhận response stale từ D1
```

Test daemon unavailable trước khi connect và daemon bị kill giữa request. Phân loại failure chính xác; không biến forced kill thành graceful shutdown PASS.

## 8. Malformed frame và timeout subprocess

Gửi qua socket thật:

```text
invalid JSON
unknown version
missing request_id
empty request_id
unknown operation
frame vượt 64 KiB
invalid project context
```

Assert:

```text
bounded error code/message
one bad client không làm daemon chết ngoài contract
other client vẫn có thể request
không allocate unbounded input
```

Timeout phải chạy qua process boundary thật. Nếu cần test-only delay seam, seam phải bounded, không làm thay đổi normal path và được report riêng.

## 9. Live search-to-read handoff

Chỉ làm phần này nếu daemon/bridge đã expose `code_search`:

```text
client A -> code_search(unique fixture symbol)
       <- live path/start_line/end_line/sha256
client B hoặc A -> code_read bằng chính metadata đó
       <- bounded content/checksum/range
```

Không hard-code path, line number, checksum hoặc source excerpt. Nếu daemon hiện chỉ expose `code_read`, ghi:

```text
code_read daemon transport: verified/unverified
code_search -> code_read through daemon: NOT OPENED
```

Không mở rộng scope chỉ để biến report thành PASS.

## 10. Validation commands

Giữ regression suite:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Chạy exact cross-process target sau khi xác định tên thực tế:

```text
cargo test --test <verified_daemon_process_target> --no-fail-fast -- --nocapture --test-threads=1
```

Nếu chưa có target ba process, thêm harness nhỏ nhất ở CLI/IPC boundary; không thay thế bằng unit test của handler.

## 11. Evidence classification

Report sau Revision 4 phải tách rõ:

```text
Phase 6 daemon unit/protocol: PASS/PARTIAL
Phase 6 one daemon + one client: PASS/PARTIAL
Phase 6 one daemon + two clients: PASS/NOT VERIFIED
Phase 6 shared cache hit via stats: PASS/NOT VERIFIED
Phase 6 project A/B isolation: PASS/FAIL/NOT VERIFIED
Phase 6 restart/reconnect: PASS/FAIL/NOT VERIFIED
Phase 6 malformed/oversized frame: PASS/FAIL/NOT VERIFIED
Phase 6 timeout subprocess: PASS/FAIL/NOT VERIFIED
Phase 6 daemon search -> read handoff: PASS/NOT OPENED/NOT VERIFIED
HTTP: OUT OF SCOPE
persistent/distributed cache: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Tổng classification:

```text
PASS    -> daemon thật + hai client process thật + shared cache hit + isolation + required lifecycle evidence
PARTIAL -> local daemon slice hoặc single-client evidence còn thiếu một acceptance gap
FAIL    -> test process thật chạy và assertion thất bại
BLOCKED -> thiếu prerequisite rõ ràng
```

Không gọi Phase 6 PASS chỉ vì:

```text
3 unit tests PASS
Phase 5 stdio PASS
stats operation tồn tại
hai response có cùng content
```

## 12. Definition of Done

Revision 4 hoàn tất khi:

```text
1. Daemon thật được start/ready/stop trong bounded timeout.
2. Hai client OS process thật cùng dùng một daemon.
3. Daemon là owner duy nhất của Arc<CodeCache>.
4. Client A warm rồi client B hit cùng project/path.
5. Stats chứng minh hit/miss theo semantics đã định nghĩa.
6. Project A/B cùng relative path không leak dữ liệu.
7. Trusted project override bị reject.
8. Restart/reconnect và cache-cold semantics được kiểm tra.
9. Malformed, oversized và timeout subprocess được kiểm tra.
10. Live search-to-read handoff được test nếu daemon expose cả hai operation.
11. Socket cleanup, stderr/stdout và secret redaction được kiểm tra.
12. Phase 5 regression vẫn PASS.
13. Report tách local, subprocess, cross-process, HTTP và remote evidence.
```

## 13. Kết luận/handoff

Theo report hiện tại, Phase 6 chưa được đóng:

```text
local daemon/bridge slice: IMPLEMENTED
protocol unit: PASS — 3 tests
cross-process shared-cache: NOT VERIFIED
overall Phase 6: PARTIAL
```

Sau khi Definition of Done đạt, cập nhật report bằng exact command/counts và ghi:

```text
Phase 6 cross-process shared-cache acceptance: PASS
```

Nếu chỉ hoàn thành một phần, giữ `PARTIAL` và liệt kê gap còn lại. Không claim HTTP, persistent/distributed cache, HA, remote CI hoặc production SLO.
