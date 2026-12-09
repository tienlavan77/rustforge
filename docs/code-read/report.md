# Code Read — Consolidated Validation Report

Ngày cập nhật: 2026-12-08

## Tóm tắt

Luồng `code_search -> code_read` đã hoạt động qua MCP stdio với project context
được bind trong `Session`. `code_read` chỉ đọc file qua `FileService`, kiểm tra
checksum/fingerprint và dùng cache có khóa theo `project_id` cùng relative path.

Daemon bridge đã được kiểm tra ở mức subprocess, gồm cache dùng chung, giới hạn
frame, timeout, restart, cleanup và cách ly project.

## Các invariant đã giữ

- `Session.project_id` là nguồn authorization duy nhất.
- `arguments.project_id` không thể đổi project context.
- Marker `arguments.project_id` trùng session được chấp nhận để tương thích
  adapter cũ, sau đó bị loại khỏi schema validation; marker khác bị từ chối.
- Session chưa bind project trả `project_context_required`.
- Caller dùng project khác trả `project_context_mismatch`.
- Không trả nội dung stale, deleted hoặc cross-project.
- FileService giữ root confinement; cache key luôn gồm project scope.

## Chức năng đã xác minh

### Code read và cache

- Bounded line range và UTF-8 handling.
- SHA-256 checksum validation và stale detection.
- TTL, fingerprint reload, empty file và cache invalidation.
- LRU/hard-cap, bounded concurrency và project isolation.
- Watcher cache refresh cho create/modify/delete trong các test mục tiêu.

### MCP stdio

- `code_search` trả evidence gồm path, line range và checksum.
- `code_read` dùng chính evidence đó để đọc source.
- Unbound session bị chặn trước filesystem/database access.
- Caller override bị chặn mà không làm yếu trusted session binding.
- Tool registry, schema validation và protocol bootstrap hoạt động.

### Daemon bridge

- Hai process client dùng chung một daemon cache.
- Cache hit/miss được xác minh bằng stats của daemon.
- Cùng relative path giữa hai project vẫn được cách ly.
- Protocol version, request ID, frame size, timeout và malformed input được giới hạn.
- Forced kill, SIGTERM, stale socket và restart được xử lý.

## Bằng chứng validation gần nhất

```text
modules::mcp::server: 10 passed, 0 failed, 0 ignored
mcp_stdio: 4 passed, 0 failed, 0 ignored
code_read: 8 passed, 0 failed, 0 ignored
code_read_benchmark: 4 passed, 0 failed, 0 ignored
code_read_daemon_process: 1 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS
cargo fmt --check: PASS
git diff --check: PASS
```

External MCP smoke cũng đã thực hiện:

```text
code_search("Project record stored in MariaDB"): PASS
project_id: 10
path: src/modules/projects/model.rs
range: 6..21
code_read với checksum chính xác: PASS
code_read lặp lại cùng metadata: PASS
```

## Trạng thái acceptance

```text
bounded code_read: PASS
checksum/freshness/FileService boundary: PASS
project-scoped CodeCache: PASS
MCP stdio search-to-read handoff: PASS
trusted Session.project_id binding: VERIFIED
unbound/override rejection: PASS
daemon shared cache and cross-process isolation: PASS
local benchmark and rollout smoke: PASS
external repeated-read cache hit: NOT VERIFIED
external host reconnect/context propagation: NOT VERIFIED
watcher -> worker -> index -> graph publication E2E: NOT VERIFIED
full repository regression: NOT CLAIMED
remote CI: NOT VERIFIED
production rollout/SLO: NOT CLAIMED
HTTP/distributed durability/HA: OUT OF SCOPE
```

## Hai mục còn chưa thể kết luận

**External repeated-read cache hit**: external MCP hiện không expose hit/miss
counter hoặc cache-stats tool. Hai response giống nhau chỉ chứng minh đọc lặp
thành công, không chứng minh lần thứ hai dùng cache.

**External host reconnect/context propagation**: cần đóng/mở external host,
tạo session mới gắn project và chạy lại search/read. MCP catalog hiện không có
lifecycle/reconnect control để tạo bằng chứng độc lập.

## Hướng xử lý khi kiểm tra external host

Khởi động MCP bằng binary project-bound:

```bash
forgerust mcp-server --project-id 10
```

Sau reconnect, agent gọi `code_search` rồi `code_read` mà không cần gửi
`project_id` trong arguments. Nếu adapter cũ tự gửi marker, marker phải trùng
project đã bind; server vẫn lấy authorization từ session.

Các trạng thái `NOT VERIFIED` ở trên là giới hạn bằng chứng runtime, không phải
lỗi đã được che giấu bằng cách bỏ guard.
