# MCP bước 2 — Canonical timeline và khôi phục session report

Ngày: 2026-12-17.

## Tóm tắt trạng thái trước

Bước 1 đã hoàn tất binding/profile version/timeline checkpoint metadata. Chat vẫn dùng transcript JSONL cũ; chưa có canonical timeline, tool chưa bật và restore chỉ khôi phục ChatTurn.

## Đã code

- Tạo `src/modules/chat_sessions/timeline.rs`.
- Thêm `TimelineEvent` typed với:
  - schema version;
  - event ID;
  - session-wide sequence;
  - turn sequence;
  - event type;
  - bounded content;
  - timestamp.
- Thêm codec JSONL strict:
  - reject duplicate/gap/out-of-order sequence;
  - reject malformed/unknown fields;
  - giới hạn payload 1 MiB/event và file 8 MiB;
  - reject newline/control content ở boundary;
  - dùng session ID validation để kiểm tra event ID.
- Thêm unit test roundtrip và reject sequence gap.
- Export module nội bộ để bước tích hợp FileService tiếp theo dùng chung.

## Validation

| Lệnh | Kết quả |
| --- | --- |
| `cargo fmt --all` | PASS |
| `cargo test --lib modules::chat_sessions::timeline -- --test-threads=1` | PASS — 1 passed, 0 failed, 0 ignored |

## Chưa hoàn tất của Bước 2

- Chưa tạo `.forgerust/messages/session-<id>/timeline.jsonl`.
- Chưa nối append/checksum/recovery qua FileService.
- Chưa tích hợp create/history/message.
- Chưa migrate projection từ session cũ.
- Chưa thay renderer CLI/API để đọc timeline.
- Chưa có bằng chứng quit/open hoặc restart không tạo provider/tool call.
- Chưa chạy MariaDB timeline integration.

## Acceptance

Bước 2: **PARTIAL — timeline codec completed, persistence/restore integration not completed**.

Tool MCP chưa bật. Bước tiếp theo là nối timeline path và FileService persistence, sau đó thêm legacy projection và restore tests.


## Revision update — persistence, legacy projection và restore

### Đã code

- Thêm migration `20261217000300_chat_timeline_checkpoint` với checksum/timeline pending checkpoint và tombstone deletion.
- Mở rộng model/repository cho `timeline_sha256`, pending timeline intent, deletion state và timeline availability.
- Tạo canonical timeline codec typed:
  - user/assistant/tool/status payload;
  - session-wide sequence;
  - correlation tool call/result;
  - reference kết quả lớn;
  - secret-key redaction;
  - bounds và checksum reference.
- Thêm `timeline_store`:
  - đọc/ghi canonical qua FileService;
  - CAS theo checksum;
  - durable intent/finish/clear;
  - legacy transcript projection idempotent;
  - bounded page có snapshot checksum;
  - tool detail theo owner/project/session.
- Session create/history/message đều đồng bộ timeline; session cũ không có timeline được project từ ChatTurn mà không bịa tool event.
- Delete dùng tombstone và xóa transcript/timeline/reference theo checksum; không tái tạo lịch sử sau retry.
- Restore chỉ đọc dữ liệu, không gọi provider hoặc dispatch tool.

### Validation mới

- `forgerust migrate`: PASS.
- `cargo check --all-targets`: PASS.
- `cargo test --lib modules::chat_sessions::timeline -- --test-threads=1`: PASS — 2 passed.
- `cargo test --test chat_sessions_cli --no-fail-fast`: PASS — 3 passed.
- `cargo fmt --all`: PASS.

### Giới hạn còn lại

- Chưa có MariaDB/FileService integration test thực thi canonical timeline create/append/crash/delete trên disposable schema.
- CLI hiện vẫn render ChatTurn history; timeline page/detail API chưa được nối vào renderer terminal.
- Chưa có tool call production để chứng minh interleaving assistant/tool/assistant; MCP tool vẫn chưa bật.
- Chưa có server restart/quit PTY evidence chứng minh zero provider/tool call khi restore.
- N6 chưa chạy.

Acceptance Bước 2: **PARTIAL** — persistence/legacy projection đã code và targeted compile/tests PASS, nhưng restore integration evidence và timeline UI/API nghiệm thu còn thiếu.
