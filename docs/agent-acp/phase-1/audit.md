# Native OpenAI/Codex and Anthropic/Claude Native Adapter Audit

## Mục đích / Purpose

Tài liệu này ghi nhận đánh giá và phương án tích hợp Claude trực tiếp vào ForgeRust bằng Rust. Đây là audit và kế hoạch đề xuất; chưa phải bằng chứng triển khai hoàn tất hoặc nghiệm thu live.

This document records the assessment and proposed design for integrating Claude directly into ForgeRust in Rust. It is an audit and design proposal, not evidence of completed implementation or live acceptance.

## Kết luận audit / Audit conclusion

Package `claude-agent-acp` upstream là chương trình TypeScript/Node.js chạy riêng qua ACP stdio, không phải thư viện Rust để nhúng trực tiếp. Nếu ForgeRust muốn tích hợp native, cần tự xây một adapter Rust gọi Anthropic Messages API qua HTTPS.

The upstream `claude-agent-acp` package is a standalone TypeScript/Node.js ACP process, not a Rust library for direct embedding. A native ForgeRust integration therefore requires a Rust adapter that calls the Anthropic Messages API over HTTPS.

Phương án native vẫn có một lớp adapter, nhưng lớp này do ForgeRust quản lý và không tạo subprocess Node.js.

The native design still has an adapter layer, but ForgeRust owns it and does not start a Node.js subprocess.

## Kiến trúc đề xuất / Proposed architecture

```text
ForgeRust CLI/API
  └── Native Claude backend (Rust)
       ├── Anthropic HTTPS transport
       ├── ACP session/state manager
       ├── MCP tool bridge
       ├── Permission policy
       └── Cancellation/cleanup supervisor
            └── Claude model API
```

ForgeRust sẽ gọi Anthropic Messages API trực tiếp. Model không được truy cập filesystem hoặc database trực tiếp; mọi thao tác project phải đi qua MCP/FileService.

ForgeRust calls the Anthropic Messages API directly. The model receives no direct filesystem or database access; all project operations must go through MCP/FileService.

## Chức năng cần triển khai / Required capabilities

### 1. Native Claude transport

- Dùng HTTP client Rust, dự kiến `reqwest`.
- Đọc API key từ `ANTHROPIC_API_KEY` hoặc cấu hình secret tương đương.
- Không ghi API key, authorization header, raw response hoặc prompt nhạy cảm vào log.
- Hỗ trợ model, timeout, giới hạn request, retry có kiểm soát và phân loại lỗi.
- Hỗ trợ streaming SSE từ Anthropic API.
- Chỉ cho phép base URL trong allowlist cấu hình; không nhận endpoint tùy ý từ prompt.

### 2. ACP adapter trong ForgeRust

- Xử lý `initialize`, `session/new`, `session/prompt` và `session/cancel`.
- Duy trì session state và request correlation trong Rust.
- Chuyển text delta từ Anthropic thành ACP updates.
- Chuyển stop reason thành trạng thái ACP; chỉ `end_turn` mới là success.
- Không dùng `claude-agent-acp`, Claude CLI hoặc Codex ACP làm fallback cho native profile.

### 3. MCP integration

- Tái sử dụng MCP registry/broker hiện có của ForgeRust.
- Chỉ expose MCP server `forgerust` theo profile được phép.
- Chuyển catalog MCP thành Claude tool definitions.
- Kiểm tra session, user, project và tool permission trước mỗi tool call.
- Chuyển kết quả MCP thành `tool_result` cho Claude.
- Không để Claude tự phát hiện hoặc tự thêm MCP server bên ngoài registry.

### 4. FileService và project boundary

- `file_read`, `code_read`, `code_search`, `code_grep` và thao tác file đều đi qua FileService/MCP.
- Mọi request phải gắn với `project_id` và root project hiện tại.
- Không cấp filesystem path trực tiếp cho model.
- Không cho phép edit, commit hoặc mutation nếu chưa qua approval policy.
- Không cho phép truy cập project khác hoặc path ngoài root.

### 5. Permission, cancel và cleanup

- Permission request phải gắn với session và tool call cụ thể.
- Không tự approve filesystem, terminal, endpoint, credential hoặc commit.
- Cancel dừng stream HTTP, request đang chờ và tool call thuộc session.
- Dọn channel, task, MCP session và response stream sau success/error/timeout/cancel.
- Native backend không có child process Claude để cleanup; chỉ quản lý task và network resource của chính nó.

## Cấu hình dự kiến / Proposed configuration

```text
ANTHROPIC_API_KEY=<secret>
FORGERUST_CLAUDE_MODEL=<allowlisted-model>
FORGERUST_CLAUDE_BASE_URL=<allowlisted-endpoint>
FORGERUST_CLAUDE_BACKEND=native
```

Secret chỉ được đọc trong process runtime và không được ghi vào project metadata, `.forgerust/tmp`, report hoặc transcript.

Secrets are read only at runtime and must not be written to project metadata, `.forgerust/tmp`, reports or transcripts.

Backend subprocess cũ, nếu cần tương thích, phải giữ thành profile riêng. Không trộn native backend với `FORGERUST_CLAUDE_ACP`.

The existing subprocess backend, if compatibility is required, must remain a separate profile. It must not be mixed with the native backend or `FORGERUST_CLAUDE_ACP`.

## Files dự kiến / Planned files

```text
src/cli/commands/agent.rs
src/cli/commands/agent_contract.rs
src/modules/agent/mod.rs
src/modules/agent/claude_native.rs
src/modules/agent/claude_transport.rs
src/modules/agent/claude_session.rs
src/modules/agent/claude_tools.rs
src/modules/agent/claude_types.rs
src/modules/mcp/agent_session.rs
tests/agent_claude_native.rs
tests/agent_claude_mcp.rs
tests/agent_claude_cancel.rs
docs/agent-acp/phase-1/native-claude-plan.md
docs/agent-acp/phase-1/audit.md
```

Các file thực tế có thể thay đổi sau khi rà soát module hiện tại. Không tạo module mới chỉ để nhân bản logic transport hoặc MCP đang tồn tại.

Actual files may change after reviewing the current modules. Do not create duplicate transport or MCP logic that already exists.

## Lộ trình triển khai / Implementation sequence

1. Thiết kế type và error mapping cho Anthropic request/response/SSE.
2. Tạo transport native với timeout, bounds, redacted errors và stream cancellation.
3. Tạo Claude session manager và ACP lifecycle.
4. Nối MCP catalog/tool bridge qua registry hiện có.
5. Thêm project/FileService/permission guard.
6. Thêm unit và integration tests với fake HTTP/SSE server.
7. Chạy live API smoke chỉ khi credential hợp lệ và operator cho phép.
8. Chạy full local regression, sau đó Remote CI trên exact source SHA.

## Validation bắt buộc / Required validation

- Thiếu hoặc sai API key: fail-closed.
- Không rò rỉ secret trong stdout, stderr, log hoặc report.
- Fake HTTP fixture kiểm tra initialize/session/prompt.
- Nhiều SSE deltas xuất hiện trước completion.
- Tool call `file_read` đi qua MCP/FileService đúng project.
- Tool call sai project hoặc path ngoài root bị từ chối.
- Cancel dừng stream và dọn session.
- Native profile không tạo subprocess Claude/Node.js.
- Retry, timeout, malformed SSE, oversized response và upstream error có bounded behavior.
- Live API smoke chỉ ghi nhận khi chạy thật với credential hợp lệ.
- Full regression và Remote CI phải gắn đúng source SHA.

## Rủi ro và giới hạn / Risks and limitations

- Native adapter gọi Anthropic API không tự cung cấp toàn bộ hành vi Claude Code như hooks, plugins, local settings hoặc built-in commands.
- API request có thể phát sinh chi phí; live test cần consent và giới hạn ngân sách.
- API/SDK schema có thể thay đổi; cần pin API version và model allowlist.
- Native Rust adapter là một backend mới, không thể dùng kết quả Codex hoặc subprocess Claude để claim native acceptance.
- Cho tới khi code và validation hoàn tất, Claude native profile vẫn là **PLANNED / NOT IMPLEMENTED** và Phase 1 vẫn **PARTIAL**.

## Quyết định cần xác nhận / Decision required

Trước khi code, cần chốt:

- model Claude được allowlist;
- Anthropic API version;
- base URL được phép;
- tên backend CLI, ví dụ `native-claude` hay `claude-native`;
- live test có được phép gửi request tính phí hay chỉ dùng fake HTTP fixture.



## Mở rộng cho OpenAI/Codex native / OpenAI-Codex native extension

Audit này áp dụng cùng kiến trúc native cho cả hai provider:

- **Anthropic/Claude:** gọi Anthropic Messages API trực tiếp.
- **OpenAI/Codex:** gọi OpenAI Responses API trực tiếp.

This audit applies the same native architecture to both providers:

- **Anthropic/Claude:** direct Anthropic Messages API transport.
- **OpenAI/Codex:** direct OpenAI Responses API transport.

### Kiến trúc provider-neutral / Provider-neutral architecture

~~~text
ForgeRust CLI/API
  └── Native agent runtime
       ├── Provider transport (OpenAI or Anthropic)
       ├── ACP session/state manager
       ├── Provider event normalizer
       ├── MCP/FileService tool bridge
       ├── Permission policy
       └── Cancellation/cleanup supervisor
~~~

Session, project binding, permission, MCP và FileService phải dùng chung. Chỉ transport, request schema, streaming event parser, tool-call format và error mapping được tách theo provider.

Session, project binding, permissions, MCP, and FileService are shared. Only transport, request schema, streaming event parser, tool-call format, and error mapping are provider-specific.

### OpenAI/Codex native transport

- Dùng HTTP client Rust, dự kiến reqwest.
- Đọc credential từ OPENAI_API_KEY hoặc secret provider được allowlist.
- Gọi Responses API với model allowlist; không nhận model hoặc endpoint tùy ý từ prompt.
- Hỗ trợ response streaming và chuẩn hóa text delta, tool call, completion và error về event nội bộ.
- Chuyển MCP tool definitions thành OpenAI function/tool definitions.
- Gửi tool result lại đúng response/tool-call correlation.
- Hỗ trợ cancel bằng abort request/task và cleanup session.
- Không gọi Codex CLI, codex-acp hoặc subprocess Node.js trong native profile.

### Anthropic/Claude native transport

- Dùng Anthropic Messages API với API key và API version được pin.
- Chuẩn hóa content blocks, text deltas, tool use, tool result và stop reason.
- Gửi tool_result đúng tool_use_id.
- Hỗ trợ SSE cancellation, timeout, retry bounded và redacted error.
- Không gọi Claude CLI hoặc claude-agent-acp trong native profile.

### Cấu hình đề xuất / Proposed configuration

~~~text
FORGERUST_AGENT_BACKEND=native-openai | native-anthropic
OPENAI_API_KEY=<secret>
FORGERUST_OPENAI_MODEL=<allowlisted-model>
FORGERUST_OPENAI_BASE_URL=<allowlisted-endpoint>
ANTHROPIC_API_KEY=<secret>
FORGERUST_CLAUDE_MODEL=<allowlisted-model>
FORGERUST_CLAUDE_BASE_URL=<allowlisted-endpoint>
~~~

Provider chỉ được chọn bằng backend cấu hình của ForgeRust. Secret không được ghi vào project metadata, .forgerust/tmp, log, report hoặc transcript.

The provider is selected only by ForgeRust backend configuration. Secrets must never be written to project metadata, .forgerust/tmp, logs, reports, or transcripts.

### Files dự kiến bổ sung / Additional planned files

~~~text
src/modules/agent/provider.rs
src/modules/agent/native_runtime.rs
src/modules/agent/openai_transport.rs
src/modules/agent/openai_types.rs
src/modules/agent/anthropic_transport.rs
src/modules/agent/anthropic_types.rs
src/modules/agent/event_normalizer.rs
src/modules/agent/tool_bridge.rs
tests/agent_openai_native.rs
tests/agent_anthropic_native.rs
tests/agent_native_mcp.rs
tests/agent_native_cancel.rs
~~~

Tên file thực tế phải được đối chiếu với module hiện tại trước khi tạo; không nhân bản ACP/MCP/session logic đã có.

Actual filenames must be checked against the existing modules before creation; do not duplicate existing ACP/MCP/session logic.

### Validation chung và riêng / Shared and provider-specific validation

Shared gates:

- thiếu credential hoặc credential sai: fail-closed;
- không rò rỉ secret;
- session/project binding và FileService root confinement;
- MCP catalog chỉ chứa server được host allowlist;
- tool call sai project/path bị từ chối;
- cancel, timeout, malformed event, oversized response và cleanup bounded;
- native profile không tạo subprocess agent;
- full local regression và Remote CI theo exact source SHA.

Provider-specific gates:

- OpenAI: Responses API request, response stream, function/tool call, tool result và stop reason.
- Anthropic: Messages API request, SSE content blocks, tool use/result, API version và stop reason.
- Cả hai: fake HTTP/SSE fixture bắt buộc trước live smoke.
- Live smoke có thể phát sinh chi phí, chỉ chạy khi có credential hợp lệ và operator cho phép.

### Rủi ro và trạng thái / Risks and status

Native OpenAI/Codex không đồng nghĩa Codex CLI parity; native Anthropic/Claude không đồng nghĩa Claude Code parity. Hooks, plugins, local settings, built-in commands và provider-specific UI không tự xuất hiện.

Native OpenAI/Codex does not imply Codex CLI parity; native Anthropic/Claude does not imply Claude Code parity. Hooks, plugins, local settings, built-in commands, and provider-specific UI are not automatically provided.

Cả hai native profile hiện vẫn **PLANNED / NOT IMPLEMENTED**. Revision 13 upstream adapter BLOCKED vẫn giữ nguyên; audit này mở thêm hướng native provider-neutral để triển khai sau khi chốt API/model/configuration.

Both native profiles remain **PLANNED / NOT IMPLEMENTED**. The Revision 13 upstream-adapter BLOCKED status remains unchanged; this audit adds a provider-neutral native path for later implementation after API/model/configuration decisions are finalized.

### Quyết định cần chốt / Decisions required

- backend names: native-openai và native-anthropic;
- OpenAI Responses API version/model/base URL;
- Anthropic Messages API version/model/base URL;
- credential source and secret handling;
- whether live paid smoke tests are authorized;
- whether native ACP is the primary backend or an opt-in profile alongside subprocess adapters.
