# Code Read Repair — Revision 4: trace và sửa external MCP bridge

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/repair/revision-3.md`  
> Trạng thái: **REPAIR GUIDANCE — EXTERNAL DIRECT RUNTIME CHƯA CLAIM PASS**

## 1. Kết luận từ report

Report xác nhận các boundary sau:

```text
MCP server trusted binding: VERIFIED
production MCP stdio same-session handoff: PASS
unbound code tools -> project_context_required: PASS
caller project override rejection: PASS
CodeCache/project isolation: PASS qua targeted tests
external host session mismatch: chưa được sửa/claim PASS
```

Production path đã đúng contract:

```text
Session.project_id = P
code_search -> SearchRequest { project_id: P, ... }
code_read   -> ReadCodeRequest { project_id: P, ... }
```

Nhưng direct external MCP tool runtime vẫn có thể cho:

```text
code_search: trả project_id = 10 và metadata hợp lệ
code_read: project_context_mismatch
```

Khi lỗi xảy ra ở bước này, request chưa tới `FileService` và `CodeCache`. Không được dùng reproduction đó để kết luận checksum, filesystem hoặc cache bị lỗi.

## 2. Mục tiêu sửa

Trace và sửa **MCP external host/bridge context propagation** để cùng một trusted project context được dùng cho cả hai tool:

```text
trusted_session.project_id = P

code_search -> SearchRequest(project_id = P)
code_read   -> ReadCodeRequest(project_id = P)
```

Caller chỉ được gửi:

```text
code_search: query, filters, limits
code_read: path, start_line, end_line, expected_sha256
```

Không được dùng `arguments.project_id` để cấp quyền hoặc bind session.

## 3. Những gì source trace đã xác nhận

### 3.1. Session là nguồn trusted duy nhất

Trong `src/modules/mcp/server.rs`:

```text
Session.project_id: Option<u64>
Session::new(project_id, ...)
run_tool/code_search: lấy project_id từ session
run_tool/code_read: lấy project_id từ session
```

Tool adapter cũng reject `arguments.project_id` trước khi dispatch. Đây là security guard phải giữ nguyên.

### 3.2. Production stdio binding

CLI resolve project từ `--project-id` hoặc `--project-root`, sau đó gọi `run_stdio(project_id)`. `run_stdio` tạo một `Session` dùng project đó.

Vì vậy test binary same-session PASS không chứng minh external bridge đã truyền context đúng; nó chỉ chứng minh production stdio path đúng khi được khởi động với project binding.

### 3.3. Vị trí external bridge cần trace

Trace theo thứ tự:

```text
1. MCP tool/session creation
2. project resolution trước session creation
3. session identity map sau reconnect
4. request dispatch cho tools/call
5. code_search response handoff
6. code_read request dispatch
7. process/session recreation giữa hai call
```

Nếu không tìm thấy external bridge trong repo, phải ghi rõ:

```text
bridge implementation ngoài repository hoặc do MCP host quản lý
source trace của host unavailable
chỉ có thể sửa ForgeRust startup/config contract và thêm acceptance test
```

Không suy đoán đã sửa host nếu chưa chạy được direct external tool call.

## 4. Diagnostic trace cần bổ sung

Trace chỉ ghi metadata bounded, không ghi source hoặc secrets:

```text
request_id
bounded session_id
operation: code_search | code_read
trusted_context_bound: true | false
trusted_project_id: redacted hoặc policy-safe identifier
caller_project_field_present: true | false
context_error_kind
```

Kỳ vọng khi handoff thành công:

```text
code_search: trusted_context_bound=true, project=P
code_read: trusted_context_bound=true, project=P
```

Kết quả cần phân biệt:

```text
session chưa bind -> project_context_required
caller gửi project_id -> project_context_mismatch
trusted session khác project -> project_context_mismatch
```

Không log raw path tuyệt đối, source content, token, password hoặc authorization header.

## 5. Cách sửa bridge/session

### 5.1. Bind project trước dispatch

```text
--project-id hoặc --project-root
  -> resolve registered project
  -> validate root/scope
  -> create project-bound MCP session
  -> giữ binding tới EOF/shutdown
```

Không dùng current directory hoặc project mặc định làm fallback authorization.

### 5.2. Giữ cùng session cho search/read

Contract bắt buộc:

```text
connect
initialize
notifications/initialized
tools/list
code_search
code_read
EOF/shutdown
```

Không spawn process mới hoặc tạo unbound session giữa hai tool call.

### 5.3. Reconnect/rebuild

Sau `/mcp` reconnect hoặc process restart:

```text
1. hủy binding cũ;
2. tạo session mới;
3. bind lại project bằng trusted startup/configuration;
4. chờ binding hoàn tất;
5. mới dispatch code_search/code_read;
6. không tái sử dụng search evidence của session cũ nếu scope không khớp.
```

### 5.4. Nếu search/read khác process

Ưu tiên sửa thành same-session. Nếu bắt buộc tách process, dùng server-issued capability token bind với:

```text
project_id
normalized_relative_path
line range
sha256
source session/caller binding
expiry hoặc index revision
```

Server phải verify token. Không truyền raw `project_id` như authorization value.

## 6. Các guard không được sửa yếu đi

Giữ nguyên:

```text
arguments.project_id bị reject
search result project_id chỉ là evidence, không phải authorization
Session.project_id là trusted source
FileService là filesystem boundary
CodeCacheKey = (project_id, normalized_relative_path)
checksum/stale guard không bị bỏ
path traversal/absolute path không được bypass
```

Không biến `project_context_mismatch` thành PASS bằng cách bỏ kiểm tra.

## 7. Cache acceptance sau khi bridge đã PASS

Chỉ kiểm tra cache sau khi direct external `code_read` lần đầu thành công:

```text
1. code_search(query cụ thể)
2. lấy path/start_line/end_line/sha256 từ result
3. code_read lần 1 trong trusted session
4. lấy stats/counter trước và sau
5. code_read lần 2 cùng session/cùng metadata
6. assert hit tăng
7. assert miss không tăng ở lần 2
8. assert project_id/checksum/content giữ nguyên
```

Hai response giống nhau chưa đủ chứng minh cache hit. Nếu external MCP không expose stats, phải dùng daemon stats hoặc một bounded counter ở boundary có thể chứng minh được, và ghi rõ loại evidence đó.

## 8. Regression tests bắt buộc

### 8.1. External same-session handoff

```text
trusted external session project P
code_search
code_read bằng path/line/checksum từ result
assert success
assert response.project_id == P
assert stale_against_expected == false
```

### 8.2. Unbound và caller override

```text
unbound code_search -> project_context_required
unbound code_read -> project_context_required
arguments.project_id có mặt -> project_context_mismatch
```

### 8.3. Reconnect isolation

```text
session P1 search
reconnect thành unbound hoặc P2
read metadata cũ
-> project_context_required hoặc project_context_mismatch
```

### 8.4. Cross-project cache isolation

```text
P1/P2 cùng relative path nhưng marker khác nhau
P1 chỉ trả marker P1
P2 chỉ trả marker P2
cache key có project_id
```

### 8.5. Stale checksum/FileService

```text
search checksum H1
file đổi thành H2
read expected H1
-> stale_against_expected = true hoặc lỗi đúng contract
```

## 9. Validation matrix

Sau khi sửa ForgeRust bridge/configuration hoặc thêm integration test:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Ngoài test local, bắt buộc chạy external sequence sau reconnect/rebuild:

```text
code_search(query cụ thể)
-> code_read bằng path/start_line/end_line/sha256 từ result
-> code_read lần hai cùng request
-> kiểm tra stats/counter hit-miss
```

Báo tách riêng:

```text
production MCP stdio
external MCP runtime
same-session handoff
unbound rejection
override rejection
CodeCache hit/miss
cross-project isolation
passed/failed/ignored/warnings
```

## 10. Definition of Done

```text
1. External bridge bind trusted project P trước tool dispatch.
2. code_search và code_read dùng cùng trusted P.
3. Direct external handoff PASS sau reconnect/rebuild.
4. Handoff dùng đúng metadata từ search result.
5. stale_against_expected == false trên unchanged fixture.
6. Repeated read chứng minh cache hit bằng stats/counter trực tiếp.
7. Unbound và caller override bị reject an toàn.
8. Reconnect không tái sử dụng binding/evidence sai scope.
9. Cross-project content/cache isolation PASS.
10. FileService/checksum/path boundary không bị bypass.
11. Không claim remote CI, production rollout hoặc production SLO từ local evidence.
```

## 11. Evidence classification hiện tại

Theo `report.md` và direct tool attempt:

```text
production MCP stdio same-session handoff: PASS
MCP server trusted binding: VERIFIED
CodeCache targeted/project isolation tests: PASS
external direct code_search: PASS
external direct code_read: BLOCKED — project_context_mismatch
external repeated-read cache hit: NOT VERIFIED / NOT REACHED
external bridge context propagation: NOT VERIFIED
external bridge source location: cần xác định trong host hoặc MCP runtime
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```

Chỉ cập nhật sau khi direct external sequence thực sự pass:

```text
external MCP same-session handoff: PASS
external repeated-read CodeCache hit: PASS
```

Không dùng production stdio PASS để che external mismatch và không nới lỏng project-isolation guard.
