# Code Read Phase 5 — Revision 4: Hoàn tất runtime acceptance qua MCP CLI stdio

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-5/revision-3.md`  
> Trạng thái: **IMPLEMENTATION/TESTING GUIDE — HOÀN TẤT GAP `code_search -> code_read` QUA STDIO**

## 1. Mục tiêu

Revision 3 đã chứng minh MCP CLI stdio chạy thật cho workflow skills:

```text
skills_discover -> skills_load
```

Revision 4 hoàn tất Phase 5 bằng cách kiểm tra đúng workflow Code Read qua subprocess thật:

```text
initialize
  -> tools/list
  -> tools/call code_search
  -> lấy path/start_line/end_line/sha256 từ kết quả thật
  -> tools/call code_read
  -> kiểm tra excerpt/checksum/range
  -> đọc range thứ hai trong cùng process
  -> EOF shutdown
```

Không dùng checksum, path hoặc source excerpt hard-code để thay thế kết quả của `code_search`.

## 2. Acceptance boundary

### Trong phạm vi

- Binary thật `forgerust mcp-server`.
- JSON-RPC/MCP stdio framing thực tế của project.
- `initialize` và `tools/list`.
- `code_search` dispatch qua shared `SearchRequest -> code_search::search`.
- `code_read` dispatch qua trusted project context và `read_with_cache`.
- Handoff live của `path`, `start_line`, `end_line`, `sha256`.
- FileService boundary và bounded response.
- Project isolation/context mismatch.
- Invalid path, invalid range, checksum mismatch và missing-file behavior.
- Hai hoặc nhiều request `code_read` trong cùng process/session.
- EOF/shutdown/exit status.
- Không leak source/secrets/absolute root trong diagnostics.

### Ngoài phạm vi

```text
HTTP
cross-process daemon/bridge cache sharing -> Phase 6
persistent cache
SourceWatcher publication/rename
remote CI
production SLO
```

Không dùng in-process test để claim subprocess. Không dùng skills workflow để claim `code_search -> code_read`.

## 3. Xác định entrypoint và harness hiện hành

Entry point phải được xác minh từ source/test hiện hành, không đoán command:

```text
Command::new(env!("CARGO_BIN_EXE_forgerust"))
    .arg("mcp-server")
```

Harness stdio cần giữ các invariant sau:

```text
stdin  -> newline-delimited JSON-RPC requests
stdout -> newline-delimited JSON-RPC responses only
stderr -> diagnostics, không trộn vào protocol
child  -> kill_on_drop hoặc timeout bounded
EOF    -> process exit được kiểm tra
```

Nếu test dùng disposable database/project root, fixture phải tạo project và source qua production boundary phù hợp. Không đọc source bằng raw filesystem để giả lập kết quả `code_read` của project.

## 4. Test flow bắt buộc

### 4.1. Bootstrap

Gửi tối thiểu:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"code-read-stdio","version":"1"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
```

Assert:

```text
response JSON-RPC hợp lệ
capabilities.tools có mặt và đúng policy
catalog có code_search đúng một lần
catalog có code_read đúng một lần
input schemas có bounds tương ứng domain
```

Nếu server contract dùng protocol version khác, lấy version từ source/test hiện hành và ghi exact value trong report.

### 4.2. Gọi `code_search`

Tạo source fixture trong trusted project, sau đó gửi request hợp lệ:

```json
{
  "jsonrpc":"2.0",
  "id":3,
  "method":"tools/call",
  "params":{
    "name":"code_search",
    "arguments":{
      "query":"<unique fixture symbol>",
      "limit":10
    }
  }
}
```

Assert:

```text
result không phải protocol error
result có hit thuộc trusted project
hit có path
hit có start_line/end_line nếu contract search trả range
hit có sha256 nếu contract search trả checksum
hit không chứa source ngoài response contract
```

Nếu search index cần setup riêng, phải chạy production indexing path hoặc dùng fixture/index state được test contract hỗ trợ. Không tự tạo search result giả trong harness.

### 4.3. Handoff sang `code_read`

Lấy trực tiếp các field từ hit đã nhận:

```text
path         = hit.path
start_line   = hit.start_line
end_line     = hit.end_line
sha256       = hit.sha256
```

Sau đó gửi:

```json
{
  "jsonrpc":"2.0",
  "id":4,
  "method":"tools/call",
  "params":{
    "name":"code_read",
    "arguments":{
      "path":"<path from search result>",
      "start_line":"<start_line from search result>",
      "end_line":"<end_line from search result>",
      "expected_sha256":"<sha256 from search result>"
    }
  }
}
```

Các giá trị phải dùng đúng kiểu/schema thực tế; placeholder trên chỉ mô tả flow.

Assert response:

```text
result thành công
project_id là trusted project hoặc không xuất hiện theo response contract
path đã normalize đúng relative path
start_line/end_line nằm trong range hợp lệ
total_lines hợp lý
sha256 là checksum thực tế của source được đọc
content chứa symbol fixture
content không vượt response-byte limit
stale_against_expected phản ánh đúng checksum expectation
```

Không assert source content bằng cách đọc raw path bên ngoài FileService trong acceptance path. Nếu cần biết expected content để tạo fixture, ghi content qua production FileService và chỉ assert bounded marker cần thiết.

### 4.4. Range thứ hai và cache/session

Gửi request thứ hai trong cùng process:

```json
{
  "jsonrpc":"2.0",
  "id":5,
  "method":"tools/call",
  "params":{
    "name":"code_read",
    "arguments":{
      "path":"<same path from search>",
      "start_line":"<different bounded range>",
      "end_line":"<different bounded range>"
    }
  }
}
```

Assert:

```text
response thành công
range thứ hai khác range đầu nhưng vẫn cùng file/project
content đúng bounded excerpt
cùng server process tiếp tục phục vụ request
```

Có thể dùng server-side test seam để xác minh cache hit nếu seam an toàn và không làm lộ source. Không claim cross-process shared cache từ test này; cache process-local là Phase 5 contract, daemon/bridge là Phase 6.

## 5. Scope và lỗi bắt buộc

Trong cùng hoặc các process fixture phù hợp, kiểm tra:

```text
caller project_id khác trusted project -> project_context_mismatch hoặc policy tương đương
path traversal -> invalid/bounded error
absolute path -> invalid/bounded error
missing file -> bounded FileService/domain error
invalid line range -> invalid_request
invalid checksum format -> invalid_request
checksum mismatch -> stale/checksum semantics đúng contract
unknown tool -> protocol error
malformed JSON -> parse error
oversized frame -> request_too_large nếu protocol contract hỗ trợ
```

MCP adapter không được:

```text
đọc raw filesystem
chạy SQL riêng
khởi tạo CodeCache mỗi request
honor caller project override
trả absolute project root
trả DATABASE_URL, token, password hoặc Authorization header
trả stack trace
```

## 6. Shutdown và diagnostics

Sau request cuối:

```text
drop stdin / gửi EOF
chờ child với timeout bounded
assert exit status theo server contract
đọc stderr và kiểm tra không có secret/source leakage
```

Nếu process timeout, kill child trong cleanup và report là `FAIL`, không nuốt timeout để test xanh.

Normal protocol response phải đi ở stdout. Diagnostics không được làm hỏng JSON-RPC framing.

## 7. Validation commands

Sau khi thêm hoặc sửa test:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu test mới đặt ở target khác, chạy exact target đó và ghi output đầy đủ theo nhóm:

```text
passed
failed
ignored
warnings
exit status
```

Không chạy HTTP test để thay thế stdio test. Không gộp failure fixture không liên quan vào code-read runtime PASS.

## 8. Evidence classification sau khi chạy

### Khi handoff PASS

Report phải ghi exact:

```text
MCP in-process registration/dispatch: PASS
MCP stdio skills workflow: PASS
MCP stdio code_search -> code_read handoff: PASS
HTTP: NOT OPENED
cross-process daemon/bridge: NOT OPENED
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Kèm:

```text
exact cargo command
exact passed/failed/ignored counts
fixture/project scope
request sequence
proof that code_read consumed live search metadata
shutdown/exit result
remaining limitations
```

### Khi handoff chưa PASS

Dùng classification chính xác:

```text
NOT VERIFIED -> chưa chạy hoặc search chưa tạo live hit
FAIL         -> process chạy nhưng assertion/runtime behavior thất bại
BLOCKED      -> thiếu database/index/entrypoint prerequisite
PARTIAL      -> skills stdio PASS nhưng code-read handoff chưa PASS
```

Không gọi Phase 5 full targeted acceptance là PASS khi thiếu live `code_search -> code_read` handoff.

## 9. Definition of Done

Phase 5 Revision 4 hoàn tất khi:

```text
1. Binary mcp-server thật được khởi động.
2. initialize và tools/list được kiểm tra qua stdio.
3. code_search trả live hit trong trusted project.
4. code_read dùng path/start_line/end_line/sha256 lấy từ live hit.
5. code_read trả checksum/content/range bounded đúng contract.
6. Có ít nhất một range code_read thứ hai trong cùng process.
7. Project override, invalid path/range/checksum và unknown tool được kiểm tra ở mức đã claim.
8. stdout/stderr framing được kiểm tra.
9. EOF/shutdown/exit timeout được kiểm tra.
10. Không bypass FileService, shared domain hoặc AppState/session cache.
11. In-process, stdio, HTTP và cross-process evidence được tách riêng.
12. Report không claim remote CI hoặc production SLO.
13. Nếu tất cả đạt, Phase 5 targeted acceptance được đóng và có thể handoff sang Phase 6.
```

## 10. Handoff sang Phase 6

Chỉ sau khi Definition of Done đạt, report được cập nhật:

```text
Phase 5 targeted MCP acceptance: PASS
Phase 5 code_search -> code_read stdio handoff: PASS
Phase 6 may open daemon/bridge cross-process cache semantics
```

Phase 6 vẫn phải kiểm tra riêng:

```text
client process -> daemon/bridge
trusted project/session forwarding
cache ownership outside client process
cross-process invalidation/refresh policy
failure and restart semantics
```

Không suy ra Phase 6 PASS từ Phase 5 stdio evidence.
