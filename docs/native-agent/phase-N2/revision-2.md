# Native Agent — Phase N2, Revision 2: Hướng dẫn code sau báo cáo N2

**Nguồn:** [N2 revision-1 report](revision-1-rp.md). Báo cáo xác nhận N2 **PASS local trong phạm vi transport offline**: `reqwest 0.12`/Rustls, endpoint policy, SSE bounded decoder, text/tool-use/tool-result mapping và full regression `429 passed / 0 failed / 4 ignored`. N2 chưa chứng minh fake HTTP loopback đầy đủ, cancellation khi I/O đang chờ, MCP/FileService production dispatch, orchestration nhiều request, CLI native hay live API.

## 1. Mục tiêu revision này

- Giữ nguyên ACP Codex/Claude và toàn bộ contract N1/N2 đã pass.
- Không thêm `anthropic-sdk-rust`, không spawn Claude CLI/ACP/Node.js.
- Dùng transport Rust hiện có làm lớp mạng; **N3 mới nối native agent với nền tảng ForgeRust**: catalog MCP `forgerust`, authorization, FileService, index/cache và EditWorkspace overlay.
- Bổ sung bằng chứng còn thiếu của N2 trước hoặc song song với N3: fake HTTP loopback thật, redirect/proxy rejection, body/line/wire limits, cancellation khi headers/body đang chờ, và không retry/replay POST.
- Không gọi API thật hoặc commit/push trong phase này.

## 2. Đọc và bảo vệ source trước khi sửa

Trước mỗi thay đổi, dùng workflow bắt buộc:

```text
code_search(include_related=true)
→ code_read(path, symbol, expected_sha256)
→ hiểu caller/callee/test
→ sửa
→ code_search lại
→ code_read lại bằng checksum mới
→ chạy validation
```

Các symbol cần đọc lại từ checksum trong report:

- `src/modules/agent/anthropic.rs` — endpoint policy, request builder, SSE stream/decoder, continuation mapping và tests.
- `src/modules/agent/contract.rs` — `NativeProvider`, `NativeEventStream`, `NativeRequest`, `ProviderEvent`, `Cancellation`, quota và state preconditions.
- `src/modules/agent/mod.rs` — module boundary.
- `src/modules/mcp/agent_session.rs` — trusted session binding, catalog/readiness, permission correlation và integrated-profile policy.
- `src/modules/mcp/server.rs` — ForgeRust MCP dispatch.
- `src/modules/files/agent_workspace.rs` — project root, snapshot/cache, FileService và overlay helpers.

Không suy ra relation từ tên file. Nếu search trả `related=[]`, chỉ claim symbol evidence, không claim caller/test graph.

## 3. Bổ sung N2 transport evidence còn thiếu

### 3.1 Fake HTTP loopback

Thêm test harness nội bộ trong module test hoặc test support riêng, chỉ bind loopback trên port động:

- ghi lại method, path, headers và bounded body;
- dùng API key giả và assert chỉ xuất hiện ở `x-api-key`;
- assert `anthropic-version`, `Content-Type`, `Accept`, `stream`, model và bounded `max_tokens`;
- trả response SSE theo các chunk TCP đã định trước, không phụ thuộc sleep;
- không dùng endpoint/credential thật và không để harness trở thành production route.

Test tối thiểu:

1. request hợp lệ tới đúng `POST /v1/messages`;
2. HTTPS endpoint policy, host/path/query/fragment/port invalid;
3. redirect trả về không được follow và server đích không nhận credential;
4. proxy environment không làm đổi route transport;
5. non-2xx, content type sai và error body vượt giới hạn được map thành typed error, không đọc toàn body;
6. POST không retry sau status lỗi, EOF, delta hoặc tool-use;
7. request serialize vượt quota bị chặn trước khi mở connection.

### 3.2 SSE boundary tests

Giữ giới hạn ở cả wire decoder và contract N1. Kiểm tra giá trị đúng ngưỡng và `MAX + 1` cho:

- tổng wire bytes;
- một line/frame;
- số event;
- số content blocks;
- text delta;
- tool input fragment và tổng tool JSON;
- unknown event/ping.

Chia UTF-8 và JSON fragment tại mọi boundary; kiểm tra LF/CRLF, nhiều `data:` line, comment, blank event separator và EOF giữa frame. Không cấp phát theo `index` từ provider. Không phát `ToolCall` trước `content_block_stop`; không phát success nếu thiếu `message_stop` hoặc có block chưa đóng.

### 3.3 Cancellation thật ở lớp HTTP

`Cancellation` N1 là cooperative signal; report N2 chưa chứng minh I/O cancellation thật. Bổ sung harness có barrier:

- server giữ response headers chưa trả, phát cancel, assert client future kết thúc trong deadline;
- server trả headers rồi giữ body, phát cancel, assert response/body bị drop và không còn event sau cancel;
- cancel lặp là no-op;
- race cancel với first event, `message_stop`, timeout và EOF;
- timeout tổng/idle không bị kéo dài bởi ping;
- nếu có task phụ, giữ `JoinHandle`, abort/join bounded và assert không còn task của harness.

Không claim cancel làm provider dừng suy luận hoặc không tính phí; chỉ claim client dừng đọc và giải phóng response khi có bằng chứng.

## 4. Nối native với ForgeRust MCP — N3 implementation

### 4.1 Tạo adapter catalog, không tạo tool runtime mới

Trong module native/MCP bridge:

1. nhận `HostContext::authorized` từ host đã bind actor/project/session;
2. kiểm tra readiness và lấy catalog từ `agent_session`;
3. chỉ chuyển catalog được phép thành Claude tool definitions;
4. giữ server logical duy nhất là `forgerust`;
5. giữ tên/đối số bounded, deterministic và không chứa token, endpoint, project override hay transaction override;
6. `direct_text_only` gửi `tools=[]` và từ chối `tool_use`; integrated profile phải có catalog đúng, không fallback thành text-only khi bridge lỗi.

N2/N3 không tự đọc `.mcp.json`, user MCP, project MCP, hooks, plugins hoặc config bên ngoài. “Không discovery bên ngoài” không ngăn agent khám phá **code trong project** bằng các tool ForgeRust đã cấp.

### 4.2 Correlate tool call

Khi transport phát `ProviderEvent::ToolCall`:

- kiểm tra session/turn/request envelope theo N1;
- map provider `tool_use_id` sang host `ToolCallId` mới, không dùng provider ID làm project/session identity;
- kiểm tra tool thuộc catalog và arguments là JSON object đã bounded;
- kiểm tra permission/project binding trước dispatch;
- chỉ sau đó gọi MCP `forgerust` qua server/dispatcher hiện có;
- trả `ToolResult` có host correlation và giữ provider `tool_use_id` để continuation serialize đúng;
- tool error là kết quả bounded có `is_error`, không panic, không đẩy raw error/secret vào model.

Không gọi FileService trực tiếp từ transport. Không cho model tự chọn server, path root, project ID, transaction ID hoặc credential.

### 4.3 Quy tắc đọc code: index/cache và FileService

- `code_search` đi qua index ForgeRust.
- `code_read` đi qua index/cache và checksum validation; không coi cache stale là source hiện tại.
- `file_read` là FileService path/range read, không chuyển thành `code_read`, không bắt buộc symbol/index lookup. Đọc theo bounded chunks, giữ `sha256`, `total_lines`, `next_line`, `next_byte_offset`, line-number option và source disk/staged.
- Native agent không được đọc filesystem trực tiếp. Mọi request phải đi qua MCP server và project root policy.

Bổ sung test chứng minh tool call của native nhận đúng project/session, range parameters được giữ nguyên và path ngoài root bị từ chối.

### 4.4 Sửa code qua overlay

N2 catalog hiện chỉ biểu diễn read/search tools; **không lén thêm edit tool vào transport**. Khi N3 mở staged profile:

- dùng EditWorkspace/overlay hiện có, không ghi file thật từ native runtime;
- agent có thể đọc lại staged content và xem diff;
- `edit_commit` vẫn là host-approval-only, không đưa vào catalog mặc định nếu policy chưa cấp;
- success, error, EOF, timeout, cancel và disconnect đều không implicit commit;
- test file trên disk không đổi trước approval, overlay đọc lại thấy bản staged, project/session khác không thấy overlay.

## 5. Giữ ranh giới phase

| Phase | Làm | Không claim |
|---|---|---|
| N2 revision-2 | Hoàn thiện HTTP loopback/cancel evidence và giữ transport bounded | API thật, MCP native, agent loop, CLI |
| N3 | Catalog + permission + MCP `forgerust` + FileService + overlay policy | N4 full orchestration/live cleanup |
| N4 | Nhiều request, transcript projection, tool task, cancel/deadline toàn lượt, cleanup | Claude Code parity |
| N5 | CLI backend `native-anthropic`, routing độc lập | fallback sang ACP |
| N6 | paid live smoke có consent sau offline pass | dùng live để thay test offline |

ACP `codex` và `claude` vẫn giữ nguyên executable/routing và acceptance. Native không fallback sang ACP; ACP evidence không thay native evidence.

## 6. Validation bắt buộc

Sau mỗi edit:

```bash
cargo fmt --all
cargo fmt --all --check
git diff --check
CARGO_INCREMENTAL=0 cargo check --all-targets
CARGO_INCREMENTAL=0 cargo test --lib modules::agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu thêm test target riêng, chạy target đó serial và ghi passed/failed/ignored. Không bật `--ignored` để biến live test thành PASS. Database test dùng disposable schema và dọn đúng resource sở hữu. Kiểm tra checksum ACP/transport trước-sau; report local không phải Remote CI.

## 7. Điều kiện hoàn tất revision-2 / bàn giao

Revision-2 chỉ được ghi PASS khi:

- fake HTTP loopback chứng minh request/headers/body và endpoint policy;
- redirect không làm lộ key;
- non-2xx/error body/unknown SSE/oversized frame được bounded và redact;
- text/tool-use/continuation giữ đúng provider ID và thứ tự;
- cancel/timeout khi headers/body đang chờ giải phóng client response/task trong deadline;
- N1 contract và ACP regression không đổi;
- code_search → code_read hậu kiểm symbol, caller/test mới với checksum;
- chưa có API thật, external discovery, CLI native, OpenAI/Codex native hay Remote CI thì ghi rõ NOT RUN/BLOCKED, không gọi là PASS.

Sau đó mới ghi `revision-2-rp.md` với source SHA/dirty tree, file/checksum, test counts, ignored tests, resource cleanup và giới hạn còn lại. Không commit/push nếu chưa được yêu cầu.
