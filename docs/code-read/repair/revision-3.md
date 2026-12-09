# Code Read Repair — Revision 3: external host handoff và cache acceptance

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/repair/revision-2.md`  
> Trạng thái: **HƯỚNG DẪN SỬA — EXTERNAL HOST CHƯA ĐƯỢC CLAIM PASS**

## 1. Kết luận từ report

Report hiện phân biệt đúng hai boundary:

```text
production MCP stdio same-session handoff: PASS
MCP server trusted binding: VERIFIED
CodeCache/project isolation: PASS qua targeted tests
external host session mismatch: cần host bind đúng project-bound MCP session
```

Production flow đã được kiểm chứng:

```text
mcp-server --project-id P
  -> initialize
  -> tools/list
  -> code_search
  -> code_read với path/line range/sha256 từ search result
```

Nhưng direct external tool runtime vẫn có thể trả:

```text
code_search: trả project_id = 10 và metadata hợp lệ
code_read: project_context_mismatch
```

Do đó không được ghi chung rằng mọi adapter đã PASS. Lỗi còn lại thuộc external host/bridge session context propagation. `FileService`, checksum và CodeCache không được xem là nguyên nhân khi request bị chặn trước tool execution.

## 2. Mục tiêu Revision 3

Coder cần sửa external host integration để một trusted project context được bind trước khi dispatch cả hai tool:

```text
trusted_context.project_id = P

code_search -> SearchRequest(project_id = P)
code_read   -> ReadCodeRequest(project_id = P)
```

Caller chỉ cung cấp các trường nghiệp vụ:

```text
code_search: query, filters, limits
code_read: path, start_line, end_line, expected_sha256
```

Caller không được cung cấp `project_id` để cấp quyền.

## 3. Phân tích boundary cần giữ

### Đã đúng trong production path

```text
Session.project_id là trusted project context
code_search lấy project từ Session
code_read lấy project từ Session
arguments.project_id bị reject
FileService chỉ chạy sau khi context hợp lệ
CodeCache key giữ project_id + normalized relative path
```

### Cần sửa/kiểm tra ở external host

```text
session creation
project binding khi connect/reconnect
session identity được giữ giữa hai tools
request dispatch tới code_search/code_read
search result handoff không đổi session
```

Không sửa `FileService` hoặc CodeCache để che lỗi này.

## 4. Hướng dẫn triển khai

### 4.1. Bind project một lần tại session creation

External host phải resolve và bind project trước `tools/call`:

```text
--project-id hoặc --project-root
  -> resolve registered project
  -> validate root/scope
  -> create project-bound MCP session
  -> giữ binding tới EOF/shutdown
```

Nếu không có binding:

```text
code_search -> project_context_required
code_read   -> project_context_required
```

Không dùng current directory ngầm định nếu contract yêu cầu project-bound session.

### 4.2. Giữ cùng session cho search/read

Flow bắt buộc:

```text
connect
initialize
notifications/initialized
tools/list
code_search
code_read
EOF/shutdown
```

Không spawn process mới hoặc tạo unbound session giữa `code_search` và `code_read`.

### 4.3. Xử lý reconnect

Sau reconnect:

```text
hủy binding cũ
bind lại project bằng trusted startup/configuration
chỉ cho gọi code_search/code_read sau khi binding hoàn tất
```

Không tái sử dụng metadata search cũ để cấp quyền cho session mới hoặc project khác.

### 4.4. Nếu bắt buộc tách process

Không truyền `project_id` tự do. Dùng capability/evidence token do server phát hành, bind với:

```text
project_id
normalized path
line range
sha256
source session/caller binding
expiry hoặc index revision
```

Server phải verify token trước `code_read`; token sai project hoặc hết hạn phải bị reject. Chỉ dùng phương án này khi same-session contract không khả thi.

## 5. Cache acceptance phải đo trực tiếp

Một lần `code_read` thành công chứng minh source read/checksum, nhưng chưa tự chứng minh cache hit.

Coder phải dùng một trong các evidence trực tiếp:

```text
stats response có hit/miss counter
bridge/daemon stats của cùng trusted project
instrumented bounded cache counter trong test boundary
```

Acceptance sequence:

```text
1. code_search(query cụ thể)
2. lấy path/start_line/end_line/sha256 từ result
3. code_read lần đầu -> success, checksum không stale
4. code_read lần hai cùng session và cùng metadata
5. kiểm tra hit tăng
6. kiểm tra miss không tăng ở lần hai
7. content/checksum/project_id giữ nguyên
```

Không dùng hai response giống nhau làm bằng chứng duy nhất cho cache hit.

## 6. Regression tests bắt buộc

### 6.1. External same-session handoff

```text
trusted external session project P
code_search
code_read bằng metadata search result
assert project_id == P
assert stale_against_expected == false
assert truncated == false nếu trong bound
assert content marker đúng
```

Expected:

```text
code_search: PASS
code_read: PASS
project_context_mismatch: không xuất hiện
```

### 6.2. Unbound và override

```text
unbound code_search -> project_context_required
unbound code_read   -> project_context_required
arguments.project_id có mặt -> project_context_mismatch
```

Không để caller tự bind session bằng cách gửi cùng hoặc khác project id.

### 6.3. Cross-project isolation

Tạo P1/P2 có cùng relative path nhưng marker khác nhau:

```text
P1 session chỉ trả marker P1
P2 session chỉ trả marker P2
cache key = (project_id, normalized_relative_path)
```

Assert response project id, checksum, content marker và counters.

### 6.4. Reconnect isolation

```text
P1 search
reconnect sang unbound hoặc P2
dùng metadata cũ để read
-> project_context_required hoặc project_context_mismatch
```

Không cho search evidence cũ vượt qua session boundary.

### 6.5. Stale checksum và FileService

```text
search checksum H1
file đổi thành H2
read expected H1
-> stale_against_expected = true hoặc lỗi đúng contract
```

Path confinement và FileService boundary vẫn phải được assert.

## 7. Validation matrix

Sau khi coder sửa external bridge hoặc integration:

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

Sau đó phải chạy lại **đúng external tool handoff sau MCP reconnect/rebuild**:

```text
code_search(query cụ thể)
-> code_read bằng path/line range/sha256 từ result
-> code_read lần hai cùng request
-> kiểm tra hit/miss stats
```

Báo riêng:

```text
production MCP stdio
external MCP runtime
same-session handoff
unbound rejection
caller override rejection
CodeCache hit/miss
cross-project isolation
passed/failed/ignored/warnings
```

## 8. Definition of Done

```text
1. External host bind trusted project P trước tool dispatch.
2. code_search và code_read dùng cùng trusted P.
3. Direct external handoff PASS sau reconnect/rebuild.
4. Handoff dùng đúng path/line range/sha256 từ search result.
5. stale_against_expected == false trên unchanged fixture.
6. Repeated read chứng minh cache hit bằng stats/counter trực tiếp.
7. Unbound session và caller override bị reject an toàn.
8. Reconnect không tái sử dụng binding/evidence sai scope.
9. Cross-project content/cache isolation PASS.
10. FileService, checksum và path boundary không bị bypass.
11. Không claim remote CI, production rollout hoặc production SLO từ local evidence.
```

## 9. Evidence classification hiện tại

```text
production MCP stdio same-session handoff: PASS
MCP server trusted binding: VERIFIED
CodeCache targeted/project isolation tests: PASS
external direct code_search: PASS
external direct code_read: BLOCKED — project_context_mismatch
external repeated-read cache hit: NOT VERIFIED / NOT REACHED
external host context propagation: NOT VERIFIED
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```

Chỉ sau khi chạy đúng external acceptance sequence mới được cập nhật:

```text
external MCP same-session handoff: PASS
external repeated-read CodeCache hit: PASS
```

Không nới lỏng security guard để đổi `project_context_mismatch` thành PASS giả.
