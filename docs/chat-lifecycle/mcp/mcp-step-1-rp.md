# MCP bước 1 — Binding và schema timeline report

Ngày: 2026-12-17.

## Tóm tắt trạng thái trước

Bước 1 trước revision này mới có khảo sát và contract trong `mcp-step-1-contract.md`; chat session chỉ có `profile_id`, `last_sequence` và checksum transcript. Chưa có profile version snapshot hoặc timeline sequence metadata. Tool MCP chưa được bật trong chat.

## Đã triển khai

- Thêm migration `20261217000100_add_chat_session_binding_timeline`:
  - `chat_sessions.profile_version BIGINT UNSIGNED NULL`;
  - `chat_sessions.timeline_sequence BIGINT UNSIGNED NOT NULL DEFAULT 0`;
  - constraint profile version >= 1 khi có giá trị;
  - index project/profile/profile_version.
- Giữ nguyên các migration đã áp dụng; migration mới chạy thành công qua CLI:
  `Database migrations completed successfully.`
- Mở rộng `ChatSession` và `SessionInfo` với profile version và timeline sequence.
- Khi tạo session, profile được đọc từ database và version hiện tại được ghi vào row; client không được gửi profile version.
- Khi gửi message, nếu profile đã đổi version so với session thì từ chối với `Agent profile changed; reopen with a new session`; không tự đổi gateway/model.
- Commit checksum transcript cập nhật `timeline_sequence` cùng checkpoint; giữ `last_sequence` tương thích.
- JSON fixture/API cũ thiếu field mới vẫn decode được nhờ default serde cho metadata public.

## Validation

| Lệnh | Kết quả |
| --- | --- |
| `forgerust migrate` | PASS |
| `cargo fmt --all --check` | PASS |
| `cargo check --all-targets` | PASS |
| `cargo test --test chat_sessions_cli --no-fail-fast` | PASS — 3 passed, 0 failed, 0 ignored |

## Giới hạn còn lại

- `profile_version` hiện nullable để tương thích session cũ; các session cũ chưa có snapshot version sẽ cần backfill/rebind policy trước khi mở MCP tool.
- `timeline_sequence` hiện metadata checkpoint; canonical `timeline.jsonl`, tool call/result event và restore đầy đủ chưa triển khai. Đây là bước 2.
- Chưa bật `file_read` hoặc bất kỳ MCP tool nào trong chat.
- Chưa có concurrent MariaDB integration evidence cho profile mutation giữa hai request; chưa chạy provider live hoặc N6 acceptance.
- Không thay `ChatTransport` bằng `InvokeRuntime`; chat text regression vẫn đi đường cũ.

## Acceptance

Bước 1 binding/schema: **COMPLETED targeted** với migration, model/repository/service binding và targeted validation nêu trên.

MCP chat và N6 vẫn **PARTIAL**; bước tiếp theo là Bước 2 — canonical timeline persistence và restore, trước khi bật tool.


## Revision update — backfill, profile mutation guard và binary migration gate

- Khôi phục migration `20261217000100` về đúng nội dung/checksum đã áp dụng; không sửa migration cũ.
- Thêm migration mới `20261217000200_backfill_chat_session_profile_binding`: backfill `profile_version` từ `agents.version`, chuyển cột thành `NOT NULL` và thêm foreign key profile. Session mồ côi hoặc còn NULL làm migration fail closed.
- Service message guard bắt buộc `row.profile_version == profile.version`; profile đổi version bị từ chối trước provider.
- Thêm integration test MariaDB (ignore, cần disposable CREATE DATABASE): tạo session, tăng `agents.version`, gửi message và yêu cầu HTTP 409.
- Thêm test embedded migrator xác nhận version `20261217000100` và `20261217000200` có trong mọi binary build.
- Rebuild và chạy `./target/debug/forgerust migrate` thành công; format/check và chat CLI tests vẫn PASS.

Acceptance Bước 1: **COMPLETED targeted + backfill/mutation guard implemented**. MariaDB mutation test chưa chạy vì cần disposable schema; Bước 2 timeline/restore và MCP tools chưa bắt đầu.