# Bước 2 — Kế hoạch code canonical timeline và khôi phục session

Ngày lập kế hoạch: 2026-12-17.

## Mục tiêu

Sau ::quit, restart CLI hoặc restart server, mở lại cùng chat session phải hiển thị đầy đủ nội dung theo đúng thứ tự:

```text
user message
→ assistant text trước tool
→ tool call
→ tool result
→ assistant text sau tool
→ lượt kế tiếp
```

Restore chỉ đọc dữ liệu đã lưu. Không gọi lại provider, không dispatch tool và không replay mutation.

## Phạm vi không làm trong bước 2

- Chưa bật MCP tool production.
- Chưa đổi ChatTransport sang tool-capable transport.
- Chưa mở overlay, edit, commit hoặc chạy lệnh.
- Chưa thêm plan/approval runtime.
- Không thay InvokeRuntime/NativeBridge bằng backend chat.
- Không sửa migration đã áp dụng; migration mới nếu cần phải có version mới.

## Contract dữ liệu

### Canonical timeline

Tạo file qua FileService:

```text
.forgerust/messages/session-<id>/
  timeline.jsonl
  tools-<invocation-id>.jsonl       # chỉ tạo khi bước 3 bật tool
  events-<invocation-id>.jsonl      # projection/event stream
  results/result-<tool-call-id>.json # kết quả lớn, khi cần
```

Mỗi record timeline có:

- schema_version
- event_id 12 hex hoặc ID host đã chuẩn hóa
- session_sequence tăng liên tục trong toàn session
- turn_sequence
- type: user.message, assistant.text, assistant.delta, tool.call, tool.result, turn.status, invocation.status
- invocation_id tùy chọn
- tool_call_id tùy chọn
- payload hoặc reference đã lọc secret
- created_at
- checksum/metadata reference nếu record tham chiếu file ngoài

Session lock/DB reservation cấp sequence; không dùng timestamp hoặc provider call ID để sắp xếp.

## Kế hoạch triển khai

### 1. Đọc và chốt boundary

Đọc lại qua FileService: chat_sessions/model.rs, message_store.rs, repository.rs, service.rs, handler.rs, cli/commands/chat_session.rs, FileService read/write/delete/checksum APIs và migration 17000100/17000200.

Ghi nhận checksum trước sửa. Không bypass FileService bằng std::fs trong production.

### 2. Tạo timeline model/codec

Tạo module src/modules/chat_sessions/timeline.rs:

- typed enum/struct với deny_unknown_fields;
- encode mỗi event thành một JSONL line;
- validate sequence bắt đầu từ 1 và tăng đúng một;
- giới hạn record/payload/file;
- reject duplicate/gap/out-of-order sequence;
- redaction schema cho JWT/API key/secret/header;
- giữ projection legacy ChatTurn độc lập để API cũ không vỡ.

Thêm bilingual module/function docs.

### 3. FileService timeline operations

Bổ sung helper trong message store/FileService:

- tạo đường dẫn canonical theo session ID đã validate;
- đọc bounded timeline;
- append atomically dưới session lock;
- ghi checksum/intent trước khi thay file;
- finish checkpoint sau khi FileService commit;
- xóa timeline cùng transcript khi delete session;
- phát hiện missing/corrupt/truncated file, không tự bỏ qua event.

Không ghi nội dung timeline vào SQL. SQL chỉ giữ checksum, sequence checkpoint, status và recovery intent.

### 4. Tích hợp create/history/message

- Create tạo timeline rỗng cùng transcript.
- History đọc timeline nếu có; session cũ không có timeline dùng projection xác định từ JSONL turn hiện tại.
- Message ghi event user và assistant vào timeline theo cùng session sequence.
- Nếu provider hiện trả một assistant text duy nhất, ghi một event assistant.text; không bịa tool event.
- Pending/failed/interrupted ghi status event rõ ràng.
- last_sequence giữ nghĩa turn sequence; timeline_sequence là checkpoint canonical.
- Nếu append lỗi sau khi transcript đã commit hoặc ngược lại, recovery phải phân biệt pending/committed và không render trùng.

### 5. Restore và terminal renderer

- API history trả timeline pagination/cursor version mới nhưng giữ response cũ tương thích.
- CLI mở session tải đủ timeline theo trang, render đúng thứ tự.
- Hiển thị trạng thái interrupted/unconfirmed nếu lượt đang chạy chưa có terminal receipt.
- ::quit chỉ đóng client; không xóa token/session/timeline.
- Mở lại không tạo request ID mới, không gọi endpoint provider và không dispatch tool.
- Browser sau này dùng cùng timeline API/event contract.

### 6. Tương thích và migration

- Không sửa migration đã applied.
- Session cũ profile_version đã backfill ở bước 1.
- Timeline thiếu được tạo lazy hoặc migration dữ liệu có kiểm soát; không tự dựng tool history không tồn tại.
- Legacy ChatTurn JSONL vẫn decode được; projection phải idempotent.
- Xóa session xóa transcript, timeline và references đúng project/checksum.

### 7. Test bắt buộc

Unit: encode/decode event JSONL; sequence tăng, duplicate/gap/out-of-order; malformed/unknown field/oversize; redaction; checksum và crash intent.

Integration/FileService: create/read/append/delete timeline; missing/corrupt/truncated timeline; concurrent append dưới session lock; recovery trước/sau append; legacy session projection.

CLI/API: user → assistant text thứ tự đúng; quit/open giữ toàn bộ nội dung; restart server/CLI giữ thứ tự; nhiều trang timeline; restore tạo 0 provider request và 0 tool execution; cross-owner/project không đọc được timeline; duplicate request không nhân đôi event.

### 8. Validation commands

```bash
cargo fmt --all --check
cargo check --all-targets
cargo test --lib modules::chat_sessions::timeline
cargo test --test chat_sessions_cli --no-fail-fast
cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1
git diff --check
```

MariaDB test dùng disposable schema/project trong .forgerust/tmp; không xóa database nghiệp vụ. Không chạy provider live hay N6 A/B/C ở bước 2.

## Acceptance gate Bước 2

Chỉ chuyển sang Bước 3 khi có evidence: canonical timeline tồn tại và checksum đúng; session sequence không trùng/gap khi concurrent; quit/open và restart phục hồi đầy đủ, đúng thứ tự; legacy session vẫn đọc được; restore tạo 0 provider/tool calls; cross-project/owner bị chặn; targeted tests PASS, ignored/blocked evidence ghi riêng.

Trạng thái sau khi viết kế hoạch: PLANNED — chưa code.