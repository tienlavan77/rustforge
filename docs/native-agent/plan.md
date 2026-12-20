# Native Agent Plan — Anthropic/Claude trước, giữ ACP nguyên trạng

> Phạm vi hiện tại: triển khai **native Anthropic/Claude backend** trước. Toàn bộ ACP đã code vẫn được giữ nguyên. Native OpenAI/Codex chưa triển khai trong kế hoạch này và sẽ được xem xét sau khi native Anthropic hoàn tất acceptance.
>
> Current scope: implement the **native Anthropic/Claude backend** first. All existing ACP code remains unchanged. Native OpenAI/Codex is deferred until native Anthropic completes acceptance.

## 1. Quyết định kiến trúc

ForgeRust sẽ có hai đường chạy độc lập:

```text
ForgeRust
  ├── Existing ACP backends — giữ nguyên
  │    ├── codex  → FORGERUST_CODEX_ACP
  │    └── claude → FORGERUST_CLAUDE_ACP
  │
  └── Native Anthropic backend — workstream hiện tại
       ├── Anthropic Messages API transport
       ├── SSE streaming
       ├── native session/state manager
       ├── MCP/FileService tool bridge
       ├── permission policy
       └── cancellation/cleanup supervisor
```

Native Anthropic không gọi:

- Claude Code CLI;
- `claude-agent-acp`;
- Codex ACP;
- subprocess Node.js;
- filesystem hoặc database trực tiếp từ model.

Mọi thao tác project của model phải đi qua MCP `forgerust` và FileService boundary.

Native Anthropic là một backend mới, không phải bản sửa hoặc fallback của ACP Claude. Toàn bộ vòng lặp agent chạy trong ForgeRust bằng Rust: gửi prompt qua Messages API, stream text và nhận `tool_use`, kiểm tra quyền và gọi tool qua MCP `forgerust`, rồi gửi `tool_result` đúng `tool_use_id`. Vòng lặp kết thúc khi có `end_turn` hợp lệ hoặc bị hủy, lỗi hay vượt giới hạn. Không cần cài Claude Code CLI, ACP adapter hay Node.js để chạy backend này. Mục tiêu là làm được quy trình công việc của ForgeRust, không phải tái tạo toàn bộ tính năng Claude Code.

## 2. Những phần ACP phải giữ nguyên

Không xoá, đổi semantics hoặc rewrite các phần sau khi triển khai native:

- ACP stdio transport;
- `initialize`;
- `session/new`;
- `session/prompt`;
- `session/cancel`;
- request/session correlation;
- text delta streaming;
- process supervision và process-group cleanup;
- scratch workspace;
- Linux namespace runner;
- gateway/MCP broker;
- AgentRunner capability evidence;
- Claude version gate và discovery fail-closed;
- `FORGERUST_CODEX_ACP`;
- `FORGERUST_CLAUDE_ACP`;
- ACP integration/live/contract tests;
- Remote CI evidence đã có.

Native backend không được:

- đổi `adapter_executable` của ACP;
- dùng `native-anthropic` làm fallback khi `FORGERUST_CLAUDE_ACP` thiếu;
- dùng ACP làm fallback khi native credential/transport thất bại;
- trộn native API credential vào environment của ACP subprocess;
- làm thay đổi trạng thái acceptance của ACP bằng native test.

## 3. Backend và CLI naming

Tên backend native được đề xuất:

```text
native-anthropic
```

Tên này phải khác `claude`, vì:

```text
claude          = Claude ACP subprocess
native-anthropic = Anthropic Messages API native backend
```

Routing dự kiến:

```text
claude          → FORGERUST_CLAUDE_ACP
native-anthropic → ANTHROPIC_API_KEY + native transport
codex           → FORGERUST_CODEX_ACP
```

Không cho phép backend native nhận executable, endpoint hoặc model tùy ý từ prompt.

Cấu hình dự kiến:

```text
FORGERUST_AGENT_BACKEND=native-anthropic
ANTHROPIC_API_KEY=<runtime secret>
FORGERUST_CLAUDE_MODEL=<allowlisted-model>
FORGERUST_CLAUDE_BASE_URL=<allowlisted-endpoint>
FORGERUST_CLAUDE_API_VERSION=<pinned-version>
```

Tên biến có thể điều chỉnh khi rà soát configuration hiện tại, nhưng phải giữ nguyên các nguyên tắc:

- credential chỉ tồn tại trong runtime process;
- model nằm trong allowlist;
- base URL nằm trong allowlist;
- API version được pin;
- không ghi secret vào project metadata, `.forgerust/tmp`, log, report hoặc transcript.

## 4. Phạm vi native Anthropic

Native backend phải cung cấp các capability sau:

### 4.1 Anthropic transport

- Gọi Anthropic Messages API qua HTTPS.
- Dùng HTTP client Rust phù hợp sau khi chốt API contract và dependency policy.
- Gửi API version đã pin.
- Gửi model chỉ từ allowlist.
- Gửi credential runtime, không log authorization header.
- Hỗ trợ streaming SSE.
- Giới hạn request body, response body, header và thời gian chờ.
- Phân loại lỗi HTTP, authentication, rate limit, timeout, malformed SSE, upstream error và cancellation.
- Retry bounded, chỉ retry loại lỗi được phép; không retry mù request có thể phát sinh chi phí hoặc lặp tool mutation.
- Base URL chỉ được chọn từ allowlist host-side.
- Không nhận endpoint hoặc header tùy ý từ prompt/model.

### 4.2 Native session/state

Native session manager phải quản lý:

- native session ID;
- request/turn correlation;
- project/session binding;
- conversation messages;
- pending tool calls;
- tool result correlation theo `tool_use_id`;
- stream state;
- completion state;
- cancellation state;
- cleanup state.

Chỉ `stop_reason=end_turn` mới được coi là completion thành công. Các trạng thái `tool_use`, timeout, cancellation, malformed response, disconnect hoặc upstream error phải được phân loại riêng.

### 4.3 MCP/FileService bridge

Native model không gọi FileService trực tiếp. Luồng bắt buộc:

```text
Claude model
  → native tool bridge
  → ForgeRust MCP server: forgerust
  → AgentSession/project authorization
  → FileService/domain operation
  → tool_result
  → Claude model
```

Profile integrated phải có đúng một MCP server:

```text
servers = [forgerust]
```

Không cho native backend tự discovery hoặc tự merge:

- user MCP;
- project/local MCP;
- external MCP;
- hooks;
- plugins;
- managed config ngoài allowlist;
- endpoint từ prompt.

`direct_text_only` có thể không dùng MCP, nhưng không được dùng làm fallback cho integrated profile.

### 4.4 Tool definitions và tool result

- Chuyển catalog ForgeRust MCP thành Claude tool definitions bounded.
- Giữ đúng tool name, schema và permission profile.
- Correlate mỗi `tool_use` với đúng `tool_result` bằng `tool_use_id`.
- Không cho model tự thêm tool.
- Không cho tool call vượt project/session binding.
- `file_read` phải giữ semantics đọc theo `path`, `start_line`, `end_line`, `max_bytes`, `include_line_numbers`.
- Không chuyển `edit_commit` thành quyền tự động của model; commit vẫn host-approval-only.
- Lỗi tool phải trở thành kết quả lỗi bounded, không nuốt lỗi thành success.

## 5. Không nhầm native Anthropic với Claude Code/Claude ACP

Ba thành phần phải được ghi riêng trong report và test:

| Thành phần | Vai trò | Trạng thái trong kế hoạch |
|---|---|---|
| Claude Code CLI | CLI/runtime của Claude Code | Không spawn trong native backend |
| `claude-agent-acp` | ACP adapter process | Giữ nguyên backend riêng, không dùng trong native |
| Anthropic Messages API | Model API | Native backend gọi trực tiếp |

Native Anthropic chứng minh khả năng gọi Anthropic API, tool bridge và session policy. Nó không tự chứng minh Claude Code parity, hooks/plugins/local settings hoặc upstream ACP behavior.

ACP Claude vẫn được giữ để compatibility; quyết định loại bỏ chỉ được đưa ra sau khi native acceptance hoàn tất và so sánh capability thực tế.

## 6. Shared runtime và module boundary

Trước khi tạo module mới, rà soát và tái sử dụng các boundary hiện tại:

```text
src/modules/mcp/agent_session.rs
src/modules/mcp/server.rs
src/modules/files/agent_workspace.rs
src/cli/commands/agent.rs
src/cli/commands/agent_runner.rs
src/cli/commands/agent_broker.py
src/cli/commands/agent_namespace.py
```

Các module native dự kiến, chỉ tạo khi code search xác nhận chưa có implementation tương đương:

```text
src/modules/agent/mod.rs
src/modules/agent/native_runtime.rs
src/modules/agent/anthropic_transport.rs
src/modules/agent/anthropic_types.rs
src/modules/agent/session.rs
src/modules/agent/event_normalizer.rs
src/modules/agent/tool_bridge.rs
src/modules/agent/permission.rs
src/modules/agent/errors.rs
```

Boundary đề xuất:

```text
native_runtime
  ├── session/state lifecycle
  ├── provider event normalization
  ├── tool bridge
  ├── permission checks
  └── cancellation/cleanup

anthropic_transport
  ├── request serialization
  ├── HTTPS/SSE stream
  ├── Anthropic response parsing
  └── provider error mapping

agent_session/MCP server/FileService
  ├── project binding
  ├── catalog/readiness
  ├── tool authorization
  └── bounded file/code operations
```

Không nhân bản ACP transport, MCP registry, FileService hoặc project authorization trong native module.

## 7. ACP lifecycle và native lifecycle không trộn nhau

ACP lifecycle hiện có:

```text
ACP client
  → ACP adapter subprocess
  → adapter MCP client
  → ForgeRust MCP server
```

Native lifecycle mới:

```text
Native runtime
  → Anthropic Messages API
  → native tool bridge
  → ForgeRust MCP server
```

Native backend không cần spawn/reap Claude child process, nhưng vẫn phải cleanup:

- HTTP request/stream;
- async task;
- cancellation channel;
- pending tool call;
- MCP session/bridge;
- response stream;
- scratch/session state;
- broker connection nếu profile dùng broker.

`Drop` chỉ là best-effort cleanup; acceptance phải có bounded async cleanup path.

## 8. Permission và security policy

Không tự approve:

- filesystem path;
- terminal/shell;
- network endpoint;
- credential mount;
- project override;
- external MCP;
- hook/plugin execution;
- edit mutation;
- `edit_commit`.

Mỗi tool call phải kiểm tra:

1. native session ID;
2. actor/user scope;
3. project ID;
4. profile capability;
5. tool name/schema;
6. path/root policy nếu là file operation;
7. staged edit state nếu là mutation;
8. host approval nếu là commit.

Không log raw prompt, API key, authorization header, raw response, raw provider error hoặc full transcript.

## 9. Implementation phases

### Phase N0 — Freeze ACP baseline

- Ghi nhận source/checksum hiện tại của các ACP boundary.
- Không sửa ACP behavior trong native workstream.
- Chạy ACP targeted tests trước khi bắt đầu native edits.
- Xác định backend routing không làm thay đổi `codex` và `claude`.

### Phase N1 — Shared native contracts

- Định nghĩa native backend enum/routing.
- Định nghĩa internal event model cho text delta, tool call, tool result, completion, error và cancel.
- Định nghĩa bounded error taxonomy.
- Định nghĩa session/turn/request correlation.
- Tái sử dụng MCP catalog, readiness, permission và FileService boundary.
- Thêm fake provider interface để test mà không gửi API request.

### Phase N2 — Anthropic transport

- Tự viết transport Rust gọi trực tiếp Anthropic Messages API sau contract N1. Không thêm hoặc vendor `anthropic-sdk-rust`; bản đã tải chỉ dùng để tham khảo. Kiểm thử HTTP/SSE giả trước, không cần Claude Code CLI hoặc ACP adapter.
- Implement request types và response/content-block types.
- Implement SSE parser bounded.
- Implement text delta và tool-use event normalization.
- Implement `tool_result` serialization theo `tool_use_id`.
- Implement timeout, cancellation và bounded retry.
- Implement redacted provider error mapping.
- Enforce API version/model/base URL allowlist.

### Phase N3 — Native MCP/tool bridge

- Chuyển ForgeRust catalog thành Claude tool definitions.
- Gửi đúng một server logical `forgerust` trong integrated profile.
- Correlate tool calls với native session/project.
- Chuyển `file_read` theo range parameters.
- Kiểm tra mutation/overlay/approval policy.
- Từ chối external MCP/config/hook/plugin discovery.

### Phase N4 — Session, cancellation và cleanup

- Implement turn loop cho text và tool-use blocks.
- Chỉ `end_turn` là success.
- Cancel phải dừng request/stream và tool task thuộc session.
- Timeout và disconnect phải cleanup bounded.
- Không implicit commit sau success, error, EOF, timeout hoặc cancel.

### Phase N5 — CLI integration

- Thêm backend `native-anthropic` vào routing riêng.
- Giữ `claude` là ACP backend hiện tại.
- Không cho native backend nhận executable từ prompt.
- Không fallback giữa native và ACP.
- Error code phải phân biệt credential, config, provider, tool, cancel và cleanup failure.

### Phase N6 — Live acceptance có kiểm soát

Chỉ chạy sau khi fake tests và local regression pass, có credential hợp lệ và operator cho phép request tính phí.

- Native initialize/session setup.
- Native completion với streaming.
- Nghiệm thu một việc thật trên fixture được phép: agent tìm symbol qua `code_search`, dùng `file_read` với range để đọc đúng đoạn nguồn, rồi giải thích dựa trên kết quả tool. Chạy native mà không cần Claude Code CLI, ACP adapter hay Node.js.
- Nghiệm thu staged edit riêng: agent đề xuất và stage thay đổi, nhưng không tự commit xuống đĩa; xác nhận file trên đĩa không đổi nếu chưa có phê duyệt của host.
- Cancel ở một lượt riêng.
- Kiểm tra cleanup và không có mutation ngoài approval.
- Ghi model/API version/source SHA/evidence bounded.

### Phase N7 — Remote validation

- Commit/push chỉ khi được authorize.
- Remote CI phải checkout exact source SHA.
- Không dùng Remote CI ACP cũ để claim native source mới.
- Live paid smoke không đưa credential vào CI mặc định.
- Report tách local, remote, fake fixture và live evidence.

## 10. Test plan

### Shared native tests

Dự kiến:

```text
tests/agent_native_session.rs
tests/agent_native_mcp.rs
tests/agent_native_cancel.rs
```

Phải kiểm tra:

- session/request correlation;
- project/session isolation;
- catalog chính xác;
- chỉ có `forgerust`;
- external MCP bị từ chối;
- tool sai project bị từ chối;
- path ngoài root bị từ chối;
- permission correlation;
- timeout/cancel;
- malformed/oversized provider event;
- cleanup;
- không tạo subprocess agent;
- credential không xuất hiện trong output.

### Anthropic-specific tests

```text
tests/agent_anthropic_native.rs
```

Phải kiểm tra:

- Messages API request;
- pinned API version;
- model allowlist;
- base URL allowlist;
- SSE content blocks;
- nhiều text deltas trước completion;
- `tool_use`;
- `tool_result` đúng `tool_use_id`;
- `stop_reason=end_turn`;
- malformed SSE;
- oversized event/response;
- timeout;
- upstream error;
- bounded retry;
- cancellation dừng stream.

### ACP regression tests giữ nguyên

```text
tests/agent_acp.rs
tests/agent_runner_live.rs
tests/agent_claude_contract.rs
tests/agent_mcp.rs
```

Native test pass không thay thế ACP test pass. Nếu ACP test fail sau native edit, phải xử lý regression thay vì đổi expected result để làm xanh.

## 11. Validation order

Chạy tuần tự trên source cuối:

```text
cargo fmt --all
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check

CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_runner_live -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_claude_contract -- --test-threads=1

CARGO_INCREMENTAL=0 cargo test --test agent_native_session -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_native_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_native_cancel -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_anthropic_native -- --test-threads=1

CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Full validation phải tách:

- passed;
- failed;
- ignored;
- fake provider tests;
- local native live;
- local ACP live;
- remote CI.

Không tính ignored hoặc blocked live test là PASS.

## 12. Live test và chi phí

Live API smoke có thể phát sinh chi phí. Chỉ thực hiện khi có:

- credential hợp lệ;
- model allowlist;
- endpoint allowlist;
- budget/consent của operator;
- fixture project disposable;
- log redaction;
- cleanup plan.

Live completion test:

1. Tạo session disposable.
2. `initialize`/native setup thành công.
3. Xác nhận MCP readiness.
4. Model gọi `file_read` bằng path/range.
5. Quan sát ít nhất hai text deltas trước completion.
6. Xác nhận `end_turn`.
7. Kiểm tra checksum/range/source.
8. Kiểm tra không có implicit commit.
9. Cleanup session/task/stream/MCP state.

Live cancel test chạy riêng:

1. Tạo session mới.
2. Chờ delta đầu tiên.
3. Gửi cancellation.
4. Xác nhận request/stream dừng.
5. Xác nhận tool task dừng hoặc được cleanup bounded.
6. Kiểm tra không còn mutation ngoài approval.

Không lưu raw prompt, raw transcript, API key hoặc response headers.

## 13. Definition of Done native Anthropic

Native Anthropic chỉ được coi là hoàn chỉnh trong phạm vi profile khi:

1. Backend routing `native-anthropic` tách biệt với `claude` ACP.
2. ACP source/tests hiện tại vẫn pass và semantics không bị đổi.
3. API version/model/base URL được pin/allowlist.
4. Credential thiếu/sai fail-closed.
5. SSE parser bounded và không làm tràn memory.
6. Text streaming và completion state đúng.
7. Tool-use/tool-result correlation đúng.
8. Chỉ MCP `forgerust` được expose.
9. Project/session/FileService boundary được giữ.
10. `file_read` dùng đúng range semantics.
11. External MCP/config/hooks/plugins không được tự discovery.
12. Permission không tự approve filesystem, endpoint, credential hoặc commit.
13. Cancel, timeout, malformed response và disconnect có cleanup bounded.
14. Không implicit `edit_commit`.
15. Fake HTTP/SSE tests pass.
16. Native local live evidence pass nếu operator cho phép.
17. Remote CI gắn exact source SHA nếu source được commit/push.
18. Report phân biệt native Anthropic, ACP Claude và những phần chưa verify.

Trước khi đạt toàn bộ điều kiện trên:

```text
Native Anthropic: PLANNED / PARTIAL / NOT VERIFIED
ACP Claude: giữ nguyên
Phase 1: PARTIAL
```

## 14. Quyết định về ACP sau native acceptance

Không quyết định xoá ACP trong workstream hiện tại.

Sau native Anthropic, so sánh:

| Capability | Native Anthropic | ACP Claude |
|---|---|---|
| Anthropic API streaming | phải chứng minh | phụ thuộc upstream adapter |
| ForgeRust MCP | phải chứng minh | đã có ACP architecture |
| `file_read`/project binding | phải chứng minh | đã có ForgeRust path |
| cancel/cleanup | task/network | process/descendant |
| Claude Code parity | không mặc định có | có thể có |
| hooks/plugins/settings | không tự có | phụ thuộc adapter policy |
| isolation | host task/broker | runner/namespace |
| Node/adapter dependency | không | có |
| ACP compatibility | native contract nội bộ | upstream ACP contract |

Các lựa chọn sau native acceptance:

- **Giữ cả hai** nếu native và ACP phục vụ capability khác nhau.
- **Native làm mặc định, ACP compatibility** nếu native đạt product acceptance nhưng vẫn cần Claude Code parity.
- **Chỉ loại bỏ ACP** nếu native chứng minh được toàn bộ capability cần thiết, có migration/config plan và không còn requirement Claude Code parity.

Không dùng việc native HTTP request thành công làm lý do đủ để xoá ACP.

## 15. Native OpenAI/Codex để sau

Kế hoạch này không triển khai native OpenAI/Codex.

Sau khi native Anthropic hoàn chỉnh, mới lập kế hoạch riêng cho:

```text
OpenAI Responses API
native-openai/native-codex backend
OpenAI tool-call normalization
OpenAI credential/model/endpoint policy
```

Không đưa Codex native vào acceptance của native Anthropic. ACP Codex hiện tại tiếp tục giữ nguyên.

## 16. Trạng thái hiện tại

```text
ACP Codex: giữ nguyên / existing
ACP Claude: giữ nguyên / existing, live/discovery status theo report
Native Anthropic: kế hoạch triển khai hiện tại
Native OpenAI/Codex: deferred
Shared MCP/FileService: reuse existing boundaries
ACP removal decision: deferred
Phase 1: PARTIAL cho tới khi các gate tương ứng có evidence
```
