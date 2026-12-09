# Code Read Phase 5 — Revision 3: Đánh giá khả năng nghiệm thu MCP thực tế

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-5/revision-2.md`  
> Trạng thái: **MCP STDIO SKILLS WORKFLOW ĐÃ PASS; CODE_READ RUNTIME HANDOFF CHƯA ĐƯỢC CLAIM**

## 1. Kết luận từ report

Hiện tại Phase 5 mới có evidence ở targeted in-process scope:

```text
cargo check --all-targets                 PASS (existing warnings only)
cargo fmt --check                         PASS
cargo test --lib mcp::server ...          PASS — 9 passed, 0 failed, 0 ignored
git diff --check                          PASS
```

Implementation contract đã được ghi nhận:

```text
tools/list -> code_search + code_read descriptors
tools/call code_search -> shared SearchRequest -> code_search::search
tools/call code_read   -> trusted session project_id -> read_with_cache
                         -> FileService + session-owned Arc<CodeCache>
```

Nhưng report chưa có evidence cho:

```text
MCP server/process runtime thực tế
initialize/list/call qua stdio
client/server protocol framing
process lifecycle và shutdown
multiple requests qua cùng session/server cache
```

Vì vậy câu trả lời được cập nhật: **đã có nghiệm thu runtime MCP CLI stdio cho skills workflow**, nhưng chưa thể gọi toàn bộ Phase 5 code-read runtime acceptance là PASS. Targeted in-process MCP vẫn PASS; subprocess/stdio skills workflow đã PASS; riêng `code_search -> code_read` handoff qua process thật vẫn chưa được claim.

## 2. Mục tiêu Revision 3

Bổ sung evidence runtime thực tế cho MCP surface mà không mở HTTP hoặc daemon bridge:

```text
start MCP stdio/server process
  -> send initialize
  -> verify capabilities
  -> send tools/list
  -> verify code_search/code_read exactly once
  -> send tools/call code_search
  -> consume bounded result
  -> send tools/call code_read
  -> verify path/start_line/end_line/sha256 handoff
  -> send second code_read range
  -> verify same process/session behavior
  -> shutdown cleanly
```

Revision 3 là validation/acceptance revision. Không thay đổi domain/cache semantics nếu runtime test chỉ thiếu.

## 3. Phạm vi nghiệm thu

### 3.1. Bắt buộc

- Xác định executable/entrypoint chính xác của MCP stdio server.
- Khởi động process thật bằng cách được project hỗ trợ.
- Gửi protocol messages đúng framing mà server thực tế yêu cầu.
- Kiểm tra `initialize` response và advertised capabilities.
- Kiểm tra `tools/list` có đúng `code_search` và `code_read`, không duplicate.
- Gọi `code_search` với project scope hợp lệ.
- Dùng `path`, `start_line`, `end_line`, `sha256` từ search result để gọi `code_read`.
- Gọi range thứ hai trên cùng file/session để kiểm tra full-file/cache path.
- Kiểm tra lỗi invalid input, traversal/excluded path, unknown tool và project mismatch.
- Xác nhận process exit/shutdown không treo và stderr không leak source/secrets.
- Ghi rõ in-process và subprocess/stdio evidence riêng nhau.

### 3.2. Ngoài phạm vi

```text
HTTP MCP tests
cross-process daemon/bridge shared cache -> Phase 6
SourceWatcher rename/index publication
remote CI
production SLO
sửa unrelated local mutation fixture failures nếu không do Phase 5 diff
```

Không dùng HTTP test để thay thế stdio evidence. Không dùng unit test để claim process lifecycle.

## 4. Quy trình nghiệm thu runtime

### 4.1. Locate entrypoint trước khi chạy

Dùng workflow bắt buộc:

```text
code_search -> code_read -> identify MCP bootstrap/stdio entrypoint
             -> code_search -> code_read -> verify tests/dispatcher
```

Không đoán binary name, command flag hoặc protocol framing. Xác định từ source/config/test hiện hành:

```text
binary/package name
stdio vs socket mode
required environment variables
project/session bootstrap
database/fixture prerequisites
message framing
shutdown signal
```

Nếu MCP server cần interactive authentication hoặc external service, không giả lập PASS. Ghi rõ prerequisite và trạng thái blocked/unverified.

### 4.2. Initialize và tools/list

Acceptance phải assert response thực tế:

```text
initialize -> valid protocol response
capabilities -> tool capability advertised correctly
tools/list -> code_search exactly once
             code_read exactly once
             schemas are present and bounded
```

Kiểm tra protocol error nếu request malformed hoặc method/tool unknown. Không chỉ kiểm tra process khởi động thành công.

### 4.3. `code_search -> code_read` runtime handoff

Luồng phải dùng dữ liệu thật từ response trước:

```text
1. tools/call code_search.
2. Chọn result thuộc trusted project scope.
3. Đọc path/start_line/end_line/sha256 từ result.
4. Gửi tools/call code_read bằng chính các field đó.
5. Assert response path, line range, total_lines, checksum và content bounded.
6. Gọi range khác trên cùng file/session.
```

Không hard-code checksum hoặc source excerpt để tạo test giả. Nếu search không trả result, report phải ghi nguyên nhân và không claim handoff PASS.

### 4.4. Scope/isolation runtime

Nếu runtime contract hỗ trợ nhiều project/session, kiểm tra:

```text
project A không đọc path của project B
caller project_id override bị reject hoặc trusted context thắng
path traversal/excluded path trả bounded error
```

Nếu stdio process chỉ có một trusted project context, ghi rõ limitation; không claim cross-project isolation từ một request đơn.

### 4.5. Cache/session behavior

Trong cùng MCP process/session:

```text
request code_read range A
request code_read range B cùng file
```

Kết quả phải chứng minh request đi qua server-aware path đã đăng ký, nhưng không cần expose cache internals trong protocol. Không claim cross-process sharing từ một process.

Nếu cần xác minh cùng cache instance, dùng server-side instrumentation/test seam không làm lộ raw source và ghi rõ đó là in-process evidence.

## 5. Failure và shutdown acceptance

Phải ghi nhận chính xác:

```text
process start failure
missing environment/database prerequisite
malformed JSON/protocol request
unknown method/tool
invalid schema/input
FileService/path error
context mismatch
server stderr leak
hung shutdown/child process
non-zero exit
```

Không chuyển lỗi thành PASS chỉ vì tool list xuất hiện. Không nuốt child-process timeout. Nếu nghiệm thu cần timeout, timeout phải bounded và report ghi actual status/signal/stderr đã redact.

Không ghi raw source, token, password, `DATABASE_URL`, Authorization header hoặc absolute project root vào report/log.

## 6. Tests/commands cần chạy

Sau khi locate đúng entrypoint, dùng command thực tế của project. Không hard-code command chưa được xác minh. Validation nền tảng:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Runtime command phải ghi exact:

```text
binary/command
environment prerequisites (không ghi secrets)
input message sequence
process exit/status
observed responses
```

Nếu có test target stdio đã tồn tại, chạy target đó thay vì tự viết driver mới. Nếu chưa có, thêm test harness nhỏ nhất ở boundary MCP, không bypass dispatcher và không đọc filesystem trực tiếp.

## 7. Evidence classification

Report sau nghiệm thu phải tách riêng:

```text
MCP in-process unit: 9 passed, 0 failed, 0 ignored
MCP subprocess/stdio: PASS/FAIL/BLOCKED/NOT VERIFIED
HTTP: NOT OPENED
cross-process daemon: NOT OPENED
ignored tests
local mutation fixture failures
full all-targets
remote CI
production SLO
```

Local mutation suite có `Unavailable` failures phải ghi riêng, không gộp vào code-read MCP PASS nếu fixture failure không thuộc registration/dispatch diff.

Chỉ gọi Phase 5 runtime acceptance `PASS` khi:

```text
process thật đã chạy
initialize/list/call đã được gửi và kiểm tra
code_search -> code_read handoff đã dùng result thật
shutdown/lifecycle đã được quan sát
không có failure bị bỏ qua
```

Nếu không đạt, dùng classification chính xác:

```text
BLOCKED       -> thiếu prerequisite rõ ràng, chưa thể chạy
FAIL          -> đã chạy nhưng runtime assertion thất bại
NOT VERIFIED  -> chưa chạy đủ evidence
PARTIAL       -> in-process PASS nhưng stdio còn thiếu/fail
```

## 8. Definition of Done

Revision 3 hoàn tất khi:

```text
1. MCP entrypoint/command/framing được xác minh từ source hiện hành.
2. Runtime process đã được khởi động hoặc limitation được ghi rõ.
3. initialize và tools/list được kiểm tra trên process thật.
4. code_search runtime trả result thật.
5. code_read runtime consume path/start_line/end_line/sha256 từ result đó.
6. Ít nhất một range thứ hai được kiểm tra trong cùng session/process.
7. Trusted project scope, invalid input và bounded errors được kiểm tra ở mức đã claim.
8. Shutdown/exit/timeout behavior được ghi nhận.
9. In-process, stdio, HTTP và cross-process evidence không bị trộn.
10. Không leak source/secrets/path internals trong diagnostics.
11. Không claim HTTP, daemon bridge, remote CI hoặc production SLO.
12. Report giữ đúng classification cho local mutation failures và ignored tests.
```

## 9. Cập nhật report

### Nếu stdio runtime PASS

Thêm section với exact command/status:

```text
## Phase 5 Revision 3 runtime acceptance

MCP stdio process was started using <verified entrypoint>.
initialize, tools/list, code_search and code_read were exercised through the real protocol.
The code_search -> code_read handoff consumed path/start_line/end_line/sha256 from a live search result.
A second range was read in the same process/session.
Shutdown completed with the recorded status.
In-process and stdio evidence are reported separately.
HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
```

### Nếu chưa nghiệm thu được

Ghi:

```text
## Phase 5 Revision 3 runtime status

In-process MCP registration remains PASS: 9 passed, 0 failed, 0 ignored.
Subprocess/stdio runtime acceptance is NOT VERIFIED/BLOCKED because <specific prerequisite or missing evidence>.
No HTTP, daemon, remote CI or production SLO claim is made.
```

Không gọi Phase 5 full PASS khi chỉ có in-process evidence.
