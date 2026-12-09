# Repair plan: project context mismatch giữa `code_search` và `code_read`

> Ngày: 2026-12-08  
> Phạm vi: MCP project-bound `code_search` → `code_read`, FileService, CodeCache  
> Trạng thái: **REPRODUCED — REPAIR PLAN, CHƯA SỬA PRODUCTION CODE**

## 1. Tóm tắt

Một phiên ForgeRust MCP đã thực hiện:

```text
1. code_search với query về project context / code_read
2. nhận search result có project_id = 10
3. gọi code_read với path, line range và sha256 lấy nguyên từ result
4. nhận lỗi: project_context_mismatch
```

Lỗi xảy ra ngay tại lớp project-context của tool adapter; `code_read` chưa đi tới bước đọc FileService hoặc kiểm tra CodeCache.

Đây là mismatch giữa **project context của phiên MCP đang chạy tool** và **project scope mà code_search evidence mang theo**. Không được sửa bằng cách tin `project_id` do caller gửi trong arguments.

## 2. Evidence đã kiểm tra

### 2.1. Production MCP server

`src/modules/mcp/server.rs` cho thấy:

```text
Session.project_id: Option<u64>
Session::new(project_id, ...): giữ project binding của phiên
run_tool/code_search: lấy project_id từ session
run_tool/code_read: lấy project_id từ session
```

Ở `run_tool`:

```text
code_search dùng session.project_id để tạo SearchRequest
code_read dùng session.project_id để tạo ReadCodeRequest
```

Do đó trong một MCP stdio session hợp lệ, hai tool phải dùng cùng một trusted project context.

### 2.2. Caller override bị chặn đúng

Lớp admit tool từ chối mọi `arguments.project_id` bằng lỗi:

```text
project_context_mismatch
```

Đây là invariant phải giữ. Không thêm `project_id` vào public tool schema và không fallback sang caller-supplied project id.

### 2.3. CLI stdio binding

`src/cli/commands/mcp.rs` resolve project từ `--project-id` hoặc `--project-root`, sau đó truyền kết quả vào `run_stdio`.

`run_stdio` tạo:

```text
Session::new(project_id, ...)
```

Test production-boundary trong `tests/mcp_stdio.rs` cũng khởi động binary bằng:

```text
mcp-server --project-id <project>
```

và thực hiện live `code_search` → `code_read`. Report hiện tại ghi nhận test này PASS.

### 2.4. Direct ForgeRust tool interaction

Trong phiên điều tra này:

```text
code_search result project_id: 10
code_read với project_id/path/lines/checksum của result: project_context_mismatch
```

Ngay cả khi gửi `project_id: 10`, MCP `code_read` vẫn từ chối. Điều này chứng minh project id trong tool input không được coi là trusted context — đây là hành vi an toàn — nhưng cũng cho thấy adapter gọi `code_read` không truyền cùng trusted session context như search result.

## 3. Expected và actual behavior

### Expected

Với cùng một trusted MCP session `S`:

```text
S.project_id = P
code_search(S, query) -> result.project_id = P
code_read(S, result.path, result.lines, result.sha256)
  -> đọc FileService của P
  -> trả excerpt thuộc P
  -> CodeCache key = (P, normalized_relative_path)
```

Caller không cần và không được gửi `project_id` trong `arguments`.

### Actual trong reproduction

```text
bound code_search context: project_id = 10
code_read adapter context: không khớp trusted project context hiện hành
result: project_context_mismatch
```

`code_read` chưa tạo cache hit/miss và chưa đọc source, nên reproduction này **không phải** bằng chứng về lỗi CodeCache hoặc filesystem isolation.

## 4. Root-cause assessment

### Đã xác nhận

1. MCP server production path bind cả search và read vào `Session.project_id`.
2. Caller-supplied `arguments.project_id` bị từ chối.
3. Direct tool call trong phiên hiện tại không có context binding tương thích với `project_id` được trả bởi `code_search`.
4. Lỗi xảy ra trước FileService/CodeCache.

### Chưa thể khẳng định chỉ bằng reproduction này

Chưa thể kết luận mismatch nằm chính xác ở một trong các điểm sau nếu chưa có trace của host adapter:

```text
- MCP tool adapter không chuyển trusted project context sang code_read;
- search result được lấy từ project-bound session khác với session gọi read;
- phiên hiện tại là global/unbound session nhưng search metadata bị hiểu như authorization;
- host MCP bridge dùng project id của bound workspace khác với project id trong result.
```

Vì vậy không nên sửa trực tiếp production code chỉ dựa trên việc thêm một phép so sánh hoặc bỏ phép kiểm tra.

## 5. Phương án sửa được đề xuất

### Phương án A — chuẩn hóa trusted session binding (khuyến nghị)

Giữ `ReadCodeRequest` nội bộ có `project_id`, nhưng chỉ tạo request sau khi adapter resolve trusted context:

```text
trusted session context -> project_id P
code_search request: project_id = P
code_read request: project_id = P
```

Adapter phải truyền context theo một trong các cách đã được hệ thống hỗ trợ, ví dụ:

```text
MCP stdio process được khởi động với --project-id hoặc --project-root;
hoặc bridge session được tạo với project binding đã xác minh;
hoặc host gọi cùng một MCP session cho cả search và read.
```

Không lấy `project_id` từ JSON arguments của caller.

### Phương án B — yêu cầu explicit session binding trước search/read

Nếu adapter không có trusted project context:

```text
code_search -> project_context_required
code_read   -> project_context_required
```

Không cho phép search global rồi dùng `result.project_id` làm quyền đọc. Cách này an toàn hơn việc suy luận authorization từ metadata, nhưng có thể làm giảm tiện ích của phiên unbound.

### Phương án C — capability/evidence token nội bộ

Nếu cần một workflow qua nhiều process/session, tạo evidence token server-side chứa tối thiểu:

```text
project_id
normalized path
line range
sha256
session/capability binding
expiry hoặc revision
```

`code_read` chỉ nhận token qua kênh trusted, không nhận project id tùy ý. Token phải được bind với identity/session và bị từ chối khi dùng cho project khác.

Phương án này chỉ cần thiết nếu search và read thật sự phải đi qua các process/session khác nhau. Không nên triển khai chỉ để che mismatch của một adapter hiện tại.

## 6. Repair không được làm

Không thực hiện các thay đổi sau:

```text
- bỏ check project_context_mismatch;
- cho phép arguments.project_id override Session.project_id;
- dùng project_id từ search JSON như authorization;
- fallback sang project mặc định/current directory khi session chưa bind;
- để code_read tự truy cập path tuyệt đối hoặc root ngoài FileService;
- bỏ project_id khỏi CodeCacheKey;
- coi metadata project_id là bằng chứng quyền thay vì trusted session binding.
```

Các thay đổi này có thể biến lỗi tương thích thành cross-project disclosure.

## 7. Regression tests bắt buộc

### 7.1. MCP stdio happy path

Giữ hoặc bổ sung test process-boundary:

```text
start binary với --project-id P
initialize
code_search(query)
assert every result is project P / schema không lộ override input
code_read(path/start_line/end_line/expected_sha256 từ result)
assert success
assert response.project_id == P
assert content/sha256 đúng
```

Test hiện có trong `tests/mcp_stdio.rs` là evidence quan trọng và phải tiếp tục PASS.

### 7.2. Unbound session

```text
start MCP không có project binding
code_search -> project_context_required
code_read -> project_context_required
```

Không cho phép lấy `project_id` từ arguments hoặc từ result do caller tự dựng.

### 7.3. Override rejection

```text
trusted session P
code_read arguments có project_id Q
-> project_context_mismatch
```

Kiểm tra cả `Q != P` và trường hợp gửi cùng `P`: public contract vẫn không nhận field caller-supplied nếu field bị cấm.

### 7.4. Cross-project isolation

```text
session P1 search path tương ứng P1
session P2 read cùng relative path
-> chỉ trả content của P2 nếu P2 có quyền và file tồn tại;
   không bao giờ trả content/cache entry của P1.
```

Assert marker, checksum, response project id và CodeCache stats theo project.

### 7.5. Stale search handoff

```text
search lấy checksum H1
file thay đổi thành H2
read với expected_sha256 H1
-> response stale_against_expected = true hoặc lỗi theo contract hiện hành
```

Không dùng context repair để bỏ stale/checksum guard.

### 7.6. Daemon/bridge parity

Nếu daemon bridge nhận read request trực tiếp:

```text
trusted daemon project P
request override Q -> project_context_mismatch
same trusted P -> read success
cache key vẫn (P, normalized_relative_path)
```

## 8. Acceptance criteria

Repair chỉ được chấp nhận khi tất cả điều kiện sau đạt:

```text
1. Cùng trusted session: code_search -> code_read PASS.
2. Không-bound session không thể tự chọn project bằng arguments.
3. project override tiếp tục bị reject.
4. Cross-project content và cache isolation PASS.
5. FileService vẫn là source filesystem boundary.
6. expected_sha256/stale semantics không bị suy yếu.
7. CodeCache hit/miss được đo sau khi context đã hợp lệ.
8. MCP stdio real subprocess test PASS.
9. Daemon process test PASS nếu sửa bridge/daemon adapter.
10. Error output không leak path tuyệt đối, source ngoài contract hoặc credential.
```

## 9. Evidence classification hiện tại

```text
MCP server project binding trong source: VERIFIED
Caller project override rejection: VERIFIED trong source/unit evidence
Production MCP stdio search -> read: PASS theo report/test evidence
Direct ForgeRust tool search -> read trong phiên hiện tại: BLOCKED/FAIL với project_context_mismatch
FileService/CodeCache cho reproduction direct này: NOT REACHED
Root cause adapter-specific: PLAUSIBLE, cần trace/test xác nhận
Production rollout: NOT VERIFIED
Remote CI: NOT VERIFIED
```

Không dùng reproduction direct này để kết luận CodeCache không hoạt động. Nó chỉ cho thấy context binding của tool invocation hiện tại không khớp với project scope của search evidence.

## 10. Quyết định triển khai

Ưu tiên **Phương án A**: sửa hoặc cấu hình adapter để cả hai tool dùng cùng trusted project-bound MCP session. Nếu không thể bind session, dùng **Phương án B** và trả `project_context_required`; không suy luận quyền từ search result.

Sau khi xác định adapter cụ thể, mới mở code change nhỏ nhất ở boundary đó và chạy lại workflow:

```text
code_search -> code_read -> sửa adapter/test
             -> code_search -> code_read -> verify
```

Phạm vi repair này không mở rộng sang HTTP, distributed durability, watcher/index publication hoặc production SLO.
