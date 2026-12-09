# Code Read Repair — Revision 2: sửa external MCP project-context mismatch

> Ngày: 2026-12-08  
> Phạm vi: external MCP tool runtime/bridge gọi `code_search` → `code_read`  
> Trạng thái: **GUIDANCE — CHƯA CLAIM ĐÃ SỬA EXTERNAL HOST**

## 1. Vấn đề hiện tại

Production MCP stdio binary đã có evidence PASS cho flow trong cùng trusted process/session:

```text
mcp-server --project-id P
  -> initialize
  -> code_search
  -> code_read
```

Tuy nhiên direct external MCP tool runtime vẫn có kết quả:

```text
code_search:
  project_id = 10
  trả path/start_line/end_line/sha256 hợp lệ

code_read với đúng metadata:
  project_context_mismatch
```

Binary rebuild không thay đổi kết quả external tool call. Vì vậy lỗi còn lại nằm ở **external MCP host/bridge session context propagation**, không được kết luận là lỗi của `FileService`, checksum hoặc `CodeCache`.

## 2. Mục tiêu sửa

Đảm bảo một external MCP tool session có cùng trusted project context cho cả hai call:

```text
trusted_context.project_id = P

code_search
  -> SearchRequest nội bộ dùng P

code_read
  -> ReadCodeRequest nội bộ dùng P
```

Caller chỉ gửi:

```text
query
path
start_line
end_line
expected_sha256
```

Caller không được gửi `project_id` để cấp quyền truy cập.

## 3. Nguyên tắc security không được phá

Không sửa bằng các cách sau:

```text
- chấp nhận arguments.project_id;
- lấy project_id trong search result làm authorization;
- fallback về current directory hoặc project mặc định;
- bỏ lỗi project_context_mismatch;
- bỏ project_id khỏi CodeCacheKey;
- cho phép external host tự chọn project sau khi session đã tạo.
```

Trusted context phải được resolve và bind **trước** khi dispatch tool:

```text
--project-id hoặc --project-root
  -> resolve registered project
  -> validate quyền/scope
  -> bind project vào MCP session
  -> dispatch code_search/code_read
```

Nếu host không có trusted project binding:

```text
code_search -> project_context_required
code_read   -> project_context_required
```

## 4. Vị trí cần kiểm tra và sửa

Coder cần trace external adapter theo thứ tự:

```text
1. MCP server/session creation trong host bridge
2. lifecycle của một tool session sau reconnect
3. context map theo session/client/process
4. dispatch `tools/call`
5. code_search response handling
6. code_read request handling
7. session recreation giữa hai call
```

Cần xác nhận bằng log/trace bounded:

```text
request id
session id đã được redacted/bounded
trusted project binding tồn tại hay không
project id nội bộ của search/read
error kind
```

Không log raw source, credentials, token hoặc absolute root không cần thiết.

## 5. Contract đề xuất cho external host

### 5.1. Same-session contract

Một client phải giữ cùng MCP process/session:

```text
connect
initialize
notifications/initialized
tools/list
code_search
code_read
EOF/shutdown
```

Không tạo MCP session mới giữa `code_search` và `code_read`.

### 5.2. Session-bound project context

Khi external host kết nối tới project:

```text
session.project_id = P
session.project_root = validated root của P
```

Mọi tool call trong session dùng binding này. Tool arguments không được override binding.

### 5.3. Reconnect behavior

Sau reconnect:

```text
old session binding bị hủy
new session phải bind lại project một cách trusted
code_search/code_read chỉ được chạy sau khi binding hoàn tất
```

Không tái sử dụng search result của session cũ trong session mới nếu không có capability binding hợp lệ.

## 6. Nếu search và read bắt buộc khác process

Không truyền `project_id` tự do giữa hai process. Dùng server-issued evidence/capability token chứa tối thiểu:

```text
project_id
normalized_relative_path
start_line/end_line
sha256
source session binding
expiry hoặc index revision
```

Token phải được server ký/xác minh và bind với caller/session. `code_read` phải từ chối token khác project hoặc hết hạn.

Chỉ triển khai token nếu same-session contract không khả thi; không dùng token để che lỗi session lifecycle đơn giản.

## 7. Regression tests bắt buộc

### 7.1. External same-session handoff

```text
1. Tạo project P và file fixture.
2. Mở external MCP session có trusted binding P.
3. initialize/tools/list.
4. code_search với query cụ thể.
5. Lấy path/start_line/end_line/sha256 từ result.
6. code_read trong cùng session.
7. Assert project_id == P.
8. Assert stale_against_expected == false.
9. Assert truncated == false nếu response nằm trong bound.
10. Assert content chứa marker fixture.
```

Expected:

```text
code_search: PASS
code_read: PASS
project_context_mismatch: không xuất hiện
```

### 7.2. Same-session repeated read và CodeCache

```text
1. code_read lần đầu với metadata hợp lệ.
2. Gọi lại cùng request trong cùng session.
3. Kiểm tra stats/hit counter hoặc daemon stats.
4. Assert hit tăng và miss không tăng lần thứ hai.
5. Assert content/checksum/project_id giống nhau.
```

Không kết luận cache hit chỉ vì hai response giống nhau. Nếu MCP stdio không expose stats, cần test counter ở boundary được instrument hoặc dùng daemon bridge stats với cùng trusted project.

### 7.3. Unbound external session

```text
external session không có project binding
code_search -> project_context_required
code_read -> project_context_required
```

Gửi `project_id` trong arguments vẫn phải bị reject, không được dùng để bind session.

### 7.4. Cross-project session isolation

```text
session P1 search/read fixture P1
session P2 search/read cùng relative path fixture P2
```

Assert:

```text
P1 không đọc content của P2
P2 không đọc cache entry của P1
CodeCache key = (project_id, normalized_relative_path)
checksum và content marker đúng từng project
```

### 7.5. Reconnect/session replacement

```text
session P1 search
reconnect thành session chưa bind hoặc P2
cố dùng metadata cũ để code_read
-> project_context_required hoặc project_context_mismatch
```

Không cho phép search result cũ cấp quyền cho session mới.

### 7.6. Stale checksum

```text
search checksum H1
file thay đổi thành H2
code_read expected_sha256 = H1
-> stale_against_expected = true hoặc lỗi đúng contract
```

Context repair không được bỏ checksum/Freshness guard.

## 8. Validation

Sau khi coder sửa external bridge/host integration, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Ngoài test local, phải chạy **đúng external MCP tool call** sau reconnect/rebuild:

```text
code_search(query cụ thể)
-> code_read bằng path/start_line/end_line/sha256 từ result
-> đọc lại cùng request để kiểm tra hit/counter
```

Báo riêng:

```text
production stdio
external MCP runtime
same-session handoff
unbound rejection
override rejection
CodeCache hit/miss
cross-project isolation
passed/failed/ignored/warnings
```

## 9. Definition of Done

```text
1. External MCP session bind trusted project P.
2. code_search và code_read dùng cùng trusted P.
3. Direct external handoff PASS sau MCP reconnect.
4. Repeated read chứng minh cache hit bằng counter/stats trực tiếp.
5. Unbound session bị từ chối an toàn.
6. Caller project override vẫn bị từ chối.
7. Reconnect không tái sử dụng binding/search evidence sai scope.
8. Cross-project content/cache isolation PASS.
9. FileService, checksum và path boundary không bị bypass.
10. Không leak source/credentials/absolute root.
```

## 10. Evidence classification hiện tại

Trước khi coder sửa external bridge:

```text
production MCP stdio same-session handoff: PASS
production CodeCache targeted tests: PASS
external direct code_search: PASS
external direct code_read: BLOCKED — project_context_mismatch
external CodeCache hit: NOT VERIFIED / NOT REACHED
external host context propagation: NOT VERIFIED
remote CI: NOT VERIFIED
production rollout/SLO: NOT CLAIMED
```

Sau khi đạt Definition of Done mới được ghi:

```text
external MCP same-session handoff: PASS
external repeated-read CodeCache hit: PASS
```

Không gộp hai claim trên với production rollout, remote CI hoặc production SLO.
