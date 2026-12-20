# Server logging / Ghi log server

When the HTTP server starts, `LogService` configures one tracing subscriber for stderr and a persistent file. `FileService::server_log_writer` creates and owns the append writer; the logger does not open or write files directly.

Khi HTTP server khởi động, `LogService` cấu hình một tracing subscriber cho stderr và file bền vững. `FileService::server_log_writer` tạo và quản lý writer nối tiếp; logger không trực tiếp mở hay ghi file.

- Path / Đường dẫn: `.forgerust/log/forgerust-server.log`, relative to the server working directory / tính từ thư mục chạy server.
- Level / Mức log: existing `LOG_LEVEL` configuration / cấu hình `LOG_LEVEL` hiện có.
- Restart appends to existing logs / Restart ghi nối tiếp file cũ.
- File output has no ANSI escape codes / File log không chứa mã màu ANSI.
- New log directories use mode `0700`; new log files use `0600` on Unix / Thư mục và file log mới có quyền riêng tư trên Unix.
- Symlink directories and file destinations are rejected / Từ chối thư mục hoặc file đích là symlink.
- Each file is capped at 99 MB (99,000,000 bytes); writes rotate before exceeding it / Mỗi file tối đa 99 MB (99.000.000 byte), xoay trước khi vượt ngưỡng.
- Rotate on the first write of a new UTC day, including after restart / Xoay khi có lượt ghi đầu tiên của ngày UTC mới, gồm sau restart.
- Archives: `forgerust-server-YYYYMMDD-HHMMSS-<uuid>.log` / File đã xoay có thời gian UTC và UUID riêng.
- Remove only matching regular archives whose last modification is over seven days old, at startup and hourly when writing / Chỉ xóa archive thường đúng mẫu có lần ghi cuối quá bảy ngày, kiểm tra khi startup và mỗi giờ khi có ghi log.
- Retention runs on activity; idle servers clean up on the next write/startup. The 99 MB limit applies per file, not to the directory total / Khi server im lặng, dọn ở lượt ghi hoặc startup tiếp theo. Giới hạn 99 MB áp dụng mỗi file, không phải toàn thư mục.

Follow diagnostics / Theo dõi chẩn đoán:

```bash
tail -F .forgerust/log/forgerust-server.log
```

Existing tracing events from chat, tools, timeline validation, database startup and HTTP server shutdown flow to both sinks according to `LOG_LEVEL`. Call sites must log identifiers and error categories instead of credentials or raw chat/tool payloads. Configuration failures occurring before logging initialization still appear on stderr.

Các event tracing chat, tool, kiểm tra timeline, startup database và shutdown HTTP được ghi vào hai đầu ra theo `LOG_LEVEL`. Chỗ phát log phải dùng ID và loại lỗi thay cho credential hoặc payload chat/tool thô. Lỗi cấu hình trước khi khởi tạo logging vẫn xuất hiện ở stderr.

## Tool diagnostics / Chẩn đoán tool

The shared MCP dispatcher records `tool input received`, `tool output ready`, and `tool execution failed` with an operation ID, tool name, bound project ID, byte counts and elapsed milliseconds. Returned admission/handler errors retain their numeric MCP code and error category. Scope overrides and oversized requests are logged before dispatch. Raw arguments and output bodies are omitted.

Dispatcher MCP chung ghi đầu vào, đầu ra và lỗi kèm operation ID, tên tool, project đã bind, kích thước byte và thời gian mili giây. Lỗi admission/handler giữ mã MCP và loại lỗi. Request ghi đè scope hoặc vượt kích thước được ghi trước dispatch. Không ghi argument hay body output thô.

Chat MCP spans carry the tool name and MCP request ID. Timeline event failures carry session ID, project ID, request ID, turn sequence and stage `timeline_event`; debug logs distinguish saving from saved. Enable `LOG_LEVEL=debug` to see successful timeline checkpoints; errors remain visible at normal error/warn levels.

Span chat MCP có tên tool và MCP request ID. Lỗi event timeline có session ID, project ID, request ID, số lượt và stage `timeline_event`; log debug phân biệt bắt đầu lưu và lưu xong. Dùng `LOG_LEVEL=debug` để xem checkpoint timeline thành công; lỗi vẫn hiện ở mức error/warn.
