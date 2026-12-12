# Agent ACP — Phase 1, Revision 5: Hướng dẫn nối ACP vào MCP của ForgeRust

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 4. Trạng thái đầu vào: **PARTIAL**. Tài liệu này sửa lại boundary kiến trúc: ACP adapter **được phép mở MCP**, nhưng chỉ được mở đúng MCP server do ForgeRust tạo và cung cấp. Đây là hướng dẫn code tiếp theo, chưa phải bằng chứng implementation hoặc live acceptance.

## 1. Kết luận bắt buộc

Không được loại bỏ toàn bộ MCP configuration khỏi ACP implementation. Cấu hình `mcpServers=[]` trong Revision 2–4 chỉ phù hợp với fixture `direct_text_only` dùng để kiểm tra transport ACP; nó không phải kiến trúc đích của ForgeRust.

Kiến trúc đích:

```text
ForgeRust ACP host
  ├─ xác minh project/session hiện tại
  ├─ tạo MCP session bound với ForgeRust
  ├─ khởi chạy hoặc expose ForgeRust MCP server
  ├─ tạo đúng một MCP server definition: forgerust
  └─ truyền definition đó vào ACP adapter
          ↓
      ACP adapter là MCP client
          ↓
      ForgeRust MCP server
          ↓
      Tool registry → project/session → FileService/EditWorkspace
```

Chính sách phải được biểu diễn rõ:

```text
mcp_servers = exactly [ForgeRust]
external_mcp_servers = denied
user_mcp_config = not loaded
project_mcp_config = not loaded
adapter_mcp_config_merge = denied
project_scope = bound server-side
edit_commit = approval-gated
```

Không được đổi thành một thiết kế trong đó adapter tự đọc `$HOME`, config project, MCP của Codex/Claude hoặc tự hợp nhất nhiều server. ACP adapter chỉ làm client của server mà ForgeRust cấp.

## 2. Phân biệt hai profile

### 2.1 `direct_text_only` — fixture/phase kiểm tra transport

Profile này có thể tiếp tục giữ:

```text
mcpServers = []
project binding = none
ForgeRust tools = none
```

Mục đích duy nhất là kiểm tra ACP handshake, text delta, completion, cancel và cleanup mà không mở tool. Profile này không được dùng để mô tả kiến trúc ACP tích hợp thật.

### 2.2 `forgerust_mcp` — profile ACP production target

Profile này phải:

- mở MCP do ForgeRust tạo;
- bind session vào project đã được ForgeRust xác minh;
- chỉ expose tool nằm trong registry/allowlist của ForgeRust;
- dùng FileService cho mọi đọc/ghi project-relative;
- dùng EditWorkspace cho thay đổi staged;
- giữ `edit_commit` sau approval rõ ràng;
- không cấp shell, terminal, filesystem tool độc lập của adapter;
- không import hoặc merge MCP ngoài ForgeRust.

`DirectProfile` hiện tại đang trả `profile_unavailable` vì runner live chưa có. Khi triển khai profile mới, không được biến env marker hiện tại thành bằng chứng isolation. Cần thêm capability/runner evidence riêng cho profile có MCP.

## 3. Không đoán schema adapter

ACP protocol chỉ quy định transport/session contract; cách truyền MCP server definition có thể khác giữa Codex ACP và Claude ACP. Trước khi code phải đọc đúng source/version của từng adapter:

- Codex ACP reference `2.13.0`, commit `38a82ceedd351841cf26b6a9d86f808a2fdcf051`;
- Claude ACP reference `0.117.0`, commit `a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45`;
- ACP Rust SDK reference `5.8.0`, commit `0a889cc08ee0d0df71810e58da7019241628575e`.

Phải xác minh từng adapter:

1. `mcpServers` được truyền ở `session/new`, startup argument, environment hay adapter-specific session option.
2. Server transport là stdio, HTTP hay endpoint khác.
3. Adapter có tự merge config user/project hay không.
4. Có tùy chọn chính thức để tắt config discovery/extra servers hay không.
5. Cách adapter báo `tools/list`, permission request, MCP error và shutdown.
6. Cách truyền session credential mà không lộ trong prompt, argv, stdout, stderr hoặc report.

Không hard-code một JSON shape cho cả Codex và Claude chỉ vì hai adapter cùng dùng ACP. Nếu contract không thể cưỡng chế chỉ một ForgeRust server, profile phải trả `profile_unavailable`, không chạy fallback trên host.

## 4. P0 — Tạo ForgeRust-bound MCP session

### 4.1 Dùng server và registry hiện có

Không tạo tool implementation thứ hai trong `src/cli/commands/agent.rs`. Tái sử dụng MCP server hiện có trong `src/modules/mcp/server.rs` và registry trong `src/modules/mcp/registry.rs`.

MCP session cần được tạo từ context đáng tin của ForgeRust:

- `project_id` được resolve từ host/session đã xác minh;
- workspace ID được tạo hoặc lấy từ session hiện tại;
- tool snapshot lấy từ registry chính thức;
- edit workspace thuộc lifecycle của MCP session;
- FileService được khởi tạo từ pool ForgeRust;
- agent không được gửi `project_id`, root path, workspace ID hoặc transaction ID để override.

Trong `run_tool`, tiếp tục giữ invariant hiện có: project scope lấy từ trusted MCP session, không lấy từ args của agent. `file_read`, code tools và edit tools phải đi qua boundary hiện có; không thêm direct filesystem path trong ACP adapter.

### 4.2 Chọn lifecycle transport

Ưu tiên thiết kế server-owned lifecycle, theo thứ tự cần xác minh:

1. ForgeRust khởi chạy một MCP stdio child riêng cho ACP session, với session credential ngắn hạn và context đã bind server-side.
2. Nếu adapter chỉ nhận command/args, ForgeRust truyền command cố định của chính ForgeRust cùng session handle không thể tự thay đổi.
3. Nếu dùng endpoint/socket, endpoint phải được ForgeRust tạo cho đúng session, bind local/permission phù hợp và không nhận URL tùy ý từ prompt.

Không dùng một MCP process global không có session boundary nếu các agent có thể nhìn thấy hoặc dùng lẫn project/workspace. Không truyền database URL, root path tùy ý, provider key hoặc secret store host vào MCP child.

### 4.3 Server definition khái niệm

Shape cuối phải theo contract adapter đã xác minh, nhưng policy logic tương đương:

```json
{
  "mcpServers": {
    "forgerust": {
      "command": "/absolute/path/owned-by-forgerust",
      "args": ["mcp", "serve", "--stdio", "--session", "<opaque-handle>"],
      "env": {
        "FORGERUST_MCP_SESSION": "<short-lived-opaque-value>"
      }
    }
  }
}
```

Đây chỉ là pseudoconfiguration, không được copy vào code trước khi adapter contract được xác minh. `command`, `args`, endpoint và env phải được ForgeRust tạo từ constant/operator configuration đã allowlist; không nhận chúng từ prompt.

## 5. P0 — Chặn config và tool ngoài ForgeRust

Trước khi gửi `session/new` hoặc prompt:

- chạy adapter với HOME/config directory cô lập nếu contract yêu cầu;
- không kế thừa user/project MCP config;
- không merge config mà adapter tự phát hiện;
- không cho phép adapter tự thêm MCP sau handshake;
- kiểm tra hoặc ghi nhận `tools/list` chỉ chứa tool ForgeRust được phép;
- từ chối nếu xuất hiện server name ngoài `forgerust`;
- từ chối nếu adapter yêu cầu shell/filesystem/terminal capability ngoài profile;
- không tự approve permission request.

Nếu adapter không cung cấp cách chứng minh các điều trên, kết quả phải là `profile_unavailable[forgerust_mcp]`. Không dùng `env_clear`, cwd scratch hoặc `mcpServers` truyền vào một lần như bằng chứng adapter không có config discovery.

## 6. P1 — Tích hợp vào code hiện tại

### `src/cli/commands/agent.rs`

Tách rõ các phần sau, không làm rối transport ACP hiện tại:

1. `DirectProfile` giữ guard executable/version/auth và phân biệt `direct_text_only` với `forgerust_mcp`.
2. `ForgeRustMcpConfig` là cấu hình nội bộ đã validate, không expose raw arbitrary command/URL.
3. `create_bound_mcp_session(...)` tạo context server-side và trả handle opaque/child specification.
4. `build_adapter_mcp_config(...)` tạo đúng một entry `forgerust` theo adapter contract.
5. `verify_mcp_capabilities(...)` kiểm tra tool/config/permission policy trước prompt.
6. `cleanup_mcp_session(...)` dừng MCP child/endpoint trước hoặc cùng lifecycle cleanup ACP.

Giữ nguyên các invariant đã pass ở Revision 2–4:

- frame/prompt bounded;
- session/request identity validation;
- chỉ update đúng session được render;
- chỉ `end_turn` là completion thành công;
- cancel bounded và cleanup process thuộc run;
- không log raw JSON, prompt, credential hoặc stderr thô.

### `src/modules/mcp/server.rs`

Bổ sung entrypoint lifecycle chỉ khi cần thiết cho ACP. Entrypoint phải:

- nhận session handle đã được ForgeRust cấp;
- resolve session/project server-side;
- không cho caller gửi project scope tùy ý;
- dùng registry snapshot đã allowlist;
- đóng session và workspace khi parent ACP run kết thúc;
- trả lỗi redacted khi handle hết hạn, sai session hoặc sai project.

Không bypass MCP JSON-RPC server hiện có bằng cách gọi thẳng tool handler từ adapter. Nếu host nội bộ gọi hàm dùng chung để spawn server, việc gọi đó vẫn phải đi qua cùng session admission và FileService boundary.

### `src/modules/mcp/registry.rs`

Dùng registry làm nguồn duy nhất cho `tools/list`. Không tạo catalog riêng trong adapter. Đặc biệt kiểm tra:

- `file_read` và code tools chỉ đọc trong project bound;
- edit operations chỉ sửa overlay;
- `edit_commit` không tự được approval;
- skill tools không được dùng để mở thêm MCP hoặc shell ngoài policy.

## 7. P1 — EditWorkspace và approval

MCP của ForgeRust không có nghĩa agent được ghi thẳng xuống đĩa:

```text
agent tool call
  → ForgeRust MCP session
  → EditWorkspace overlay
  → edit_diff/edit_status
  → explicit user approval
  → edit_commit
  → FileService + durable journal
```

`write_file`, `edit_file`, `delete_file`, `apply_patch` chỉ stage vào overlay. `edit_commit` phải là operation có approval gate do ForgeRust host điều khiển. Không để adapter có filesystem tool riêng để bypass overlay hoặc FileService.

Project root, transaction ID, workspace ID và commit approval không được lấy từ MCP arguments nếu chúng có thể được ForgeRust bind từ session.

## 8. Test plan bắt buộc

### Offline/fake adapter

- `direct_text_only` vẫn chứng minh ACP transport với `mcpServers=[]`.
- `forgerust_mcp` fake adapter nhận đúng một server definition tên `forgerust`.
- Fake adapter không thấy user/project/external MCP config.
- `tools/list` chỉ trả tool snapshot được ForgeRust allowlist.
- Tool call thiếu hoặc giả project ID vẫn dùng project bound của session hoặc bị từ chối đúng policy.
- `file_read` và code tools không thoát FileService boundary.
- edit tool chỉ làm thay đổi overlay; chưa approval thì file thật không đổi.
- `edit_commit` không chạy nếu thiếu approval.
- MCP child/endpoint được cleanup sau success, error, timeout, cancel và ACP EOF.
- Session của agent A không dùng được handle của agent B hoặc project khác.
- Adapter cố thêm MCP ngoài phải bị từ chối trước prompt hoặc trả profile unavailable.

### Adapter-specific contract tests

Tạo fixture riêng cho Codex và Claude, không dùng một mock shape chung để claim tương thích cả hai. Với mỗi adapter ghi:

- version/revision;
- vị trí truyền MCP config;
- config discovery behavior;
- tool listing;
- permission behavior;
- cleanup/exit evidence.

### Live smoke

Chỉ chạy sau khi có runner isolation, auth profile và operator approval như các revision trước. Không gửi source/diff/secret. Cần tách rõ:

- Codex live với ForgeRust MCP;
- Claude live với ForgeRust MCP;
- direct text-only live nếu vẫn giữ profile này;
- external MCP denial;
- project isolation;
- overlay/approval.

Không gọi fake adapter pass là live MCP pass. Không gọi local test là Remote CI evidence.

## 9. Validation và Definition of Done

Sau implementation cuối, chạy tuần tự:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Phase ACP-MCP chỉ được đánh giá đạt khi có evidence cho tất cả mục sau:

1. ACP adapter thật sự mở MCP client.
2. MCP server đó là server do ForgeRust tạo/cấp.
3. Chỉ có một server `forgerust`; không có merge/discovery ngoài policy.
4. Session/project scope được bind server-side.
5. Tool calls đi qua registry, FileService và EditWorkspace hiện có.
6. `edit_commit` vẫn approval-gated.
7. MCP lifecycle dừng cùng ACP lifecycle, không có orphan.
8. Codex và Claude được kiểm tra theo contract riêng nếu claim hỗ trợ cả hai.
9. Live evidence, offline evidence, blocked và not verified được báo cáo tách biệt.

Nếu thiếu runner isolation, auth, adapter capability evidence hoặc live backend, giữ trạng thái **PARTIAL/BLOCKED** tương ứng. Không xóa các guard hiện tại chỉ để adapter chạy được.

## 10. Cập nhật cần làm cho report/plan cũ

Khi implementation tiếp theo bắt đầu, các tài liệu cũ phải được hiểu như sau:

- Revision 1–4: lịch sử của direct/text-only và guard fail-closed; không phải quyết định cấm ACP mở MCP vĩnh viễn.
- `mcpServers=[]`: chỉ dành cho profile text-only/fixture.
- “không mở Phase 2 MCP” trong các revision cũ: giới hạn phạm vi của revision đó, không phải kiến trúc cuối.
- Phase tiếp theo phải ghi rõ: **ACP mở MCP của ForgeRust, không mở MCP tùy ý của adapter**.

Tài liệu này không thay đổi trạng thái nghiệm thu hiện tại: theo report Revision 4, Phase 1 vẫn **PARTIAL**, Codex/Claude live vẫn BLOCKED, OS-level isolation và Remote CI chưa được xác minh.
