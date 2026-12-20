# Native Agent — Phase N3, Revision 1: ForgeRust MCP, FileService và overlay

**Trạng thái: PLANNED.** N2 đã PASS local trong phạm vi HTTP loopback, SSE bounded decoder và client-side cancellation (`432 passed / 0 failed / 4 ignored`). N2 chưa có MCP native production dispatch, FileService binding, EditWorkspace overlay hay agent orchestration. N3 nối native Anthropic transport vào các boundary ForgeRust hiện có; không thay đổi ACP Codex/Claude.

## 1. Mục tiêu và ranh giới

Luồng mục tiêu của N3:

```text
Native Anthropic transport
  -> bounded tool_use
  -> host authorization/session binding
  -> MCP server duy nhất: forgerust
  -> FileService / index-cache / EditWorkspace overlay
  -> bounded tool_result
  -> Anthropic continuation payload
```

N3 phải làm được một native tool turn thật trong phạm vi host đã authorize:

- model nhận tool definitions đúng profile;
- tool call được kiểm tra correlation, catalog, project và permission;
- `code_search`, `code_read`, `file_read` chạy qua ForgeRust;
- staged edit, nếu profile cho phép, ghi vào overlay và đọc lại được từ overlay;
- `edit_commit` vẫn yêu cầu host approval;
- tool result quay lại Anthropic đúng `tool_use_id`;
- không tự discovery MCP/config/hooks/plugins;
- không đọc hoặc sửa filesystem trực tiếp từ native runtime.

N3 **không** làm:

- không viết agent loop nhiều request hoàn chỉnh — thuộc N4;
- không mở public CLI/backend routing — thuộc N5;
- không gọi Anthropic API thật/paid smoke — thuộc N6;
- không dùng Claude Code CLI, `claude-agent-acp`, Node.js hay `anthropic-sdk-rust`;
- không triển khai OpenAI/Codex native;
- không sửa hoặc xóa ACP code, executable mapping, namespace, broker hay ACP tests.

## 2. Boundary source phải đọc trước khi code

Trước mỗi thay đổi dùng workflow bắt buộc:

```text
code_search(include_related=true)
-> code_read(path, symbol, expected_sha256)
-> hiểu production caller/callee/test
-> sửa tối thiểu
-> code_search lại
-> code_read checksum mới
-> validate
```

Các boundary đã xác nhận:

- `src/modules/agent/anthropic.rs` và `src/modules/agent/anthropic/{payload,decoder,tests}.rs`: request, event, bounded stream và provider tool ID của N2.
- `src/modules/agent/contract.rs`: `NativeRequest`, `NativeProvider`, `ProviderEvent`, `ToolArguments`, `ToolBoundary`, quota và correlation.
- `src/modules/mcp/agent_session.rs::BoundMcpSession`: session MCP ngắn hạn, credential private, catalog verification, task lifecycle và optional `EditContext`.
- `src/modules/mcp/server.rs::run_tool`: dispatch tool production và các guard MCP hiện có.
- `src/modules/mcp/agent_edits.rs::EditContext`: workspace overlay, `project_id`, `session_id`, `FileService`, expiry, revoke và approval gate.
- `src/modules/tools/file_read.rs::read`: bounded path/range read và staged/disk source behavior.
- `src/modules/tools/edit_overlay.rs::StagedEntry`: staged overlay representation.

Search result chỉ là evidence vị trí; không suy caller/callee từ tên. Nếu related graph rỗng, ghi đúng giới hạn đó trong report.

## 3. Thiết kế host-side bridge

Tạo adapter nội bộ nhỏ giữa native contract và ForgeRust MCP session, ví dụ trong module agent/native hoặc mcp bridge hiện có. Không tạo server thứ hai và không copy logic của `run_tool`.

Bridge nhận từ host:

- trusted `BoundMcpSession`/session handle;
- actor identity, `project_id`, native session/turn/request correlation;
- profile đã resolve;
- cancellation/deadline;
- native provider `ToolCall` đã parse bounded.

Bridge phải:

1. xác minh session còn hạn, chưa revoke và catalog đã verified;
2. xác minh actor/project/session binding ở host boundary;
3. map provider tool name vào catalog ForgeRust;
4. validate arguments theo schema tool trước dispatch;
5. gọi cùng MCP dispatcher production như các caller khác;
6. trả kết quả bounded/redacted cùng correlation;
7. bảo đảm tool call chỉ được xử lý một lần;
8. chuyển cancellation/timeout xuống operation khi boundary hỗ trợ;
9. không giữ lock qua `.await` nếu lock bảo vệ `EditContext` hoặc DB resource;
10. biến lỗi thành tool error bounded, không panic và không làm toàn turn thành success.

Không để model truyền các trường sau để override host:

```text
project_id
actor_id
session_id
workspace_id
transaction_id
server name/address/token
filesystem root
credential
approval token
```

Các giá trị này lấy từ host-bound context. Provider `tool_use_id` chỉ dùng để nối continuation; không dùng làm identity hoặc authorization.

## 4. Catalog và profile policy

Dùng catalog từ `BoundMcpSession`/agent session, không tự tạo catalog khác trong native adapter.

### `direct_text_only`

- gửi `tools=[]`;
- không có project/session binding;
- nếu provider vẫn phát tool call thì từ chối bằng lỗi policy bounded;
- không fallback âm thầm sang integrated profile.

### `forgerust_read_only`

Chỉ publish đúng các tool được profile cho phép:

```text
file_read
code_read
code_search
code_grep
```

MCP logical server duy nhất là:

```text
forgerust
```

### `forgerust_staged_edit`

Publish read/search tools và staged edit tools đã có policy. Edit operation chỉ ghi overlay. `edit_commit` không publish như quyền tự động của model; nếu cần hỗ trợ approval, model chỉ tạo proposal/diff hoặc host-issued approval flow riêng.

Catalog phải deterministic: tên, schema, giới hạn và thứ tự ổn định. Không nhập user/project/external MCP declaration. Không đọc `.mcp.json`, `~/.claude`, hooks, plugins hoặc config provider để mở thêm server.

## 5. Tool mapping và phạm vi dữ liệu

### Search/read

- `code_search` phải đi qua search domain/index hiện có, luôn bind `project_id`, giữ limit/rank/cursor bounds và không trả stale/ambiguous/deleted evidence như current.
- `code_read` dùng symbol/index/cache contract, checksum và project scope; native không truy cập cache nội bộ trực tiếp.
- `code_grep` dùng bounded query/path scope và project boundary.
- `file_read` không được đổi thành symbol lookup. Nó nhận `path`, `start_line`, `end_line`, `max_bytes`, `include_line_numbers` và đọc qua FileService theo fixed-size chunks.
- Khi file có staged entry, FileService trả source `staged`; nếu không, trả `disk`. Giữ `sha256`, `total_lines`, `next_line`, `next_byte_offset` và numbered content contract.

### Native result

Mỗi result phải có:

- native host correlation;
- provider `tool_use_id` nguyên vẹn;
- bounded content;
- success/error indication;
- redacted diagnostic nếu operation thất bại.

Không đưa raw database error, path tuyệt đối, token, key, credential, server address hay unbounded file contents vào event/log. Tool result quá quota phải fail trước khi gửi continuation.

## 6. EditWorkspace overlay và approval

N3 tái sử dụng `EditContext` hiện có, nơi đã bind:

```text
workspace
workspace_id
project_id
session_id
FileService
expiry
revoked
approval
```

Quy tắc bắt buộc:

- staged write chỉ đi qua EditWorkspace/FileService;
- path luôn project-relative và root-confined;
- checksum/base snapshot phải được kiểm tra trước mutation overlay;
- serialize mutation theo gate hiện có;
- native agent được đọc lại staged content và xem diff;
- file trên disk không đổi trước host approval;
- `edit_commit` chỉ host gọi sau khi approval được xác thực;
- không implicit commit sau success, error, EOF, timeout, cancel hoặc disconnect;
- workspace/session hết hạn hoặc revoked thì mọi edit/read staged operation bị từ chối;
- project/session khác không được quan sát overlay;
- commit conflict/stale checksum phải fail closed, không overwrite mù.

Không tạo test chỉ ghi file disk để chứng minh edit. Test phải đi qua MCP/FileService/EditWorkspace production path và assert disk, overlay, checksum, project isolation và approval state.

## 7. Test plan N3

### Catalog/authorization

- native profile nhận đúng một server `forgerust`;
- `direct_text_only` không nhận tools;
- duplicate/unknown/out-of-profile tool bị từ chối;
- missing readiness, expired/revoked session và invalid actor/project bị từ chối;
- model-supplied project/workspace/server/token override bị từ chối;
- call cũ, sai turn/request hoặc replay bị từ chối;
- project A không đọc được catalog/data/overlay của project B.

### Production read path

- native `code_search` dùng shared search path và giữ project scope;
- native `code_read` dùng checksum/current cache contract;
- native `file_read` đọc range, không đọc toàn file, giữ next offsets và line numbering;
- disk/staged source được phân biệt;
- path traversal, symlink/no-follow và file ngoài root bị từ chối;
- oversized query/result/file chunk bị bounded.

### Staged edit

- staged write tạo overlay, không đổi disk;
- `file_read` sau edit thấy overlay;
- diff phản ánh đúng staged bytes/checksum;
- session/project khác không thấy staged entry;
- cancel/error/EOF/timeout/disconnect không commit;
- approval sai, thiếu hoặc hết hạn không commit;
- valid host approval commit đúng file qua FileService;
- stale base checksum/conflict fail closed;
- revoke/expiry dọn overlay/task và chặn operation tiếp theo.

### Native continuation

Dùng fake Anthropic transport của N2 để chứng minh:

```text
ToolCall(provider_tool_use_id)
 -> ForgeRust dispatch
 -> bounded ToolResult
 -> continuation assistant/tool-result order đúng
```

Test không gọi API thật và không dùng ACP làm provider thay thế. Cancellation test phải phân biệt client response cancellation của N2 với operation/tool cleanup của N4.

## 8. Validation và evidence

**Trong lúc code: chạy test hẹp theo phần vừa sửa, không chạy full suite.** Chia N3 thành từng lát: catalog/binding → read dispatch → staged edit/approval → continuation. Hoàn thiện một lát và chạy test cho lát đó trước khi sang phần tiếp theo.

```bash
# Thay TEN_TEST bằng tên hoặc prefix test đã xác nhận; kiểm tra có test thực sự chạy.
cargo test --lib TEN_TEST
```

- Nếu chỉ sửa native bridge/contract, chạy test native tương ứng. Không chạy trùng hai bộ lọc `modules::agent` và `agent`.
- Nếu đụng dispatcher hoặc policy MCP dùng chung, chạy thêm `cargo test --test agent_mcp TEN_TEST -- --test-threads=1`. Nếu đổi đường đọc file, chạy test liên quan trong `file_read`. Với overlay, chọn case staging, đọc lại, isolation và approval liên quan. Chỉ chạy ACP regression nếu sửa hoặc ảnh hưởng đường dùng chung với ACP.
- Giữ Cargo incremental theo mặc định và dùng lại cùng build profile/target directory. Không `cargo clean` hoặc tắt incremental theo thói quen. Chỉ chạy serial với suite/fixture có tài nguyên dùng chung cần tránh va chạm.
- Khi sửa riêng tài liệu, chỉ kiểm tra diff; không cần build hay chạy test Rust.

**Khi bàn giao N3:** gom các test mục tiêu của những boundary thực sự thay đổi, rồi chạy `cargo fmt --all && cargo fmt --all --check`, `git diff --check` và `cargo check --all-targets` một lượt trên source cuối. Đây không phải yêu cầu chạy full test suite. Chỉ chạy `cargo test --all-targets --no-fail-fast -- --test-threads=1` nếu thay đổi ảnh hưởng rộng mà test mục tiêu không bao phủ được, hoặc có gate nghiệm thu yêu cầu. Không chạy lại full suite chỉ để cập nhật báo cáo; số liệu cũ giữ nguyên phạm vi source đã kiểm thử.

Database/MCP tests phải dùng disposable schema và cleanup đúng resource sở hữu. Report tách rõ passed, failed, ignored; ignored không tính PASS. Local test không phải Remote CI. Không bật live tests hoặc gửi credential thật ở N3.

Sau edit thực hiện lại:

```text
code_search -> code_read(expected_sha256 mới)
```

cho bridge symbol, MCP caller, FileService/EditWorkspace caller và tests. Ghi checksum source, dirty tree, test counts, schema/resource cleanup và các phần NOT RUN/BLOCKED.

## 9. Điều kiện bàn giao N4

N3 chỉ PASS khi có evidence production-path cho:

- catalog đúng profile và duy nhất `forgerust`;
- authorization/correlation/project isolation;
- native read tools qua MCP/FileService/index/cache;
- staged edit qua overlay, không disk mutation trước approval;
- valid host approval mới commit;
- cancel/error/EOF/timeout/disconnect không implicit commit;
- bounded/redacted tool results và continuation đúng provider ID;
- ACP checksums/routing không đổi;
- N1/N2 regression không fail.

N3 không được claim:

```text
agent loop nhiều turn hoàn chỉnh
Claude Code parity
live Anthropic acceptance
public CLI native
OpenAI/Codex native
Remote CI
```

Các mục đó chuyển sang N4–N7. Không commit/push nếu chưa có yêu cầu rõ ràng.
