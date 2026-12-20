# Chat session management plan

## Current status

Phần chat văn bản hiện đã hỗ trợ nhiều lượt trong một process, nhưng lịch sử chỉ nằm trong RAM của CLI. Chưa có session_id, bảng database cho session/message, route mở lại session, hoặc CLI quản lý session. Thoát CLI sẽ mất lịch sử.

## Mục tiêu

Thêm session bền vững cho chat text, vẫn giữ provider routing hiện tại (provider quyết định transport), không thêm tools, MCP, project context hoặc edit workflow ở phase này.

## Thiết kế lưu trữ

Mỗi session có một `session_id` đúng 12 ký tự hex thường, sinh ngẫu nhiên bằng nguồn cryptographic của Rust. Ví dụ `a4f09c18b2de`. Không dùng UUID dài.

Mỗi session có một file JSONL riêng dưới root của project:

```text
.forgerust/messages/session-<session_id>.jsonl
```

Database lưu `id` dạng `CHAR(12)` với collation nhị phân và unique trong phạm vi hệ thống. Khi tạo phải kiểm tra collision; nếu trùng thì sinh lại tối đa số lần bounded rồi trả lỗi an toàn.

Mỗi dòng là một lượt trao đổi owner và agent:

```json
{"sequence":1,"owner":{"content":"Xin chào","created_at":"..."},"agent":{"content":"Chào anh","profile_id":1,"provider":"anthropic","model":"claude-haiku-4-5","created_at":"..."},"status":"completed"}
```

Lượt lỗi vẫn ghi owner nhưng để agent null và lưu mã lỗi an toàn:

```json
{"sequence":2,"owner":{"content":"Đọc README"},"agent":null,"status":"failed","error_code":"BAD_GATEWAY"}
```

Không ghi JWT, API key, hidden reasoning, tool payload hoặc raw provider response. Content chỉ là text hội thoại và response text hoàn chỉnh.

Database không lưu nội dung message. Bảng `chat_sessions` chỉ giữ metadata và tham chiếu file:

- `id`, `owner_user_id`, `project_id`, `profile_id`, `title`, `status`.
- `message_file`, `file_sha256`, `last_sequence`, `created_at`, `updated_at`, `closed_at`.

Mỗi session chỉ có một file JSONL; không tạo file riêng cho từng lượt. `file_sha256` là checksum của file đã commit, dùng phát hiện thay đổi ngoài transaction.

## Ghi và đọc file

- Tất cả đường dẫn được resolve qua FileService và bị giới hạn trong project root.
- Tạo session tạo file JSONL rỗng bằng transaction atomic.
- Ghi lượt dùng append an toàn; nếu FileService không hỗ trợ append, đọc overlay hiện tại rồi atomic replace.
- Sau khi ghi, tính checksum và cập nhật metadata database trong cùng workflow; không cập nhật database nếu file commit thất bại.
- Đọc session kiểm tra owner, project, checksum và giới hạn số dòng/tổng byte trước khi gửi lịch sử cho provider.
- Close/reopen chỉ đổi metadata database, không xóa file.
- Xóa session là thao tác riêng, không nằm trong phase này.

## HTTP API

- POST /api/admin/chat/sessions — tạo session, chọn profile enabled.
- GET /api/admin/chat/sessions — liệt kê session của user.
- GET /api/admin/chat/sessions/{session_id} — đọc metadata và history bounded.
- POST /api/admin/chat/sessions/{session_id}/messages — thêm user message và gọi profile.
- POST /api/admin/chat/sessions/{session_id}/close — đóng session idempotent.
- POST /api/admin/chat/sessions/{session_id}/reopen — mở lại session thuộc user.

Route cũ /api/admin/agents/{profile_id}/chat giữ tương thích trong giai đoạn chuyển tiếp.

## Quy tắc nghiệp vụ

- Session thuộc đúng user tạo ra; user khác không đọc hoặc ghi được.
- Chỉ profile enabled mới được dùng.
- Provider, gateway và model lấy từ snapshot profile server-side.
- Tải history theo sequence, giới hạn message và tổng byte trước khi gọi provider.
- Chỉ ghi assistant sau response hoàn chỉnh; lỗi upstream không ghi assistant giả.
- Concurrent writes phải serialize để không trùng sequence.
- Close ngăn message mới; reopen không xóa history.
- Không lưu JWT, API key hoặc response upstream thô vào log.

## CLI

- forgerust chat session create --profile-id <id> [--title <title>]
- forgerust chat session list
- forgerust chat session open --session-id <id>
- forgerust chat session close --session-id <id>
- forgerust chat --session-id <id>

Không có session_id thì CLI hỏi tạo mới hoặc chọn session đang mở. Khi mở session, CLI tải history từ server; bản sao trong RAM chỉ là cache tạm.

## Kiểm thử mục tiêu

- Migration trên disposable database.
- Create/list/open/close/reopen.
- History đúng thứ tự và giới hạn byte.
- Cross-user isolation.
- Profile disabled/deleted bị chặn.
- Anthropic và OpenAI dùng đúng transport.
- Upstream failure không ghi assistant.
- Concurrent messages không trùng sequence.
- CLI mở lại session sau khi process trước thoát.
- Route cũ vẫn tương thích.

## Thứ tự triển khai

1. Migration và model/repository.
2. Service authorization, bounded history và transaction.
3. HTTP routes và DTO.
4. CLI session commands và session_id.
5. Targeted tests.
6. Build, cài CLI và nghiệm thu reopen thực tế.

## Ngoài phạm vi

Chưa triển khai chuyển agent giữa profile trong cùng session, task dài, tools, FileService, overlay edit, approval hoặc project context.
