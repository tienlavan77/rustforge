# Bước 5 — Kế hoạch triển khai `code_search` và `code_read` trong chat

Ngày lập kế hoạch: 2026-12-18.

## Mục tiêu

Mở rộng catalog read-only của chat từ `file_read` lên `code_search` và `code_read`, dùng đúng project/session/profile đã bind. Agent có thể tìm symbol hoặc file trong Code Index rồi đọc excerpt nguồn qua FileService trong cùng một lượt hội thoại. Kết quả phải được lưu vào canonical timeline, hiển thị trong terminal như các tool hiện có và khôi phục được sau `::quit`/reopen mà không gọi lại provider hoặc tool.

Bước này chỉ mở capability đọc mã nguồn. Không mở `edit_*`, `write_file`, `delete`, shell, test execution hoặc commit.

## Phạm vi và nguyên tắc bất biến

- `project_id`, owner, profile, gateway và model lấy từ session/database; không nhận từ tool arguments hoặc nội dung agent.
- `code_search` chỉ đọc index của project đã bind; không tự index, không đổi index và không đọc root tùy ý.
- `code_read` chỉ đọc file qua FileService, dùng kết quả index để xác định symbol/range; không mở file trực tiếp bằng `std::fs`.
- Mọi tool call/result đều gắn `session_id`, `project_id`, `request_id`, `turn_sequence` và `event_id`.
- Kết quả lớn phải bounded/truncated; không đưa secret, credential, absolute path hoặc raw provider payload vào timeline/event.
- Checksum/index version là evidence. Nếu source hoặc index đã đổi, trả lỗi stale rõ ràng để agent tìm lại; không đọc im lặng từ snapshot cũ.
- Reconnect/reopen chỉ đọc timeline đã lưu, không thực thi lại search/read.
- Giữ nguyên transport Anthropic/OpenAI hiện tại và input broker/renderer của Bước 4.

## Thiết kế luồng end-to-end

```text
provider tool_call(code_search)
  -> ChatSessionService kiểm tra session/project/profile/catalog
  -> CodeSearchAdapter gọi code_index::search(project_id, request)
  -> persist tool.call + bounded tool.result vào timeline
  -> trả kết quả search gồm path/symbol_key/sha256/index_version/range
  -> provider tool_call(code_read)
  -> kiểm tra path/symbol/expected_sha256 thuộc kết quả/index project
  -> CodeReadAdapter gọi tools::code_read qua FileService + CodeCache
  -> persist tool.call + bounded excerpt/result evidence
  -> provider tiếp tục trả assistant text
  -> renderer hiển thị tool.started/tool.finished và assistant response
```

Một lượt được phép có nhiều vòng text → tool → text, nhưng vẫn giữ giới hạn continuation hiện có. `code_read` không chấp nhận `start_line`/`end_line` do caller tự chọn nếu contract index yêu cầu server tự resolve; nếu cần đọc range tương lai phải thêm contract riêng và test authorization.

## File/module cần sửa

### 1. Catalog và adapter chat

**`src/modules/mcp/chat_session.rs`**

- Đổi `ChatMcp::create` từ catalog chỉ có `file_read` sang catalog chính xác gồm `file_read`, `code_search`, `code_read`.
- Lấy schema từ trusted registry sau `initialize`/`tools/list`, sau đó kiểm tra allowlist đúng thứ tự và không có tool dư.
- Thêm phương thức `search(...)` và `read_code(...)`, đều truyền project context từ session nội bộ.
- Chuẩn hóa lỗi MCP thành mã an toàn: `index_unavailable`, `stale_index`, `stale_source`, `ambiguous_symbol`, `path_outside_project`, `result_too_large`.
- Không expose `code_grep` hoặc mutation tools trong chat của Bước 5.

**`src/modules/mcp/registry.rs` và `src/modules/mcp/server.rs`**

- Kiểm tra schema/handler production đã có cho `code_search` và `code_read`.
- Tách hàm build read-only catalog dùng chung để chat không tự dựng schema khác với MCP server.
- Giữ `run_tool` project-bound; reject mọi argument cố override project/root/index.
- Nếu handler hiện trả metadata dư, thêm projection bounded riêng cho chat thay vì thay đổi contract MCP bên ngoài.

### 2. Provider tool parsing và continuation

**`src/modules/agent_profiles/chat_tools.rs`**

- Mở parser từ chỉ `file_read` sang ba tool read-only.
- Validate strict arguments:
  - `code_search`: query tối đa 512 ký tự, limit tối đa 50, path/kind/language/relation đúng enum/length.
  - `code_read`: path tương đối, symbol hoặc symbol_key bounded, `expected_sha256` đúng định dạng.
- Giữ thứ tự block và correlation ID của Anthropic tool use/OpenAI function call.
- Reject tool name ngoài catalog hoặc argument unknown theo schema.

**`src/modules/agent_profiles/chat_transport.rs`**

- Cấp catalog ba tool cho Anthropic Messages và OpenAI Responses.
- Dùng schema canonical từ `ChatMcp`, không copy một schema thứ hai trong transport.
- Giữ mapping tool result đúng `tool_use_id`/`call_id` và bounded context budget.

### 3. Chat service và timeline

**`src/modules/chat_sessions/service.rs` và các module service hiện có (`service/tool_turn.rs`, `service/live.rs`, `service/timeline_store.rs`)**

- Mở rộng dispatch theo tool name: `file_read`, `code_search`, `code_read`.
- Trước dispatch kiểm tra session owner, project active, profile version, catalog snapshot và request scope.
- Với `code_search`, lưu query đã redacted, index version, graph version nếu có và số kết quả; không lưu toàn bộ index row ngoài giới hạn.
- Với `code_read`, lưu path tương đối, symbol/range, expected/current sha256, index version, byte count và trạng thái truncated; excerpt bị giới hạn theo policy.
- Persist `ToolCall` trước khi gọi handler và `ToolResult` sau khi handler hoàn tất; failure/cancel không được ghi thành completed.
- Tạo projection an toàn cho renderer: tên tool, query/path/symbol bounded, summary, status, checksum rút gọn.
- Không thay đổi sequence/checksum semantics của timeline Bước 2–4.

**`src/modules/chat_sessions/timeline.rs` và `src/modules/chat_sessions/events.rs`**

- Kiểm tra payload hiện tại đủ biểu diễn search/read; chỉ thêm field backward-compatible nếu thiếu (`index_version`, `symbol_key`, `range`, `stale` hoặc `truncated`).
- Decoder event cũ vẫn đọc được; event mới có schema version và giới hạn kích thước.
- Không lưu raw source body vào event stream nếu đã có result reference/bounded excerpt policy.

### 4. FileService, Code Index và cache

**`src/modules/tools/code_search.rs`**

- Tạo adapter request từ chat sang `SearchRequest` với `project_id` lấy server-side.
- Giữ filter path/language/kind/limit và relation policy hiện có.
- Kiểm tra publication/index status trước search; trả `index_not_ready` hoặc `stale_index` rõ ràng.
- Bảo toàn `sha256`, `index_version`, `start_line`, `end_line`, relation evidence và status trong response.

**`src/modules/tools/code_read.rs`**

- Dùng entry point indexed symbol hiện có, `CodeCache` bounded và FileService fingerprint.
- Bắt buộc kiểm tra project, path normalization, expected checksum và index/source freshness.
- Không cho caller gửi range tùy ý nếu chưa có evidence từ search; symbol ambiguous phải trả danh sách key bounded để agent retry.
- Không làm cache global vượt project key; cache hit không bỏ qua kiểm tra freshness/authorization.

**`src/modules/files/service.rs` và `src/modules/code_index/search_repository.rs`**

- Chỉ sửa nếu adapter cần API bounded để lấy fingerprint/publication; không mở API đọc root thô.
- Giữ workspace read guard và project boundary.

## File mới cần thêm

**`src/modules/mcp/chat_code.rs`**

- Adapter typed giữa chat service và shared handlers.
- Chứa request/response projection, bounds và error mapping cho `code_search`/`code_read`.
- Không chứa logic SQL/index riêng đã có ở tool modules.

**`tests/chat_code_tools.rs`**

- Unit/contract tests cho catalog, schema, argument validation, project binding, stale/error projection và redaction.

**`tests/support/chat_code_fixture.rs`**

- Fixture project dưới `.forgerust/tmp` với source tổng hợp và disposable Code Index/MariaDB schema.
- Tạo publication/index version và checksum có thể kiểm soát; không dùng database nghiệp vụ.

**`tests/support/chat_code_pty.py`**

- PTY test binary CLI: search → read → assistant answer, hiển thị tool/result đúng cột, không duplicate khi progress + final timeline.

Chỉ thêm migration nếu phát hiện timeline hiện tại không đủ lưu metadata bounded. Ưu tiên dùng JSONL/FileService canonical timeline và metadata hiện có; không thêm bảng index phụ cho chat.

## Thiết kế CLI

### 1. Chat tích hợp

Luồng chính vẫn là:

```bash
forgerust chat --project-id <project_id>
```

Người dùng không phải chọn tool bằng command riêng. Khi provider trả `code_search` hoặc `code_read`, ForgeRust tự kiểm tra catalog/session/project rồi dispatch. Terminal hiển thị:

- `Đang gọi code_search` cùng query/filter đã rút gọn;
- `Đang gọi code_read` cùng path/symbol/range an toàn;
- tick, summary, checksum rút gọn và trạng thái stale/truncated;
- câu trả lời assistant sau khi continuation kết thúc.

`::quit`, `::session`, `::agent`, ESC và Ctrl+C tiếp tục là command/input control của chat; không chuyển thành tool call.

### 2. CLI trực tiếp để chẩn đoán và nghiệm thu

Thêm hai subcommand read-only dùng cùng service với chat:

```bash
forgerust code-search \
  --project-id <project_id> \
  --query "NativeBridge" \
  [--language rust] [--path src/modules] [--kind function] \
  [--limit 10] [--include-related] [--relation calls] \
  [--json]

forgerust code-read \
  --project-id <project_id> \
  --path src/modules/agent/bridge.rs \
  --symbol NativeBridge::authorize \
  [--expected-sha256 <sha256>] [--json]
```

Quy tắc:

- `--project-id` là scope đầu vào của CLI; server vẫn xác thực actor có quyền trên project và không tin dữ liệu do tool/provider gửi.
- Không cho `code-read` nhận root tuyệt đối, `start-line`/`end-line` tùy ý hoặc bypass checksum nếu symbol index yêu cầu evidence.
- Human output mặc định ngắn, có path, symbol, line range, status, checksum/index version và summary; không in toàn bộ file quá giới hạn.
- `--json` trả đúng DTO bounded để script/CI dùng được, không thêm secret/raw provider payload.
- Exit code ổn định: `0` thành công; `2` argument/schema; `3` unauthorized/project scope; `4` index chưa sẵn sàng; `5` stale source/index; `6` ambiguous symbol; `7` giới hạn kết quả/bytes; `8` lỗi dịch vụ.
- CLI dùng token/cache đăng nhập hiện có và không tạo chat session hay provider request.

### 3. File CLI cần sửa/thêm

- Sửa `src/cli/command.rs`: thêm `CodeSearch` và `CodeRead` với các option bounded.
- Thêm `src/cli/commands/code_search.rs` và `src/cli/commands/code_read.rs`: parse input, gọi API/service, format human/JSON và map exit code.
- Sửa `src/cli/commands/mod.rs` và dispatcher để đăng ký command.
- Thêm test contract vào `tests/code_tools_cli.rs`; nếu cần PTY riêng chỉ kiểm tra output/exit code, không gọi provider.

## Thiết kế API

### 1. API chat (bắt buộc)

Không tạo route provider riêng cho từng tool. Route hiện có tiếp tục là contract chính:

```text
POST /api/admin/chat/sessions/{session_id}/messages?project_id=<id>
```

Provider tool call được xử lý server-side qua catalog/session đã bind. Progress/events/timeline hiện có cung cấp output cho CLI và browser:

```text
GET /api/admin/chat/sessions/{session_id}/events
GET /api/admin/chat/sessions/{session_id}/progress
GET /api/admin/chat/sessions/{session_id}/timeline
```

Các route này không được nhận `root`, `provider`, `gateway`, `model` hoặc catalog tùy ý từ request body.

### 2. API read-only trực tiếp (nên có cho browser/diagnostic)

Để browser và automation tìm/đọc code mà không phải giả lập một lượt chat, thêm hai route admin scoped:

```text
POST /api/admin/projects/{project_id}/code-search
POST /api/admin/projects/{project_id}/code-read
```

Request `code-search`:

```json
{
  "query": "NativeBridge",
  "language": "rust",
  "path": "src/modules",
  "kind": "function",
  "limit": 10,
  "include_related": false
}
```

Request `code-read`:

```json
{
  "path": "src/modules/agent/bridge.rs",
  "symbol": "NativeBridge::authorize",
  "expected_sha256": "sha256:<64 hex>"
}
```

Response phải dùng cùng DTO với tool adapter:

- search: `project_id`, query/terms, index/graph version, bounded results, path, symbol key, line range, sha256, status;
- read: project/path/symbol, resolved range, current/index sha256, content bounded, total lines, truncated, stale flags.

### 3. API authorization và consistency

- JWT/Admin middleware và owner/project membership kiểm tra trước handler.
- `project_id` trên path phải khớp project được authorize; không lấy project từ provider/tool arguments.
- Handler gọi `ChatCodeAdapter`/shared tool service, không copy SQL hoặc FileService logic.
- Áp dụng cùng body/response limits, path normalization, checksum và stale policy như chat.
- Không lưu request trực tiếp vào chat timeline nếu gọi route diagnostic; chỉ ghi audit bounded nếu hệ thống audit yêu cầu.
- Không tạo provider request, MCP session mutation hoặc overlay khi gọi hai route read-only.

### 4. File API cần sửa/thêm

- Sửa `src/modules/chat_sessions/handler.rs` hoặc tạo `src/modules/tools/code_handler.rs` để đăng ký hai route.
- Thêm DTO request/response dùng chung trong `src/modules/mcp/chat_code.rs` hoặc module `src/modules/tools/api.rs`.
- Sửa `src/server/router.rs` để mount routes dưới middleware Admin hiện có.
- Thêm integration tests vào `tests/code_tools_api.rs`: authorization, project isolation, stale checksum, bounds, JSON shape và không phát sinh provider counter.

### Quyết định contract

CLI trực tiếp và API trực tiếp chỉ là các adapter read-only cho cùng implementation. Chat vẫn là luồng nghiệm thu MCP chính; CLI/API không được dùng để giả lập bằng chứng provider continuation hoặc thay thế N6 live evidence. Nếu phạm vi Bước 5 cần tối thiểu, có thể triển khai chat route trước và trì hoãn hai diagnostic route, nhưng khi browser/automation cần tìm đọc code độc lập thì nên bật cả CLI và API cùng lúc để giữ parity.

## Các giai đoạn code

### Giai đoạn 5.1 — Contract và catalog

1. Đối chiếu schema trusted registry với `code_search`/`code_read`.
2. Tạo `ChatCodeAdapter` và mở catalog chat đúng allowlist.
3. Thêm parser/provider schema cho cả Anthropic và OpenAI.
4. Viết unit test reject tool dư, project override, query/path vượt bound.

### Giai đoạn 5.2 — Search path

1. Nối `code_search` vào `tool_turn`.
2. Bảo toàn search evidence: path, symbol_key, sha256, index version, range.
3. Persist tool call/result và event runtime.
4. Test search theo project, filter/path, index chưa sẵn sàng, kết quả lớn và redaction.

### Giai đoạn 5.3 — Read path

1. Nối `code_read` vào continuation sau search.
2. Kiểm tra symbol ambiguity, stale checksum/index, FileService boundary và cache freshness.
3. Persist excerpt bounded và result metadata.
4. Test source đổi giữa search/read phải trả stale, không đọc nhầm nội dung.

### Giai đoạn 5.4 — Renderer và restore

1. Render `code_search`/`code_read` giống tool events Bước 4, không lộ raw body vượt bound.
2. Đảm bảo assistant text sau tool không bị lặp khi POST hoàn tất.
3. Quit/reopen hiển thị đúng thứ tự search → read → answer.
4. Cursor/reconnect chỉ đọc event, provider/tool counter không tăng.

## Kiểm thử bắt buộc

### Unit/contract

- Catalog chỉ gồm `file_read`, `code_search`, `code_read`.
- Schema strict và giới hạn query/path/symbol/limit/bytes.
- Unknown tool, unknown field, project override, absolute path và malformed checksum bị từ chối.
- Anthropic `tool_use` và OpenAI `function_call` map đúng result ID.
- Search result giữ evidence; read yêu cầu checksum/index phù hợp.

### MariaDB/FileService integration

- Dùng disposable schema/project trong `.forgerust/tmp`.
- Search → read → assistant continuation hoàn tất trong một session.
- Source đổi sau search: `stale_against_expected`/`stale_index` đúng, không trả PASS giả.
- Index thiếu/chưa publish, symbol ambiguous, path ngoài project và cross-project đều fail closed.
- Cache hit vẫn kiểm tra scope/fingerprint; reconnect không tăng provider/tool counter.
- Timeline có user → assistant pre-tool → search call/result → read call/result → assistant final đúng sequence.

### PTY/live targeted

- Chạy `forgerust chat --project-id <id>` với loopback provider fixture.
- Gửi yêu cầu tìm symbol rồi đọc source; kiểm tra user message xuất hiện ngay.
- Tool name/query/path/symbol/result hiển thị một lần, đúng padding/wrap.
- `::quit` không tạo provider request; reopen giữ timeline.
- ESC/Ctrl+C trong search/read giữ behavior Bước 4 và khôi phục prompt.

## Lệnh validation dự kiến

```bash
cargo fmt --all --check
CARGO_BUILD_JOBS=1 cargo check --all-targets
cargo test --lib modules::agent_profiles::chat_tools -- --test-threads=1
cargo test --lib modules::tools::code_search -- --test-threads=1
cargo test --lib modules::tools::code_read -- --test-threads=1
cargo test --test chat_code_tools --no-fail-fast -- --test-threads=1
cargo test --test chat_sessions_cli --no-fail-fast -- --test-threads=1
cargo test --test chat_sessions_api --no-fail-fast -- --ignored --test-threads=1
python3 tests/support/chat_code_pty.py target/debug/forgerust
git diff --check
```

Nếu integration fixture hoặc provider chưa sẵn sàng, ghi `NOT RUN`/`UNCONFIRMED`; không suy diễn từ unit test thành live N6 PASS. Không chạy full workspace regression mặc định ở Bước 5.

## Acceptance gate Bước 5

Bước 5 chỉ được đánh dấu **COMPLETED targeted/local** khi:

- Search/read chạy trong cùng chat session và cùng profile/project binding.
- Search evidence được dùng để read; stale/ambiguous/cross-project đều fail closed.
- Timeline và renderer giữ đúng thứ tự, không duplicate, không replay khi reopen/reconnect.
- MariaDB/FileService fixture và PTY targeted đều PASS.
- Không mở mutation tool hoặc thay đổi transport hiện có.

Live provider, full regression và Remote CI vẫn báo riêng theo gate release; không dùng targeted PASS để claim hoàn tất N6.
