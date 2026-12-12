# Agent ACP — Phase 1, Revision 6: Triển khai MCP ForgeRust trong lifecycle ACP

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 5. Trạng thái đầu vào: **PARTIAL**. Revision 5 mới chốt policy/model offline; tài liệu này hướng dẫn phần code tiếp theo để ACP adapter thật sự mở đúng MCP của ForgeRust. Chưa được dùng tài liệu này để claim live Codex/Claude đã pass.

## 1. Mục tiêu Revision 6

Revision 6 không xóa cấu hình MCP và không quay lại mô hình `mcpServers=[]` cho ACP tích hợp. Mục tiêu là nối ba lifecycle thành một flow có ownership rõ ràng:

```text
ForgeRust host
  → tạo context MCP bound server-side
  → khởi chạy/expose MCP ForgeRust cho đúng session
  → truyền đúng một MCP definition cho adapter
  → ACP adapter mở MCP client
  → agent gọi ForgeRust tools
  → host cleanup MCP cùng ACP
```

`mcpServers=[]` chỉ còn hợp lệ trong fixture `direct_text_only`. Profile tích hợp phải dùng chính sách:

```text
servers = exactly [forgerust]
external/user/project MCP = denied
project scope = trusted server session
tool catalog = ForgeRust registry snapshot
file access = FileService
edits = EditWorkspace
commit = explicit approval
```

Revision 6 phải giữ trạng thái **PARTIAL/BLOCKED** cho mọi phần chưa có evidence trực tiếp.

## 2. Phạm vi và thứ tự triển khai

Làm theo thứ tự sau, không mở live adapter trước khi bước contract và fake lifecycle pass:

1. Chốt contract MCP injection riêng cho Codex ACP và Claude ACP.
2. Tạo session context ForgeRust server-side, không lấy scope từ prompt.
3. Tạo transport MCP có lifecycle bounded cho từng ACP run.
4. Xây adapter-specific MCP configuration từ model policy đã validate.
5. Kiểm tra tool catalog, config discovery và permission behavior.
6. Nối prompt ACP với MCP session và cleanup chung.
7. Test fake/contract, sau đó mới cân nhắc live smoke đã được operator duyệt.

Không gộp tất cả vào `execute()` và không viết một JSON shape giả dùng cho cả hai adapter.

## 3. P0 — Chốt contract adapter trước khi code production

Các reference đã được ghi trong Revision 5:

- ACP Rust SDK `5.8.0`, commit `0a889cc08ee0d0df71810e58da7019241628575e`;
- Codex ACP `2.13.0`, commit `38a82ceedd351841cf26b6a9d86f808a2fdcf051`;
- Claude ACP `0.117.0`, commit `a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45`.

Với từng adapter, phải đọc source/contract và ghi evidence cho:

- MCP server definition được gửi ở đâu: `session/new`, startup config, environment hoặc option riêng;
- transport MCP được hỗ trợ: stdio, HTTP hoặc loại khác;
- adapter có tự đọc/merge user config, project config hoặc built-in server không;
- cách tắt discovery/extra servers bằng official option hoặc isolated config directory;
- thời điểm adapter khởi chạy MCP child và cách báo child exit;
- cách `tools/list`, tool call, permission request và MCP error đi qua ACP;
- cách truyền handle/session credential không lộ trong argv, prompt, stdout, stderr, log hoặc report;
- shutdown/cancel có đóng MCP child hay phải do ForgeRust supervisor thu hồi.

Nếu một adapter không cung cấp contract cưỡng chế được “chỉ ForgeRust MCP”, adapter đó phải trả:

```text
profile_unavailable[forgerust_mcp]
```

Không suy compatibility từ việc hai adapter cùng nói ACP. Không dùng fake adapter shape chung làm bằng chứng Codex/Claude tương thích.

## 4. P0 — Model và tạo bound MCP session

### 4.1 Giữ model policy, bổ sung validated runtime state

`ForgeRustMcpConfig` trong `src/cli/commands/agent.rs` hiện là policy model gồm opaque session handle và allowlist. Không biến nó thành nơi nhận raw command/URL/config.

Tách các loại dữ liệu:

```text
McpPolicy
  → immutable server/tool policy

BoundMcpSession
  → trusted project/session/workspace context
  → owned MCP child or endpoint
  → cleanup state

AdapterMcpConfig
  → adapter-specific representation created by ForgeRust
```

Các type này không được nhận `project_id`, root path, workspace ID, transaction ID, executable, endpoint hoặc secret từ prompt. Mọi giá trị runtime phải đến từ ForgeRust host/session đã xác minh hoặc constant/operator configuration đã allowlist.

### 4.2 Context phải bind server-side

Khi tạo `BoundMcpSession`:

- resolve `project_id` từ CLI/host authorization context đã xác minh;
- tạo hoặc lấy workspace thuộc session hiện tại;
- giữ `EditWorkspace` của session trong lifecycle MCP;
- lấy tool snapshot từ `ToolRegistry`, không tạo catalog thứ hai;
- khởi tạo `FileService` từ pool hiện hữu;
- cấp handle opaque ngắn hạn, bounded, không chứa path/ID nhạy cảm;
- reject handle hết hạn, dùng sai session hoặc dùng cho project khác.

Agent chỉ được gửi tool arguments nghiệp vụ. Không để agent override project scope bằng args.

`Session` hiện có trong `src/modules/mcp/server.rs` đã giữ `project_id`, tool snapshot, `edit_workspace` và active workspace. Tận dụng boundary này; không tạo struct parallel trong agent command có thể đi vòng `run_tool`.

### 4.3 Tool allowlist

Revision 5 đã kiểm thử offline allowlist đọc:

```text
file_read, code_read, code_search, code_grep
```

Revision 6 có thể mở rộng staged edit tools chỉ sau khi test approval hoàn chỉnh:

```text
edit_begin, edit_status, edit_diff,
edit_file, write_file, delete_file, apply_patch
```

`edit_commit` không được auto-allow cho agent. Nếu cần hỗ trợ commit, host phải giữ approval gate riêng và truyền một approval state không thể tự tạo bởi tool call. Không thêm shell, terminal, arbitrary filesystem, hooks hoặc plugin tool.

## 5. P0 — Chọn và triển khai MCP transport

Ưu tiên một trong các mô hình sau sau khi adapter contract được xác minh:

### A. MCP stdio child riêng cho mỗi ACP session

ForgeRust spawn server command cố định của chính ForgeRust, truyền session handle opaque qua cơ chế adapter chính thức. Supervisor sở hữu child và process group. Khi ACP thành công, lỗi, timeout, cancel hoặc EOF, phải cleanup MCP child bounded rồi reap.

### B. ForgeRust-owned local endpoint

ForgeRust tạo endpoint local riêng cho session, permission/confinement phù hợp, rồi cấp endpoint qua adapter schema. Endpoint không được nhận từ prompt, không dùng global shared server không có session boundary, và phải đóng khi ACP run kết thúc.

### C. In-process bridge/proxy

Chỉ dùng nếu adapter contract bắt buộc một transport khác. Proxy phải giữ nguyên MCP JSON-RPC/session/tool boundary, không gọi thẳng handler để bypass admission, registry, FileService hoặc EditWorkspace.

Không chọn mô hình chỉ vì dễ test. Ghi rõ vì sao transport được chọn, ai sở hữu process/socket, cách chống cross-session, timeout, cancellation và cleanup.

## 6. P0 — Xây adapter MCP config

Tạo builder riêng theo backend, ví dụ về mặt trách nhiệm:

```text
build_codex_mcp_config(bound_session)
build_claude_mcp_config(bound_session)
```

Tên hàm có thể khác, nhưng không dùng một builder chung nếu wire contract khác nhau.

Mỗi builder phải:

- tạo đúng một server name `forgerust`;
- trỏ tới transport/server instance do ForgeRust sở hữu;
- không đưa server ngoài allowlist;
- không merge config user/project/home;
- không nhận arbitrary command/URL/args từ prompt;
- không đưa provider credential vào MCP child;
- dùng handle/session token ngắn hạn hoặc IPC binding đã được xác minh;
- trả lỗi trước spawn nếu không thể disable external discovery;
- giữ cấu hình trong memory, không ghi raw secret/config ra repo hoặc log.

Pseudoconfiguration chỉ để minh họa policy, không phải wire contract:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/absolute/path-owned-by-forgerust",
      "args": ["mcp", "serve", "--stdio", "--session", "opaque-handle"]
    }
  }
}
```

Không copy shape này vào Codex hoặc Claude trước khi source/reference xác minh.

## 7. P1 — Nối vào `src/cli/commands/agent.rs`

Giữ transport ACP hiện tại độc lập với MCP lifecycle bằng một orchestration flow rõ ràng:

```text
validate prompt/profile
  → create BoundMcpSession
  → build adapter-specific MCP config
  → spawn adapter with explicit config
  → initialize/session/new
  → verify ForgeRust MCP/tool policy
  → session/prompt
  → stream text/tool progress
  → cancel or completion
  → cleanup adapter
  → cleanup MCP session
```

Các helper nên có trách nhiệm riêng:

- `create_bound_mcp_session`: admission, project binding, workspace and handle;
- `build_*_mcp_config`: adapter-specific config only;
- `verify_mcp_session`: server identity, tool allowlist and session binding;
- `cleanup_mcp_session`: bounded shutdown, kill/reap and overlay disposal policy.

Không gọi direct `run_tool` từ ACP adapter. Adapter phải kết nối MCP như client; ForgeRust MCP server mới xử lý JSON-RPC và gọi registry/FileService/EditWorkspace.

Giữ nguyên guard đã pass:

- ACP protocol integer `1`;
- frame limit/prompt limit;
- request/session identity;
- control/C1/bidi filtering;
- only `end_turn` success;
- cancel bounded;
- no raw prompt/JSON/credential/stderr logging;
- no arbitrary executable/endpoint/key from prompt.

Nếu MCP setup fail, phải cleanup mọi resource đã tạo và trả lỗi redacted; không fallback sang `mcpServers=[]` trong profile `forgerust_mcp`, vì như vậy sẽ chạy agent mà thiếu tool boundary dự kiến.

## 8. P1 — Nối vào MCP server, registry và FileService

### `src/modules/mcp/server.rs`

Thêm entrypoint/session admission chỉ khi cần cho ACP. Nó phải:

- nhận handle do ForgeRust cấp;
- resolve trusted `Session` server-side;
- không nhận project/root override;
- snapshot registry đúng thời điểm;
- reject handle sai/hết hạn/cross-project;
- giữ `edit_workspace` cùng lifecycle;
- phát lỗi đã lọc secret/path nhạy cảm.

Không tạo một server ACP-specific có logic tool khác với MCP standalone.

### `src/modules/mcp/registry.rs`

`tools/list` phải lấy từ registry snapshot/allowlist. Agent session không được mutate registry. Kiểm tra `ToolRegistryAdmin` boundary và không expose mutation cho adapter.

### FileService/EditWorkspace

Mọi project-relative read/write/delete/checksum vẫn đi qua FileService. Edit operations chỉ stage overlay. `edit_diff`/`edit_status` dùng để xem staged state. `edit_commit` cần host approval và durable transaction; không để MCP config hay ACP permission tự biến thành approval.

## 9. P1 — Test matrix

### 9.1 Unit/policy

- server name ngoài `forgerust` bị reject;
- allowlist không chứa shell/terminal/arbitrary filesystem;
- opaque handle rỗng, quá dài, ký tự không hợp lệ, hết hạn hoặc cross-session bị reject;
- project ID/root/workspace/transaction từ input agent không override trusted session;
- `edit_commit` thiếu approval bị reject;
- config builder không log secret hoặc raw config.

### 9.2 Fake MCP server + fake ACP adapter

- ForgeRust tạo MCP session trước prompt;
- fake adapter nhận đúng config riêng của backend;
- adapter mở MCP client tới ForgeRust server;
- `tools/list` chỉ trả allowlist;
- fake external/user/project MCP bị phát hiện và bị reject;
- tool call `file_read`/code read giữ đúng project;
- edit call đổi overlay nhưng file thật chưa đổi;
- commit không chạy khi chưa approval;
- session A không đọc/call session B;
- ACP success/error/EOF/timeout/cancel đều dừng MCP và không để orphan.

### 9.3 Adapter-specific contract tests

Tạo fixture riêng cho Codex và Claude. Mỗi fixture phải kiểm tra wire contract thực tế, không chỉ kiểm tra một Rust struct nội bộ:

- vị trí MCP config;
- server process startup;
- discovery disabled/isolated;
- tool listing;
- call/result/error;
- cancel/shutdown;
- exit/cleanup.

### 9.4 Live gate

Chỉ chạy khi operator đã duyệt executable/version/auth/profile isolation và prompt không nhạy cảm. Ghi riêng Codex và Claude:

- adapter revision/version;
- MCP server identity `forgerust`;
- tool listing;
- một read-only tool call;
- blocked external MCP evidence;
- project binding;
- cancel/cleanup;
- exit code và artifact cleanup.

Không gửi source/diff/secret. Không claim live nếu Claude Code vẫn dưới minimum `2.1.328` hoặc runner isolation/auth chưa có. Không biến local/fake PASS thành remote CI evidence.

## 10. Validation và Definition of Done

Sau source change chạy tuần tự:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Báo cáo riêng:

- policy/unit;
- fake ACP transport;
- fake MCP lifecycle;
- Codex contract/live;
- Claude contract/live;
- FileService/project isolation;
- overlay/approval;
- cleanup/orphan check;
- blocked/unsupported;
- remote CI exact SHA/run.

Revision 6 chỉ đạt mục tiêu implementation khi:

1. ACP adapter thật sự mở MCP client.
2. MCP client chỉ kết nối server do ForgeRust sở hữu.
3. Có exactly one `forgerust` server và external discovery bị chặn/chứng minh không tồn tại.
4. Session/project/workspace được bind server-side.
5. Tool calls đi qua registry, FileService và EditWorkspace hiện có.
6. `edit_commit` vẫn approval-gated.
7. ACP và MCP cleanup cùng lifecycle, không orphan.
8. Codex và Claude có contract evidence riêng trước khi claim hỗ trợ.
9. Live/fixture/local/remote evidence không bị trộn.

Nếu chưa đạt một gate, giữ **PARTIAL**, **BLOCKED** hoặc **NOT VERIFIED** đúng nguyên nhân. Không xóa `DirectProfile` guard, không fallback sang host project thật và không bỏ MCP configuration chỉ để làm transport test xanh.
