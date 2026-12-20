# Báo cáo tool tìm kiếm và đọc lại session

Ngày: 2026-12-20. Kế hoạch: [session-history-tools-plan.md](session-history-tools-plan.md).

## Trạng thái trước triển khai

Workstream này chưa có báo cáo triển khai trước đó. Kế hoạch PLANNED: lưu thêm user message trong MariaDB để search, giữ JSONL làm nguồn chính; giới hạn history theo owner/project/profile tham gia; bổ sung hai tool, backfill/recovery và validator. Không có evidence tool history hoặc search index từ trước. Các thay đổi Node/npm và tài liệu work-or-chat đã tồn tại trong working tree, được giữ nguyên; báo cáo này không tính chúng là phần mới của history.

## Implementation

- Migration additive `20261220000200_chat_history_search` tạo `chat_user_messages` có content nguyên văn user, checksum, sequence/request và FULLTEXT index; `chat_user_message_index_state` giữ coverage/snapshot; `chat_session_participants` giữ profile tham gia. Không lưu agent response trong bảng search.
- Message publication: sau khi intent và FileService JSONL replacement thành công, publish metadata/file checkpoint và user index trong cùng transaction. Retry kiểm tra request/content checksum, không nhân đôi message. Recovery dùng intent/file checksum để publish index còn thiếu; không công bố user content trước file.
- Projection kiểm tra cả checksum cột và SHA2 của content DB so với canonical turn, truy vấn theo batch cho một session thay vì SELECT từng turn. Participation từ phản hồi agent đã lưu hoặc provider response đã ghi continuation journal; chọn profile/preflight chưa dispatch không cấp participation.
- Startup backfill session cần index qua FileService và lock hiện hữu, không replay provider. Admin có endpoint `POST /api/admin/chat/history-index/rebuild` body `{"project_id":10,"after":""}`; owner lấy từ JWT, mỗi trang tối đa 20 session, response có failures/next_after. Rebuild atomically thay user rows từ canonical file, không sửa message/timeline. SQL migration không đọc project files.
- Delete session mark deleting trước, sau đó dọn file và transaction xóa user index/index state/participation/session row. Không dùng index để khôi phục transcript bị mất hoặc bỏ checksum guard.
- `session_search`: query/scope/session_id/match_mode/limit/cursor. Terms dùng FULLTEXT; substring escape ký tự LIKE, tối đa 128 candidate/message mỗi trang, cursor tiến qua cả candidate không khớp. Search lấy user content từ DB, không quét message file. Current session ưu tiên, còn lại theo score/độ mới; index thiếu hoặc publication pending được trả coverage không đầy đủ.
- `session_read`: conversation/timeline, sequence boundary, cursor/limit; đọc snapshot JSONL/timeline qua FileService, không re-enter writer lock. Record lớn trả fragment UTF-8 có offset và cursor để đọc đủ; không cắt âm thầm. Cursor đọc neo checksum prefix ở watermark, không stale chỉ vì timeline append thêm event của chính tool.
- Server bind HistoryContext từ owner/project/profile/version/current session. Session khác chỉ đọc khi profile đã tham gia, cùng owner/project; session hiện tại được đọc ngay lượt đầu. Recheck user active/Admin, project active, profile enabled/version và current session binding. Session ngoài quyền trả NotFound, không lộ nội dung.
- Capability `SessionHistory`, handlers/schema/persistence/default project policy và catalog history riêng. Timeline validator dùng `is_chat_tool` với HISTORY_TOOLS, round-trip test bao gồm cả hai tên. Generic MCP không có history context bị từ chối và tools/list không expose hai tool; không mở quyền private .forgerust bằng file_read/code_grep.
- Usage guides: `src/modules/tools/tool-usage/session_search.md`, `session_read.md`; validation error có usage_ref. CLI có nhãn tìm/đọc session và compact arguments. Dùng log/correlation hiện hữu, không thêm raw history logging.

## Evidence ban đầu

- `history_tools_database_provider_flow`: PASS trên MariaDB schema disposable và provider OpenAI-compatible loopback; provider gọi cả session_search/session_read trong tool turn rồi nhận result và trả lời. Không gọi provider thật hoặc ghi fixture user vào DB ứng dụng.
- Flow kiểm tra SQL FULLTEXT, substring tiếng Việt/ký tự %, _, user row idempotency, không replay provider khi retry, profile cùng model không tự có quyền, khác owner, history/timeline và transcript không đổi khi đọc, backfill, crash sau replace file trước SQL publish, recovery và delete dọn index.
- `history_cursor_binding_rejects_scope_changes`: PASS; cursor khác profile/tool bị từ chối.
- `chat_tools_roundtrip_preserves_guards`: PASS, bao gồm session_search/session_read.
- Registry fresh bootstrap test: PASS với expected catalog mới và bootstrap replay không nhân đôi.
- `cargo check --all-targets`: PASS tại lần kiểm tra trước các ca pagination cuối. Có warning nền; không xóa test/assertion để che failure.
- `cargo build --bins`: PASS cho CLI/server debug tại lần build trước các ca pagination cuối. Không cài executable/config vào PATH hoặc restart server đang dùng.

Các lần fixture ban đầu phát hiện thiếu project identity metadata và khác biệt MariaDB BINARY/DECIMAL/collation. Đã bổ sung fixture project.json qua FileService, CAST SQL rõ kiểu và charset/collation nhất quán cho schema mới. Không sửa migration đã áp dụng; migration mới chỉ được chạy trong schema disposable. Fixture dùng catch-unwind để dọn root/schema sau assertion failure.

## Giới hạn và triển khai môi trường thật

- Chưa migrate DB ứng dụng. Trước khi khởi động server binary mới phải chạy `./target/debug/forgerust migrate`; nếu bỏ qua, startup compatibility có thể trả schema_incompatible. Không sửa checksum migration cũ hoặc bỏ migration gate.
- Startup sẽ backfill history có snapshot hợp lệ; dữ liệu corrupt/pending/busy không được coi là complete. Có thể chạy Admin rebuild theo trang để đối soát lại; failures cần xử lý trước khi kết luận index đầy đủ.
- Terms chịu stopword/token/collation của MariaDB. Substring bounded theo 128 message candidates, thay cho ngân sách 20 session đề xuất trong kế hoạch. Chưa có benchmark tải lớn hoặc chứng minh latency production; không khẳng định tìm toàn kho là tức thì.
- Search cursor hiện dùng offset trong snapshot scoped có watermark và fingerprint metadata, không phải keyset thuần. Concurrent metadata thay đổi có thể yêu cầu bắt đầu search mới; cursor không cấp quyền. Cần benchmark trước khi tối ưu cursor/index cho kho lớn.
- Reader file tuân cap message store hiện hữu; transcript vượt contract hiện tại không được âm thầm đọc bỏ guard. Prefix bị sửa sẽ reject cursor, append thuần được phép trong phần chưa đọc.
- Không có live-provider/PTY hoặc Remote CI mới cho history; không nâng kết quả CI thất bại từ workstream trước thành PASS. Native continuation/provider-specific/full regression nằm ngoài targeted validation của thay đổi này.
- Full process-crash matrix, race thu hồi quyền/append/delete đồng thời, benchmark tải lớn và recovery evidence participation chỉ có trong continuation journal mà chưa có phản hồi message hoàn tất chưa được nghiệm thu toàn bộ. Authorization luôn fail closed nếu thiếu bằng chứng participation; không suy đoán theo tên model.

Trạng thái: implementation có local production-path evidence; acceptance mở rộng còn PARTIAL theo các giới hạn trên. Kết quả lần kiểm thử pagination/final build được ghi bổ sung bên dưới sau khi hoàn tất.

## Bổ sung kết quả cuối — 2026-12-20

Đối chiếu báo cáo trên: implementation/index/authorization/backfill đã có evidence local ban đầu; pagination và build sau cùng còn đang chờ, production migration/live/Remote CI và benchmark vẫn chưa có. Bổ sung này chỉ đóng các ca targeted cuối; giữ nguyên các giới hạn acceptance mở rộng.

| Kiểm tra trên source cuối | Kết quả |
|---|---|
| `cargo test --lib history_tools_database_provider_flow -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored; 6,58 giây chạy fixture, không tính compile |
| `cargo test --lib history_cursor_binding_rejects_scope_changes -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored |
| `cargo test --lib chat_tools_roundtrip_preserves_guards -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored |
| `cargo test --test mcp_cli_tools_local_mutation fresh_registry_code_search_is_default_project_tool -- --test-threads=1` | 1 PASS, 0 FAIL, 0 ignored |
| `cargo test --test chat_sessions_api -- --ignored --test-threads=1` | 2 PASS, 0 FAIL, 0 ignored, MariaDB disposable |
| `cargo test --lib cli::commands::chat_session::live_wait::tests -- --test-threads=1` | 5 PASS, 0 FAIL, 0 ignored |
| `cargo check --all-targets` | PASS, warning nền còn tồn tại |
| `cargo build --bins` | PASS, CLI và server debug |
| `cargo fmt --all --check`, `git diff --check` | PASS |

API suite mặc định ban đầu trả 2 ignored; không tính lượt đó là PASS. Đã chạy lại tường minh với `--ignored` như bảng. Lần fixture cuối sửa CAST kết quả IS_USED_LOCK trong helper chờ nhả lock để không phụ thuộc MariaDB trả INT/BIGINT theo giá trị; không bỏ lock guard production.

Flow cuối bổ sung evidence: trang conversation gần nhất → cursor về lượt trước; cursor thay limit bị từ chối; list/search query rỗng; record UTF-8 lớn được ghép đầy đủ từ nhiều fragment và mỗi response dưới 64 KiB; profile version stale và project override bị từ chối. Reader cursor được neo vào prefix watermark thay vì checksum toàn timeline để event append của chính tool không tự làm stale snapshot. Chưa có PTY/live provider test riêng cho pagination.

Binary build tại `target/debug/forgerust` và `target/debug/forgerust-server`; chưa install vào PATH, chưa migrate database ứng dụng, chưa restart server. Trình tự để dùng thật: migrate bằng CLI mới → restart server binary mới → mở terminal CLI mới. Không cần sao chép nội dung message cũ thủ công; startup backfill hoặc endpoint rebuild dùng file canonical hiện hữu.
