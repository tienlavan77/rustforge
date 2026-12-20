# Agent profile R8 — Gỡ lỗi Anthropic Messages SSE gateway
# Agent profile R8 — Gateway protocol compatibility and safe diagnostics

Ngày: 2026-12-15  
Đầu vào: `docs/native-agent/agent-profile-r7.md`  
Blocker thực tế: `/invoke` trả `502 BAD_GATEWAY`, `outcome=Failed(Protocol)`, `cleanup=Closed`, `requests=1`, `events=0`

## 1. Mục tiêu R8

R8 chỉ gỡ blocker protocol giữa gateway và native Claude transport. Không mở phase kiến trúc mới, không viết lại agent loop, không đổi provider protocol.

Mục tiêu duy nhất:

```text
POST /v1/messages
  -> request Anthropic Messages có tools
  -> gateway trả Anthropic Messages SSE đúng contract
  -> ForgeRust decoder phát ProviderEvent
  -> TurnRunner xử lý text/tool_use
  -> MCP/FileService continuation
```

R8 phải xác định được lỗi nằm ở:

- request payload của ForgeRust không có hoặc làm mất `tools`;
- gateway trả SSE không đúng Anthropic Messages;
- decoder/transport của ForgeRust xử lý sai response hợp lệ;
- gateway không hỗ trợ tools dù text-only hoạt động.

Không được sửa bằng cách đổi sang endpoint không tồn tại hoặc protocol khác.

## 2. Protocol bắt buộc — không được đổi

Native Claude của ForgeRust dùng Anthropic Messages API:

```text
POST /v1/messages
x-api-key: <server-resolved-secret>
anthropic-version: 2023-06-01
content-type: application/json
accept: text/event-stream
```

`/v1/messages` hỗ trợ cả:

- text response;
- `tools` và `tool_choice`;
- `tool_use`;
- `tool_result` continuation;
- streaming SSE nhiều frame.

Không có endpoint Anthropic chuẩn `/v1/competition` để thay thế. Không đưa Claude vào `/v1/responses`; Responses là workstream khác và không thuộc R8.

MCP không được gửi nguyên protocol MCP lên Anthropic. ForgeRust phải:

```text
MCP/FileService tool catalog
  -> Anthropic tools definitions
  -> POST /v1/messages
  -> content_block.type=tool_use
  -> native MCP dispatcher
  -> content block tool_result ở request tiếp theo
```

Không dùng ACP hoặc Claude Code CLI fallback.

## 3. Chẩn đoán tối thiểu, không làm lộ dữ liệu

Bổ sung request-scoped diagnostic bounded ở transport/decoder boundary. Diagnostic chỉ được chứa enum và metadata an toàn:

```text
request_id
profile_id
project_id
request_number
request_tools_count
http_status
content_type_class
sse_frame_number
sse_event_name_class
sse_data_type_class
sse_stage
sse_reason
cleanup
```

Không ghi hoặc trả về:

- API key, `Authorization`, `x-api-key`;
- raw prompt/message;
- raw transcript;
- raw tool arguments hoặc tool result;
- raw SSE data/body;
- URL có secret/query credential;
- toàn bộ upstream error body.

Chỉ cho phép các enum cố định, không dùng chuỗi upstream trực tiếp:

```text
sse_stage:
  response_headers
  frame_parse
  message_start
  content_block_start
  content_block_delta
  content_block_stop
  message_delta
  message_stop
  eof

sse_reason:
  invalid_content_type
  invalid_frame
  invalid_json
  missing_type
  event_type_mismatch
  unexpected_event_order
  message_start_schema
  content_block_start_schema
  content_block_delta_schema
  content_block_stop_schema
  message_delta_schema
  message_stop_schema
  unsupported_provider_event
  unexpected_eof
```

`events=0` chỉ có nghĩa là chưa phát `ProviderEvent`; không được diễn giải nó thành “chắc chắn frame đầu tiên sai”.

## 4. Kiểm tra request ForgeRust gửi đi

Thêm test/diagnostic an toàn chứng minh request đầu tiên có:

```text
path=/v1/messages
stream=true
model=profile-resolved-model
max_tokens=bounded-value
tools_count=N
```

Không log model/prompt nếu policy hiện tại coi đó là dữ liệu nhạy cảm; có thể chỉ log `model_configured=true` và `tools_count`.

Nếu integrated invocation có MCP tools mà `tools_count=0`, sửa lỗi ở payload/catalog builder trước khi điều tra gateway.

Nếu `tools_count>0`, kiểm tra request JSON contract bằng test fixture, không dùng API key thật.

Payload phải giữ các trường Anthropic Messages cần thiết:

```json
{
  "model": "<configured-model>",
  "max_tokens": 256,
  "stream": true,
  "messages": [
    {"role": "user", "content": "<bounded test message>"}
  ],
  "tools": [
    {
      "name": "file_read",
      "description": "<bounded description>",
      "input_schema": {
        "type": "object",
        "properties": {"path": {"type": "string"}},
        "required": ["path"],
        "additionalProperties": false
      }
    }
  ]
}
```

Không nhận `endpoint`, `api_key`, `secret_ref`, `gateway` hoặc protocol từ request client.

## 5. Anthropic Messages SSE contract cần chứng minh

### 5.1 Text response

Gateway passthrough hợp lệ phải tạo các frame tương đương:

```text
event: message_start
data: {"type":"message_start", ...}


event: ping
data: {"type":"ping"}


event: content_block_start
data: {"type":"content_block_start", "index":0, "content_block":{"type":"text","text":""}}


event: content_block_delta
data: {"type":"content_block_delta", "index":0, "delta":{"type":"text_delta","text":"..."}}


event: content_block_stop
data: {"type":"content_block_stop", "index":0}


event: message_delta
data: {"type":"message_delta", "delta":{"stop_reason":"end_turn"}}


event: message_stop
data: {"type":"message_stop"}
```

### 5.2 Tool response

Integrated tool flow phải có dạng tương đương:

```text
event: message_start
data: {"type":"message_start", ...}


event: content_block_start
data: {"type":"content_block_start", "index":0, "content_block":{"type":"tool_use", "id":"<bounded-id>", "name":"file_read", "input":{}}}


event: content_block_delta
data: {"type":"content_block_delta", "index":0, "delta":{"type":"input_json_delta", "partial_json":"..."}}


event: content_block_stop
data: {"type":"content_block_stop", "index":0}


event: message_delta
data: {"type":"message_delta", "delta":{"stop_reason":"tool_use"}}


event: message_stop
data: {"type":"message_stop"}
```

Sau khi MCP/FileService thực thi tool, request tiếp theo phải giữ đúng Messages conversation và gửi `tool_result` gắn với đúng `tool_use_id`.

Decoder không được yêu cầu gateway gửi một endpoint khác. Decoder cũng không được chấp nhận lẫn lộn các protocol sau:

```text
response.created
response.output_text.delta
chat.completion.chunk
choices[].delta
```

Các shape đó là protocol khác. Nếu gateway trả chúng, phải sửa gateway passthrough hoặc tạo adapter riêng ở gateway/transport boundary.

## 6. Xử lý ba khả năng gateway

### A. Gateway passthrough Anthropic Messages

Nếu summary cho thấy `data.type` là:

```text
message_start
content_block_start
content_block_delta
content_block_stop
message_delta
message_stop
```

thì so sánh schema/order với decoder. Chỉ sửa decoder nếu fixture chứng minh response là Anthropic Messages hợp lệ và decoder đang reject sai.

### B. Gateway trả Chat Completions/Responses/envelope riêng

Nếu summary cho thấy:

```text
chat.completion.chunk
response.created
response.output_text.delta
```

hoặc có envelope gateway riêng, không nới decoder chuẩn thành protocol lai. Owner phải chọn:

1. bật raw Anthropic Messages passthrough; hoặc
2. triển khai adapter có boundary rõ ràng chuyển request/response đầy đủ về Anthropic Messages SSE.

Adapter phải hỗ trợ tối thiểu text, `tool_use`, `input_json_delta`, `tool_result` continuation, stop reason và terminal event. Adapter text-only không đáp ứng R8.

### C. Gateway chỉ hỗ trợ text-only

Nếu request không có tools vẫn chạy nhưng request có tools bị reject/biến dạng, đánh dấu:

```text
gateway_capability=messages_text_only
R8=BLOCKED_BY_GATEWAY
```

Không giả vờ PASS bằng cách fallback text-only cho integrated invocation.

## 7. Tests bắt buộc

Bổ sung hoặc phục hồi tests theo thứ tự:

1. **payload tools test**: request `/v1/messages` có `stream=true`, catalog tools bounded và không leak secret;
2. **decoder valid text SSE**: fragmented LF/CRLF, Unicode, complete terminal sequence;
3. **decoder valid tool SSE**: `tool_use` + partial JSON + `tool_use` stop reason;
4. **event/data mismatch**: reject `event:` khác `data.type`, diagnostic chỉ trả enum;
5. **Chat Completions/Responses shape**: reject fail-closed, không phát `ProviderEvent`;
6. **missing/invalid type**: reject fail-closed;
7. **unexpected EOF**: protocol failure, cleanup vẫn `Closed` hoặc `Unconfirmed` đúng evidence;
8. **gateway tools integration fixture**: router → auth → profile → project binding → native transport → tool continuation;
9. **no secret leakage**: diagnostic/report/HTTP response không chứa key, admin token, prompt, raw transcript hoặc raw tool payload.

Test fixture phải dùng fake key sentinel và loopback; không gọi provider live.

## 8. Mapping lỗi hiện tại

Với log:

```text
outcome=Failed(Protocol)
cleanup=Closed
requests=1
events=0
```

phải báo theo cách trung thực:

```text
HTTP connection: reached gateway
HTTP status/content-type: accepted at transport boundary
ProviderEvent: none emitted
Cleanup: closed
Exact SSE reason: unknown until safe decoder diagnostic exists
```

Không được báo “event đầu tiên chắc chắn sai” chỉ dựa vào `events=0`.

## 9. Validation

Coder chạy targeted trước:

```text
cargo fmt --all --check
CARGO_TARGET_DIR=.forgerust/tmp/target-r8 cargo check --all-targets
CARGO_TARGET_DIR=.forgerust/tmp/target-r8 cargo test --lib modules::agent::anthropic::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r8 cargo test --test native_acceptance_harness --no-fail-fast -- --test-threads=1
git diff --check
```

Nếu `.env` local không hợp lệ, không sửa hoặc in secret trong report. Báo rõ test bị block bởi configuration syntax và tiếp tục dùng fixtures không cần provider khi có thể.

Không chạy provider live và không dùng API key thật trong R8.

## 10. Tiêu chí hoàn tất R8

R8 chỉ PASS OFFLINE khi:

```text
request tools_count được chứng minh
→ response được phân loại bằng safe diagnostic
→ decoder xử lý đúng Anthropic Messages SSE
→ tool_use được chuyển thành MCP/FileService invocation
→ tool_result continuation thành công
→ terminal cleanup được xác nhận
```

Nếu gateway trả protocol khác hoặc chỉ text-only:

```text
R8: BLOCKED BY GATEWAY COMPATIBILITY
```

Báo cáo cuối phải tách:

```text
R7 vertical slice: PASS OFFLINE hoặc BLOCKED
R8 SSE compatibility: PASS OFFLINE hoặc BLOCKED BY GATEWAY
Live provider acceptance: NOT RUN
Claude endpoint: /v1/messages
Codex/Responses: OUT OF SCOPE
```
