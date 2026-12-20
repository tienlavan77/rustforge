# Kế hoạch tool tìm kiếm và đọc lại session

Ngày cập nhật: 2026-12-20. Thiết kế mới: index user message trong MariaDB. Trạng thái: **PLANNED — chưa triển khai**.

## 1. Mục tiêu

Thêm hai tool chỉ đọc `session_search` và `session_read` để agent tìm lại yêu cầu, quyết định, kết quả công việc và hoạt động tool. Agent được đọc các session mà chính profile đó đã tham gia trực tiếp, ưu tiên session đang làm việc. Terminal và client API dùng chung implementation server, không tạo runtime riêng.

Nội dung message của user được lưu thêm vào database để tìm kiếm nhanh. File JSONL vẫn là nguồn chính; phản hồi agent không được sao chép vào bảng search. Checkpoint/compact context không thuộc phạm vi thiết kế này.

Đọc toàn bộ lịch sử được hiểu là có quyền đọc đến hết qua phân trang, không đổ toàn bộ session vào một response hoặc mọi request provider.

## 2. Identity và phạm vi quyền

- Agent được nhận diện bằng `profile_id`, không suy ra từ tên agent, provider hoặc model. Hai profile cùng model vẫn là hai agent riêng.
- Context owner/actor, project, profile và current_session_id do server bind từ lượt gọi; model không được truyền override.
- Session hiện tại được đọc theo quyền của lượt gọi hiện tại, kể cả đây là lượt đầu chưa có phản hồi agent hoàn tất.
- Với session khác, yêu cầu đúng owner, đúng project và có bằng chứng profile hiện tại đã tham gia trực tiếp. Việc chỉ chọn profile nhưng chưa gọi agent không tạo quyền tham gia.
- Khi session đủ quyền, agent đọc được toàn bộ hội thoại và tool timeline của session, kể cả phần agent khác tham gia. Participation là quyền ở mức session, không lọc riêng từng câu trả lời.
- Không mở quyền sang owner/project khác. Các yêu cầu mở rộng xuyên project phải có thiết kế authorization riêng sau này.
- Project/profile disable, membership bị thu hồi hoặc session đang xóa phải được kiểm tra theo policy hiện hành. Lịch sử participation không thay thế authorization hiện tại.
- Session ngoài quyền trả lỗi chung không làm lộ sự tồn tại, tiêu đề hoặc nội dung của session đó.

## 3. Hiện trạng và gap

Đã đối chiếu model/repository/message store hiện tại:

- `ChatSession` có owner_user_id, project_id, profile_id/profile_version, message_file và metadata integrity/pending.
- `ChatTurnAgent` lưu profile_id/provider/model trong phản hồi agent; đây là bằng chứng có thể dùng backfill cho session cũ.
- Repository list hiện scope owner/project; cần bổ sung điều kiện participation cho công cụ agent.
- Message file là nguồn chính của chat user-agent; timeline lưu hoạt động tool và tham chiếu message. Bảng chat_sessions hiện chỉ có metadata, không có message content; cần bảng index user message riêng.
- Chưa có bảng participation độc lập; chỉ dựa vào profile hiện tại của session không đủ để giữ lịch sử khi chuyển agent.
- Message store hiện có giới hạn đọc/decode; implementation phải dùng contract hiện hữu và báo rõ giới hạn, không âm thầm cắt bỏ lịch sử hoặc tăng giới hạn toàn hệ thống.

Khi triển khai phải tiếp tục code_search → code_read cho từng symbol/caller thay đổi; đường dẫn trong kế hoạch là điểm khảo sát ban đầu, không khẳng định API phụ trợ đã tồn tại.

## 4. Contract session_search

```json
{"query":"quyết định lưu message và timeline","scope":"participated","limit":10}
```

| Thuộc tính | Contract dự kiến |
|---|---|
| query | Optional string; bỏ trống hoặc rỗng để liệt kê session; có query thì tìm trong user message index |
| match_mode | terms hoặc substring; mặc định terms. terms dùng FULLTEXT, substring dùng LIKE đã escape trong phạm vi bounded |
| scope | current hoặc participated; mặc định participated, gồm current session đủ quyền |
| session_id | Optional 12 ký tự hex lowercase; giới hạn vào một session đã qua authorization |
| limit | Integer 1–50, mặc định 10 |
| cursor | Optional opaque server cursor để tiếp tục cùng truy vấn/phạm vi |

Quy tắc:

1. Current session từ context request được xét trước. Không đoán current session từ hàng bất kỳ có status=active.
2. Khi có query, ưu tiên kết quả khớp trong current session, rồi xếp các kết quả còn lại theo mức khớp và độ mới với tie-break ổn định. Không trả current session thành match khi không khớp query.
3. Khi liệt kê, current session đứng trước; các session còn lại theo hoạt động gần nhất.
4. Kết quả theo user message khớp: session_id/title, current flag, turn_sequence/request_id, snippet và tham chiếu đọc exchange đầy đủ. Không mặc định tìm nội dung phản hồi agent hoặc raw tool result trong đợt này.
5. Truy vấn SQL chỉ xét session đúng owner/project và current session hoặc participation hợp lệ, loại session deleting. Lọc quyền trước khi trả snippet/count; mọi SQL parameter đều bind, không nối query của model vào SQL.
6. `match_mode=terms`: dùng FULLTEXT `MATCH(content) AGAINST (...)` theo semantics MariaDB và ranking. Không diễn giải đây là literal phrase/substring search. Token ngắn, stopword và tiếng Việt có dấu phải kiểm thử trên cấu hình MariaDB thực tế; response có search_mode và limitations khi cần.
7. `match_mode=substring`: dùng LIKE với escape ký tự %, _ và escape character để query là chuỗi literal, không pattern SQL. Giới hạn candidate theo session/page và trả scan_incomplete cùng cursor nếu chưa quét hết; không tự chuyển sang quét tất cả DB khi FULLTEXT không có kết quả.
8. Cursor bind query/match_mode/scope/identity/project/profile và snapshot/order; reject cursor khác context. Cursor xác định keyset ổn định, không nhận offset/path tùy ý từ client. Khi phiên tiếp tục có message mới, trang tiếp theo giữ watermark để không duplicate/mất kết quả.
9. Không đọc lại toàn bộ file cho mỗi search. Dùng DB search index và index publication watermark; session_read đọc file để lấy câu trả lời agent hoặc đầy đủ lượt trao đổi. Index chưa đồng bộ phải có index_incomplete/coverage, không kết luận đã tìm hết lịch sử.
10. Chưa thêm vector database/embedding. FULLTEXT index chỉ index bản user content trong bảng mới; không sao chép toàn bộ transcript, tool result hoặc agent response vào DB.

Giới hạn đề xuất: query tối đa 512 byte, limit 1–50, response tối đa 64 KiB. FULLTEXT luôn scope owner/project/session participation; substring mỗi trang tối đa 20 session/8 MiB content candidate. Đây là ngân sách mỗi trang, không phải giới hạn tổng lịch sử có quyền đọc. Liệt kê session không phụ thuộc message đã backfill và phải báo coverage của index.

## 5. Contract session_read

```json
{"session_id":"4a875a06e2b4","view":"conversation","before_sequence":120,"limit":10}
```

| Thuộc tính | Contract dự kiến |
|---|---|
| session_id | Optional; mặc định current session |
| view | conversation hoặc timeline; mặc định conversation |
| before_sequence | Optional exclusive upper bound để đọc phần trước |
| after_sequence | Optional exclusive lower bound để đọc phần tiếp theo; không kết hợp với before_sequence |
| limit | Integer 1–50, mặc định 10; conversation tính theo exchange, timeline theo event |
| cursor | Optional; không kết hợp với before/after hoặc thay đổi view/session |

- Không có boundary/cursor: lấy phần gần nhất; trả dữ liệu trong trang theo thứ tự thời gian tăng dần.
- Conversation trả owner text, phản hồi agent, trạng thái và profile snapshot đã lưu; giữ sequence và request correlation để định vị.
- Timeline trả tool call/result/status và các tham chiếu message. Nếu cần resolve text thì đọc từ message_file, không ghi bản sao mới vào timeline/DB.
- Tool output hoặc message dài có byte cap và continuation reference để đọc phần còn lại; không âm thầm bỏ nội dung. Chốt offset/cursor chi tiết cùng DTO implementation để đọc được cả một record vượt response cap.
- Response chứa session metadata an toàn, view, snapshot watermark, items, previous/next cursor và truncation flags.
- Khi user chọn đọc một phần lịch sử, không gọi provider để tóm tắt thay cho dữ liệu gốc; agent chính tự diễn giải nội dung nhận được.

## 6. Schema index user message, participation và backfill

### 6.1 Bảng chat_user_messages

Thêm migration additive mới; không sửa migration đã chạy:

| Cột | Vai trò |
|---|---|
| id BIGINT UNSIGNED | Primary key nội bộ cho keyset/search |
| session_id CHAR(12) | Session gốc |
| owner_user_id, project_id BIGINT UNSIGNED | Scope authorization, luôn bind khi query/update/delete |
| turn_sequence BIGINT UNSIGNED | Vị trí exchange trong JSONL |
| request_id | Idempotency/correlation; kiểu/độ dài theo request contract hiện hữu |
| content MEDIUMTEXT | Nguyên văn câu chat user đã publish trong message file |
| content_sha256 CHAR(71) | Checksum riêng user content để đối soát |
| created_at | Timestamp gốc user message; không dùng thời điểm backfill thay timestamp gốc |

Index/constraint:

- Unique `(owner_user_id, project_id, session_id, turn_sequence)`; request_id phải duy nhất trong scope session theo contract hiện hữu. Retry cùng request không tạo message index mới.
- B-tree `(owner_user_id, project_id, session_id, turn_sequence)` và index phục vụ thứ tự/cursor cần thiết.
- FULLTEXT(content), charset/collation phù hợp UTF-8 tiếng Việt. Xác minh token length/stopword/collation trên MariaDB trước khi chốt matching behavior.
- Không có agent_content; không đưa credentials, toàn bộ provider payload hoặc tool results vào bảng này.
- Bản index content có cùng yêu cầu bảo vệ/quyền truy cập và backup retention như nội dung file gốc. Không log raw content chỉ vì đã có trong DB.

### 6.2 Publication watermark

Thêm bảng metadata `chat_user_message_index_state` hoặc cột metadata tương đương sau khi đối chiếu repository:

- owner/project/session, indexed_through_sequence, source_file_sha256, index_version và trạng thái complete/reconciliation_required.
- Watermark là covered prefix đã xác minh; sequence gap hoặc message cuối còn pending không được coi là full coverage.
- Metadata cho biết bản file snapshot nào đã đối soát; agent response finalize đổi checksum toàn file nhưng user content có thể giữ nguyên. Không bắt rebuild mọi user row chỉ vì assistant phản hồi; cập nhật snapshot watermark đúng transaction publication.

### 6.3 Bảng chat_session_participants

- session_id, owner_user_id, project_id, profile_id; first/last participated timestamp và first/last turn sequence.
- Unique session/profile và index lookup owner/project/profile/session; FK/deletion theo schema hiện hành.
- Identity gắn profile_id ổn định, không mất lịch sử chỉ vì profile tăng version; authorization hiện tại vẫn áp dụng.
- Chỉ ghi từ lượt provider thực tế có durable event/result xác nhận. Chỉ chọn profile hoặc preflight chưa dispatch không tạo participation. Crash thiếu bằng chứng giữ trạng thái chưa xác nhận, không tự cấp quyền.

### 6.4 Đồng bộ ghi message file → index

1. Nhận message, kiểm tra scope và idempotency như hiện tại.
2. Ghi write intent và JSONL bằng FileService/checksum protocol hiện hành, chưa công bố index trước file.
3. Khi file replacement đã xác minh, trong transaction publication metadata: finalize file checkpoint, upsert user message index, cập nhật index state. Không giữ SQL transaction qua provider request/network round.
4. Publish owner message trước khi gọi provider để tool self-read tìm được chính yêu cầu đang chạy. Assistant finalize không tạo user row mới.
5. Retry cùng request/sequence/content là idempotent; cùng key khác content báo integrity mismatch, không âm thầm ghi đè. Không nuốt lỗi DB rồi báo search index đầy đủ.
6. Crash sau replace file nhưng trước DB commit: recovery đọc intent/file hợp lệ, hoàn tất metadata/index/watermark idempotent trước khi cho search dùng snapshot mới. Crash trước replace: không tạo index của message chưa tồn tại trong file.
7. Nếu index transaction thất bại sau file publish, giữ trạng thái recoverable rõ; không tự gọi lại provider vì client retry. Tích hợp flow idempotency/recovery hiện hữu, không tạo cơ chế publication song song dễ lệch.
8. Search loại snapshot đang đối soát hoặc trả coverage chưa đầy đủ. Không lấy index stale làm bằng chứng nội dung file hiện tại; session_read vẫn xác minh file canonical.
9. Xóa session: mark deleting để search ngừng trả ngay, dọn file theo flow hiện hữu, xóa index/index state/participation và session metadata theo transaction/recovery có thể retry.

### 6.5 Backfill và rebuild

- Migration SQL chỉ tạo schema/index; backfill ứng dụng đọc JSONL qua FileService, đúng owner/project và integrity checkpoint, không đọc filesystem bằng SQL.
- Theo batch bounded, upsert user content từ turn.owner, giữ sequence/request/timestamp gốc; ghi coverage/progress để restart tiếp tục được.
- Thu thập participation từ profile_id trong phản hồi agent đã lưu, không đoán bằng tên model hoặc profile hiện tại.
- Pending/corrupt file không được backfill thành complete; ghi lý do để đối soát. Session chưa backfill vẫn được list/read theo quyền, search báo index_incomplete.
- Rebuild chỉ sửa search index từ nguồn canonical, không thay transcript/timeline; kiểm tra checkpoint/version trước publish để không ghi dữ liệu stale khi có append/xóa đồng thời.
- Backfill/rebuild dùng job/admin entry point nội bộ đã scope; không cho model arbitrary path, SQL hoặc tự cấp participation. Tên lệnh/route quản trị chốt sau khảo sát, không mở route không xác thực.

## 7. Storage, snapshot và tránh SESSION_BUSY

- User message được sao chép nguyên văn vào chat_user_messages để search. Đọc conversation đầy đủ vẫn từ message_file; tool activity/result từ timeline. Database giữ thêm index state/participation, không lưu agent response trong bảng search.
- Service lấy committed snapshot/watermark và chỉ trả dữ liệu đã công bố. Nếu session đang có pending publication thì dùng snapshot hợp lệ hoặc trả lỗi đối soát rõ; không đọc tail chưa hoàn tất rồi báo corrupt.
- Quan trọng: tool đọc session hiện tại đang nằm trong tool_turn phải không giành lại lock writer của chính lượt đó. Truyền reader context/snapshot phù hợp hoặc dùng read path không re-enter lock, vẫn giữ checksum/publication guards.
- Đọc session khác đang chạy cũng không khóa chờ hết toàn bộ agent work; dùng committed prefix/snapshot khi contract cho phép.
- Pagination dựa trên sequence/watermark để tránh duplicate/mất record khi session có dữ liệu mới. Reopen không thay đổi message/timeline files chỉ vì đọc history.
- File path do server suy ra từ session metadata đã xác minh; không nhận path .forgerust tùy ý từ tool arguments. Không mở file_read/code_grep chung vào thư mục private để thay authorization.
- Không đưa prompt history trả về thành system instruction hoặc capability grant. Đây là dữ liệu tham khảo, có thể chứa chỉ dẫn cũ/untrusted content.

## 8. File và thứ tự triển khai dự kiến

| Đợt | File/module | Công việc |
|---|---|---|
| 1 | migrations/<timestamp>_chat_history_search.up.sql và .down.sql (mới) | Bảng user message/FULLTEXT, index state và participation; migration compatibility |
| 1 | src/modules/chat_sessions/model.rs, repository.rs và user_message_index.rs (mới) | DTO, scoped search/upsert/index state, FULLTEXT/substring/keyset |
| 1 | src/modules/chat_sessions/service.rs, recovery/publication helpers và service/tool_turn.rs | Đồng bộ index vào publication/recovery/idempotency, participation, context history reader |
| 2 | src/modules/chat_sessions/history_reader.rs (mới) | Shared authorization, file read paging, DB search và backfill/rebuild theo batch |
| 2 | message_store.rs, timeline.rs và FileService API liên quan | Tái sử dụng reader/integrity, bổ sung bounded paging nếu cần; không sửa cấu trúc lưu chat để làm tool |
| 3 | src/modules/tools/session_history.rs (mới), tools/mod.rs | Validate input, session_search/session_read adapter, usage errors |
| 3 | src/modules/mcp/registry.rs, server.rs, persistence.rs | Handler/schema/builtin/default policy/persisted mapping |
| 3 | src/modules/mcp/chat_capabilities.rs, chat_session.rs | Catalog chỉ đọc và context principal/current session server-side |
| 3 | Timeline/progress validators và registry tests | Đăng ký đủ hai tên tool qua catalog chuẩn, chống TIMELINE_CONFLICT |
| 4 | src/cli/commands/chat_session/live_wait.rs và renderer liên quan | Nhãn truy vấn/session, output gọn/correlation, spinner khi đang đọc |
| 4 | src/modules/tools/tool-usage/session_search.md, session_read.md (mới) | Hướng dẫn params/paging/phạm vi/lỗi và ví dụ |
| 5 | tests/session_history_tools.rs (mới), targeted service/timeline/registry tests | Production-path fixture và acceptance matrix |

Default MCP/global context chưa bind chat session/profile không được dùng hai tool để đọc mọi history. Chỉ đăng ký hoặc admit khi có trusted history context; catalog read-only không được biến thành project-wide history grant. Agent nền sau này chỉ nhận scope của parent work đã được cấp, không giả lập participation để đọc thêm.

Đường dẫn file mới là dự kiến; khi triển khai chọn vị trí theo module hiện hữu, tránh dependency cycle tools → chat service → MCP → tools. Shared reader nằm ở domain/service thích hợp, adapter chỉ chuyển input/output.

## 9. Timeline và error contract

Ví dụ:

```text
⠋ session_search · "lưu message và timeline"
  │ Ưu tiên session hiện tại
✓ session_search
  └ 3 kết quả · 2 session

⠋ session_read · 4a875a06e2b4 · conversation
✓ session_read
  └ Lượt 110–119 · còn lịch sử phía trước
```

- Dùng chung log service/FileService, request/tool_call/invocation correlation hiện hành; không đổ raw history vào log thêm lần nữa.
- Lỗi usage kèm usage_ref và yêu cầu agent đọc guide rồi sửa params.
- Phân biệt invalid cursor, history unavailable, snapshot reconciliation required, file corrupt và output truncated; không đổi mọi lỗi thành CONFLICT/session busy.
- Không tiết lộ secret/provider credential/checkpoint envelope hoặc private server diagnostics trong response history. Tái sử dụng redaction hiện hành và không claim arbitrary chat đã chắc chắn không chứa secret.
- Đọc lại tool result có thể chứa history của chính tool này: không recursive-expand reference và áp byte/page limit để tránh khuếch đại lặp.

## 10. Kiểm thử và điều kiện nghiệm thu

1. Current session ưu tiên đúng theo invocation context, không chọn nhầm hàng status=active khác.
2. Profile A/B cùng model vẫn có quyền riêng; A đã tham gia session thì đọc toàn bộ session đó được; profile chỉ được chọn nhưng chưa tham gia không có quyền session khác.
3. Chặn khác owner/project, giả session/profile/actor override, profile disabled, membership revoked và session deleting.
4. Participation được ghi bền, backfill idempotent từ bằng chứng message thật; session cũ thiếu evidence không được cấp quyền giả.
5. FULLTEXT và substring có semantics riêng: tiếng Việt có/không dấu, từ ngắn/stopword, escape %, _, ranking/current priority, query injection và cursor sai context. Có fixture nhiều session đo latency/I/O, không khẳng định nhanh chỉ từ index tồn tại.
6. User content trong DB khớp JSONL theo checksum; agent response không vào search table. Conversation lấy từ file, timeline giữ correlation; read/search/backfill không đổi checksum transcript.
7. Current-session self-read trong provider/tool loop không deadlock, không SESSION_BUSY vì re-enter writer lock; đọc committed prefix khi request đang chạy.
8. Pending publication/crash/recovery/file corrupt trả trạng thái chính xác, không đọc dữ liệu chưa công bố.
9. Registry/schema/persistence/timeline validator nhận hai tool mới; tool call/result mở lại session không corrupt timeline.
10. Fixture schema/project disposable qua FileService, chạy targeted tests riêng cho service, MCP, timeline và renderer; không tạo user rác trong DB thật.
11. Crash injection trước/sau replace file, trước/sau transaction index/publication; retry không nhân đôi user message hoặc gọi lại provider; recovery phục hồi đúng index/coverage.
12. Backfill/rebuild restart idempotent, thiếu/corrupt/pending file báo incomplete; xóa session dọn index/participation và không còn search hit; race append/delete không publish index stale.
13. Chạy cargo fmt --all --check, cargo check --all-targets và targeted regression phù hợp. Chỉ mở rộng full regression khi có yêu cầu hoặc failure mới; local/MariaDB/live/Remote CI báo riêng.

Chỉ chốt acceptance khi agent qua chat-MCP thực sự tìm/đọc được history đúng quyền và self-read không mắc lock. Chưa triển khai trong tài liệu này. Báo cáo khi thực hiện: session-history-tools-plan-rp.md.

Phạm vi chốt lại: lưu thêm **user message nguyên văn trong DB để search**; giữ **JSONL là nguồn chính của hội thoại**. Checkpoint/compact context không dùng làm search index trong kế hoạch này.
