# Phase N4 — Revision 4: chốt gate cleanup và bàn giao N5

Ngày: 2026-12-12.

Nguồn: `docs/native-agent/phase-N4/revision-3-rp.md`.

R3 đã **PASS local** cho operation `FileService::root` trong native context: MariaDB 11.8.9 trả statement bị giới hạn thời gian khi đang chờ lock, receipt được phát sau khi dispatcher kết thúc, và owner cleanup hoàn tất. Không được mở rộng kết luận này thành cancellation cho mọi domain operation.

## 1. Không viết lại phần đã PASS

Giữ nguyên:

- statement timeout chỉ dành cho native context;
- `project_id` là bound parameter;
- không dùng `SET GLOBAL`, không đổi session setting trong pool, không `KILL QUERY`;
- checkpoint trước/sau lookup;
- receipt chỉ phát khi invocation thực sự kết thúc;
- revoke stage/review/commit trước drain;
- `Cancelled + Unconfirmed` khi thiếu completion evidence;
- không continuation, retry, replay, tool kế tiếp hoặc implicit commit sau cancel;
- ACP Codex/Claude và các đường caller không có native context.

Không thêm abstraction cancellation chung, không đổi schema DB, không đổi quyền MariaDB, không thay `FileService` bằng filesystem API khác.

## 2. Việc code còn hợp lý trong N4

Chỉ làm hardening nhỏ nếu source cuối hoặc review phát hiện thiếu:

1. **Làm rõ kiểu context**
   - Native statement budget phải được truyền bằng context nội bộ đã xác thực, không lấy từ tool arguments hoặc prompt.
   - Không cho caller thường tự dựng native context bằng dữ liệu request.
   - Nếu cần, dùng một type/private constructor để phân biệt native invocation với ACP/thông thường.

2. **Giữ lỗi DB có thể phân biệt nhưng không lộ chi tiết**
   - Nhận diện lỗi statement deadline ở lớp nội bộ để map thành `Cancelled` hoặc `TimedOut` đúng trạng thái.
   - Không đưa SQL, lock detail, connection ID hoặc credential vào model output/log.
   - Lỗi không xác định phải fail closed thành `Unconfirmed`, không map thành `Closed`.

3. **Kiểm tra connection pool safety**
   - Sau statement timeout, chỉ trả connection về pool nếu driver xác nhận connection usable theo contract hiện tại.
   - Nếu trạng thái connection không xác định, đóng/bỏ connection theo API pool hiện có; không tái sử dụng mù quáng.
   - Không giữ DB guard hoặc lock qua `.await` ngoài phạm vi đã có trong fixture và production contract.

4. **Giữ cleanup idempotent**
   - `close()` có thể gọi sau khi đã `Closed`, `Unconfirmed`, lỗi framing hoặc owner đã tự kết thúc mà không chạy tool lại.
   - Receipt không được phát lần hai.
   - Cleanup muộn không được thay đổi outcome đã trả cho model/host.

Chỉ sửa nếu có lỗi thật trong production path. Nếu các invariant trên đã được source bảo đảm, không tạo patch chỉ để đổi tên hoặc thêm abstraction.

## 3. Test hẹp bắt buộc nếu có sửa

Không chạy full suite. Chọn đúng test theo phần thay đổi:

```bash
# Receipt/cleanup hoặc native statement path
cargo test --lib native_n4r2_ -- --test-threads=1
cargo test --lib native_n4_cancel_inflight_mcp_cleanup -- --test-threads=1

# Nếu sửa riêng overlay approval/publication
cargo test --test agent_mcp agent_staged_edits_require_host_snapshot_approval -- --test-threads=1
cargo test --lib agent_overlay_quota_matrix -- --test-threads=1

# Nếu sửa FileService production path
cargo check --lib
cargo fmt --all --check
git diff --check
```

Không chạy lại các lệnh không liên quan. Không gọi Anthropic API, không chạy live ACP, không chạy Remote CI chỉ vì hardening N4. Báo cáo riêng test targeted pass/fail/ignored; không gọi ignored là PASS.

## 4. Bàn giao sang N5

R3 đủ để đóng gate N4 trong phạm vi đã nêu. Bước tiếp theo là **N5 — native CLI routing**, không phải tiếp tục mở rộng cancellation domain.

N5 phải:

- đăng ký backend `native-anthropic` riêng;
- không thay đổi route `claude`/`codex` ACP;
- không fallback native sang ACP hoặc ACP sang native;
- fail closed nếu thiếu `ANTHROPIC_API_KEY`, model/endpoint ngoài allowlist hoặc native transport không sẵn sàng;
- tạo đúng `BoundMcpSession`/profile và chuyển project/session binding vào native orchestrator;
- giữ `forgerust` là MCP server duy nhất;
- không tự discovery MCP, hooks, plugins, settings hoặc filesystem ngoài ForgeRust;
- giữ staged edits trong overlay và `edit_commit` host-approval-only;
- trả lỗi đã redacted, không in secret/raw headers/raw transcript.

N5 chưa cần live API. Dùng fake provider/transport và test CLI routing hẹp trước; live acceptance là N6.

## 5. Evidence cần ghi

Khi cập nhật báo cáo N4, ghi rõ:

- MariaDB version và statement deadline;
- test lock giữ đến sau thời điểm cancel;
- receipt đúng invocation;
- trạng thái connection sau timeout;
- `Closed` chỉ với completion evidence;
- `Unconfirmed` ở nhánh thiếu evidence;
- test targeted và số ignored;
- không chạy full suite theo policy của phase;
- ACP và domain operations khác ngoài scope không bị claim.

**Kết luận:** N4 đã đạt gate local trong phạm vi project-root lookup. Không cần chạy lại toàn bộ test hoặc thêm cơ chế hủy tổng quát. Chỉ harden khi có bằng chứng thiếu invariant; sau đó chuyển sang N5 routing.
