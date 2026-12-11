# `code_grep` Phase 4 — Revision 5: An toàn commit, patch/diff và nghiệm thu production

> Đầu vào: [Phase 4 report](report.md), [Revision 4](revision-4.md).
> Trạng thái trước Revision 5: **PARTIAL**. Đây là hướng dẫn sửa, không phải báo cáo nghiệm thu.

## 1. Tóm tắt report hiện tại

- **Revision 1–2:** đã có workspace trong RAM, snapshot cho `code_grep`, domain `read_with_overlay` và guard không đọc staged content bằng line span của index cũ.
- **Revision 3:** đã có registry/schema cho chín MCP edit tools, session binding do server quản lý và dispatch cơ bản cho begin/status/write/delete/discard. `edit_diff` mới trả metadata.
- **Revision 4:** đã thêm `base_sha256` cho `Deleted`, triển khai `edit_file`, và nối `edit_commit` vào luồng preflight checksum rồi ghi tuần tự qua `FileService`. Không triển khai lại foundation này.
- **Evidence Revision 4:** `cargo fmt --all`, `cargo check --all-targets` và `git diff --check` được báo PASS; `code_grep` integration **11 pass / 0 fail / 0 ignored**. Chưa có MCP E2E đầy đủ hoặc full disposable all-target run. Không coi các kiểm tra này là bằng chứng về rollback, recovery hoặc publication.

Đối chiếu production dispatch bằng `code_search` → `code_read` có checksum (`src/modules/mcp/server.rs:715`). `EditWorkspace::commit` không được trả về dưới dạng symbol, nên dùng `Read` giới hạn trên cùng file đã xác minh checksum qua symbol `EditWorkspace` để xem thân hàm (`src/modules/tools/edit_overlay.rs:382`). Không chạy lại Rust tests trong lần soạn tài liệu này.

## 2. P0 — Chặn commit nhiều file không an toàn trước khi bổ sung tính năng khác

**Vấn đề hiện tại:** `EditWorkspace::commit` (`src/modules/tools/edit_overlay.rs:382`) kiểm tra tất cả entry rồi ghi từng file. Nếu lần ghi sau lỗi, lần ghi trước đã đổi disk và không có rollback. Nhánh Created hiện coi mọi lỗi đọc là dấu hiệu không tồn tại, rồi gọi write không kèm ràng buộc create-only. Commit rỗng trả status hiện tại nhưng MCP vẫn clear binding; workspace có thể vẫn Active trong store. MCP `edit_begin` cũng cấp workspace trước khi kiểm tra bind thành công; không được để begin bị từ chối tạo orphan.

### 2.1. Ownership, generation và preflight

- Xác thực project, owner/session, TTL và trạng thái, rồi chuyển **`Active → Committing` và lấy cùng một immutable generation** dưới lock. Release lock trước I/O. Mutation, discard, TTL cleanup và commit thứ hai không được thay đổi generation đang commit; mutation chuẩn bị ngoài lock phải kiểm lại generation trước khi publish.
- Chốt commit rỗng là no-op terminal: đóng workspace, clear binding, không đụng disk/cache/queue. `edit_begin` trùng phải bị từ chối trước khi allocate hoặc dọn sạch allocation khi bind thất bại.
- Preflight mọi path qua `FileService`: normalize, project root, hard denylist, no-follow, quota. Modified/Deleted phải khớp base checksum; Created chỉ chấp nhận **kết quả không tồn tại tường minh**, không chuyển lỗi quyền/policy/I/O thành `not found`. Ràng buộc create-only tại điểm publish; không chỉ check existence một lần rồi gọi API overwrite. Dùng checksum guard cho Modified/Deleted tại điểm ghi/xóa; ghi rõ phạm vi chống tranh chấp giữa các ForgeRust writer và giới hạn với writer ngoài hệ thống.
- Conflict trước lần ghi đầu không đổi disk và giữ staged entries để inspect/discard; trả mã lỗi phân biệt `base_changed`, `created_path_exists`, lỗi filesystem và `commit_in_progress`.

### 2.2. Transaction/rollback/recovery trong `FileService`

- Trong khi chưa có rollback/recovery, **reject commit nhiều file trước bất kỳ ghi nào**. Nếu single-file chưa bảo đảm create-only/checksum guard hoặc không phân biệt được trạng thái ghi, cũng fail closed. Guard này là biện pháp tạm, không đạt acceptance.
- Chuẩn bị nội dung tạm và bằng chứng rollback có giới hạn trước publish; quản lý artifacts qua FileService trong vùng nội bộ được bảo vệ, không để lộ qua grep/read/watch. Phân biệt lỗi trước publish, lỗi giữa các file, đã rollback và cần recovery. Nếu rollback không thể xác minh mà không ghi đè thay đổi bên ngoài, giữ trạng thái `recovery_required` cùng metadata đủ để xử lý; không báo clean failure hoặc success giả.
- Ghi rõ durability và quá trình khởi động lại: transaction chưa hoàn tất phải được xử lý idempotent trước khi coi affected paths là ổn định. Session mất kết nối không tự commit staged RAM; TTL chỉ thu hồi workspace chưa commit, không được xóa metadata đang cần recovery. Phân biệt atomic rename từng file với transaction nhiều file: rollback không tự tạo snapshot atomic cho người đọc bên ngoài. Nếu chưa bảo đảm tầm nhìn nhất quán cho reader ForgeRust/worker, chặn hoặc trì hoãn view liên quan trong lúc publish/recover; không tuyên bố atomic visibility ngoài lớp được giám sát.
- Dùng seam fault injection test-only qua production boundary. Bắt buộc chứng minh failure ở thao tác thứ hai của batch, restart giữa publish, retry recovery, và rollback conflict; so sánh exact disk bytes/existence, workspace state và không có publication sớm. Test race Created, Modified và Deleted bằng fixture disposable.

## 3. P0 — Hoàn tất cache, watcher và index theo trạng thái commit thực

- Sau disk durable, invalidate `CodeCache` theo `(project_id, normalized_relative_path)` cho mọi path ảnh hưởng, kể cả Deleted. Kiểm thử reader đang load entry cũ không thể đưa lại bản cũ sau invalidation. `code_grep` vẫn đọc `EditOverlay > Disk`, không nhận, đọc hay ghi `CodeCache`.
- Sau khi disk đã đổi nhưng bước hậu xử lý lỗi, trả trạng thái phân biệt **disk đã commit, hậu xử lý còn pending**. Giữ receipt hoặc dữ liệu retry đủ để chạy lại invalidation/enqueue mà không áp dụng filesystem transaction lần hai. Chỉ clear binding khi trạng thái terminal hoặc có đường recovery được quản lý rõ ràng.
- Nối production enqueue cho create/modify/delete và xử lý cả watcher: không chỉ test thời điểm enqueue tường minh; phải chứng minh watcher không publish temp files hoặc index batch đang ghi/rollback. Reconcile/dedupe theo contract hiện có; không thêm đường cập nhật index riêng trong MCP.
- Tách evidence: disk durable → cache invalidation → durable job → worker transaction → publication → `code_search` thấy revision mới. `code_search` không đọc staged data. Sau disk commit nhưng trước index mới, `code_read` symbol được phép trả stale/not found theo contract; không trả span cũ trên bytes mới. Kiểm tra cập nhật/xóa của index qua production worker, không seed index/relation trực tiếp bằng SQL.

## 4. P1 — Hoàn thiện `apply_patch`, `edit_diff` và contract đọc MCP

- **`apply_patch`:** thay `apply_patch_not_implemented` bằng parser bounded có định dạng công khai và ví dụ Modify/Create/Delete. Không chạy command. Áp dụng nhiều hunk/file lên bản staging tạm; validate paths/checksum/context/quota trước khi publish đúng một generation. Giới hạn bytes, số file/hunk và kích thước output trước khi cấp phát lớn; nếu bất kỳ bước nào lỗi thì overlay, disk và cache không đổi. Giữ base checksum gốc của các entry đã staged. Test hunk lỗi ở file cuối, patch vượt quota và mutation đồng thời làm generation thay đổi.
- **`edit_diff`:** thay metadata bằng unified diff bounded. Dùng snapshot nhất quán; so với base bytes đúng theo checksum, hoặc trả conflict nếu không còn base đúng. Hỗ trợ path filter đã authorize, thứ tự deterministic và `truncated` chính xác. Diff là nội dung trả cho caller được cấp quyền, không được đưa vào audit/error. Không mutate, không dùng CodeCache và không enqueue.
- **`code_read`:** giữ MCP contract **symbol-only** đã chốt; không thêm `start_line`/`end_line` để làm tắt `file_read`, và không viết lại `read_with_overlay` đã có ở domain. Thay guard so raw `path` trong `run_tool` bằng đường đọc symbol dùng cùng normalized path, chính sách FileService và một snapshot lấy từ trusted session. `Modified`/`Created` chưa có span ứng với staged checksum → `staged_file_unindexed`; `Deleted` → not found; path không staged → giữ checksum/index guard hiện tại. Không fallback về disk khi binding không hợp lệ. Kiểm chứng domain staged range riêng, và MCP symbol guard qua `tools/call`; không báo MCP đọc được staged range khi chưa expose `file_read`.
- Giữ exposure bound stdio only và schema chặn caller override. Test hai session cùng project không chia sẻ edit, hai project cách ly, reconnect không tự reattach RAM workspace không còn owner, và expiry không tranh chấp commit. Audit bounded chỉ ghi metadata/kết quả; không ghi raw path nhạy cảm, content, patch hay diff.

## 5. Gate nghiệm thu và cập nhật report

1. **Targeted:** format/check/clippy/diff check; unit cho lifecycle/patch/diff; integration cho commit/recovery, `code_read`, `code_grep`, worker/watcher và `code_search`; MCP stdio subprocess cho discovery và các handler thật. Chỉ chạy target tồn tại, ghi `not present` hoặc `blocked` nếu cần.
2. **MCP E2E:** begin → sửa/patch → diff/status → grep overlay và disk-only → symbol guard và committed search → discard hoặc commit. Nhánh discard không đổi disk/cache/index. Nhánh commit chứng minh rollback/recovery, cache không stale, worker publication và search mới. Dùng fixture riêng, có đồng bộ rõ thay vì dựa vào sleep để chứng minh thứ tự.
3. **Full:** chạy full disposable-schema all-target regression, ghi lệnh, SHA, môi trường, pass/fail/ignored, exit code và cleanup; tách local/subprocess/remote CI. Không cộng targeted runs hoặc dùng checksum của index làm bằng chứng runtime.
4. Trước khi append Revision 5, đọc và tóm tắt toàn bộ `report.md` đến Revision 4. Chỉ ghi thay đổi và evidence mới, giữ nguyên lịch sử. Nếu còn guard tạm giới hạn single-file, thiếu restart/recovery, cache/index ordering, patch/diff MCP, E2E hoặc full run exit `0`, **giữ Phase 4 PARTIAL**. Chỉ cập nhật aggregate khi đã có kết luận rõ và evidence tương ứng.
