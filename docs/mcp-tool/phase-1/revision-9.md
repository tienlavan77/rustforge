# ForgeRust MCP Tool — Phase 2 / Revision 9
## Hướng dẫn hoàn tất dynamic registry runtime, notification và draining

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-8-rp.md`, `docs/mcp-tool/phase-1/revision-8.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 8

Revision 8 đã được kiểm thử cho phần đã triển khai, nhưng chưa hoàn tất Phase 2.

Đã có evidence PASS local:

```text
ToolRegistry model/bootstrap
registry revision cơ bản
lifecycle transition unit tests
session snapshot dùng cho tools/list
tools/call registry lookup cơ bản
Phase 1 skill/stdin integration regression
```

Chưa có evidence production cho:

```text
trusted runtime mutation boundary
registry change event
notifications/tools/list_changed
session snapshot refresh/invalidation policy
in-flight invocation lease
safe draining trước disable/remove
admin authorization
```

Không được ghi `MCP Phase 2: PASS` chỉ dựa trên các unit test Revision 8.

## 2. Phạm vi R9

R9 phải sửa code và thêm test production cho bốn nhóm còn thiếu:

1. `ToolRegistryAdmin` hoặc service boundary tương đương cho trusted mutation.
2. Registry event và notification queue hợp lệ cho MCP stdio.
3. Invocation guard/active counter và draining semantics.
4. Snapshot/list/call behavior khi registry thay đổi.

Không làm trong R9:

```text
HTTP/Streamable HTTP/Agent SDK — Phase 3;
full capability policy và persistent admin API — Phase 4;
arbitrary filesystem, shell hoặc network tool;
viết lại skill search/load/source-loader;
đưa registry mutation vào tools/call của agent.
```

## 3. Kiến trúc runtime cần đạt

Giữ registry trong server lifetime, không tạo registry mới cho mỗi request:

```text
McpServerState
  -> ToolRegistry
  -> ToolRegistryAdmin
  -> RegistryEvent subscribers
  -> SessionContext
       -> project_id
       -> ToolPolicy
       -> ToolSnapshot
       -> notification queue
  -> existing skill handlers
```

Với stdio hiện tại, một process có một session nên có thể dùng state sở hữu bởi server process. Không dùng process-global mutable singleton. Thiết kế public/internal API phải cho phép Phase 3 dùng registry chung cho nhiều HTTP sessions.

`tools/call` chỉ resolve handler từ `ToolDefinition.handler`; không dispatch bằng danh sách tên hard-code riêng bên ngoài registry.

## 4. Trusted admin boundary

Tạo service nội bộ tương đương:

```rust
pub struct ToolRegistryAdmin {
    // registry access and safe audit/event publication
}
```

API tối thiểu:

```rust
register
publish
enable
begin_drain
disable
remove
```

Yêu cầu:

```text
agent MCP session không có admin capability;
không có tool/call nào gọi được lifecycle mutation;
admin call phải đi qua trusted service/fixture riêng;
mutation sai authorization bị từ chối trước khi đổi registry;
mutation hợp lệ trả RegistryChange;
không log handler pointer, filesystem path, schema content hoặc secret;
audit event chỉ chứa name/version/status/revision và kết quả an toàn.
```

Nếu chưa làm CLI admin, report phải ghi rõ CLI/API admin persistent deferred Phase 4. Không tạo CLI giả chỉ để pass test.

## 5. Registry events và `tools/list_changed`

Mỗi mutation phải tạo event nội bộ có tối thiểu:

```rust
pub struct RegistryEvent {
    pub old_revision: u64,
    pub new_revision: u64,
    pub name: String,
    pub version: String,
    pub list_changed: bool,
}
```

Policy bắt buộc:

```text
revision tăng đúng một lần cho mutation hợp lệ;
mutation bị reject không phát event và không đổi revision;
list_changed chỉ true khi visibility của tools/list đổi;
register Draft không làm thay đổi tools/list;
Publish/Enable/Disable/Remove phát list_changed khi snapshot visibility đổi;
Draining phải từ chối invocation mới và policy list phải nhất quán;
```

Khi event có `list_changed = true` và client đã quảng bá `listChanged`:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Notification phải:

```text
không có id;
không chứa handler hoặc nội bộ registry;
không ghi lẫn content skill;
không tạo stdout ngoài JSON-RPC;
client không đăng ký notification vẫn không panic;
```

Vì stdio server đang xử lý request tuần tự, cần chọn một contract rõ ràng:

```text
hoặc queue notification và flush trước response kế tiếp;
hoặc expose poll/drain API nội bộ để harness kiểm tra notification.
```

Không tự ý gửi notification cho mutation không làm thay đổi danh sách public.

## 6. Snapshot và stale policy

Session snapshot phải có revision và danh sách tool được phép:

```text
initialize -> snapshot ở revision N;
registry mutation -> registry revision N+1;
session cũ không tự thấy tool mới nếu chưa refresh;
notification báo client cần gọi tools/list lại;
tools/list trước refresh trả snapshot cũ;
tools/list sau refresh trả snapshot mới;
tools/call phải kiểm tra snapshot và status hiện tại;
```

Có thể chọn một trong hai policy, nhưng phải code và test nhất quán:

```text
A. mutation tự refresh snapshot của session hiện tại;
B. mutation chỉ phát notification, session refresh explicit/internal.
```

Khuyến nghị R9 dùng policy B để giữ snapshot semantics deterministic và sẵn sàng cho nhiều HTTP sessions. Nếu chọn A, phải bảo đảm không làm session project/context thay đổi.

Thêm typed error tương đương `ToolSnapshotStale` nếu call phát hiện snapshot không còn hợp lệ. Không lộ chi tiết lock hoặc internal state qua MCP error.

## 7. In-flight invocation và draining

Thêm lease/guard cho mỗi call hợp lệ:

```rust
pub struct ToolInvocationGuard {
    tool_name: String,
    version: String,
    registry_revision: u64,
}
```

Flow bắt buộc:

```text
Enabled -> acquire guard -> execute handler outside registry lock;
Enabled -> Draining -> reject new calls with tool_draining;
guard đã acquire trước drain được chạy đến completion/cancellation;
active_count > 0 -> không được xóa handler/definition;
active_count = 0 -> disable/remove theo lifecycle policy;
guard drop luôn giảm active_count, kể cả handler lỗi.
```

Không giữ mutable registry lock trong lúc gọi `discover`, `load_selected` hoặc handler domain.

Nếu chưa có timeout/cancellation contract, phải:

```text
không giả vờ đã hỗ trợ timeout;
ghi rõ guard drop behavior;
kiểm thử concurrent drain bằng barrier/channel;
không remove khi active_count còn > 0;
```

## 8. Dispatch qua `ToolHandler`

Sửa `call_tool`:

```text
registry lookup -> ToolDefinition
snapshot/policy check
acquire invocation guard
match definition.handler
  SkillsDiscover -> existing discover flow
  SkillsLoad -> existing load flow
  SkillsDiscoverAndLoad -> existing combined flow
release guard
```

Không dùng điều kiện tên tool làm nguồn sự thật thứ hai như:

```rust
if !matches!(name, "skills_discover" | ...)
```

Tên chỉ được dùng để lookup registry; handler enum mới quyết định dispatch. Nếu name và handler không nhất quán, trả lỗi registry an toàn.

## 9. Tests bắt buộc

Tạo test production tương đương các target sau, hoặc mở rộng target hiện có nếu crate layout yêu cầu:

```text
tests/mcp_registry.rs
tests/mcp_registry_lifecycle.rs
tests/mcp_tool_snapshot.rs
tests/mcp_tools_list_changed.rs
tests/mcp_drain.rs
```

### Admin authorization

```text
agent không gọi được register/publish/enable/disable/drain/remove;
trusted admin fixture gọi được mutation hợp lệ;
unauthorized mutation không đổi revision;
mutation hợp lệ tạo RegistryChange/audit event;
```

### Notification

```text
visibility mutation tạo notifications/tools/list_changed;
Draft register không tạo list_changed;
invalid mutation không tạo notification;
notification là JSON-RPC notification không có id;
client listChanged=false không panic và không nhận notification;
notification không lộ nội bộ.
```

### Snapshot

```text
snapshot revision N giữ nguyên trước refresh;
registry enabled tool mới ở N+1 chưa xuất hiện trong session cũ;
refresh explicit thấy tool mới;
disabled/removed tool không nhận call mới;
project A và B không dùng chung snapshot/context;
```

### Draining

```text
call đang chạy giữ invocation guard;
Enabled -> Draining từ chối call mới;
call cũ hoàn tất bình thường;
remove/disable không xóa handler khi active_count > 0;
active_count về zero sau guard drop;
handler chạy ngoài registry lock;
```

### Regression

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_registry_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_tool_snapshot --no-fail-fast -- --test-threads=1
cargo test --test mcp_tools_list_changed --no-fail-fast -- --test-threads=1
cargo test --test mcp_drain --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Không tạo test rỗng hoặc chỉ assert enum để thay cho runtime behavior.

## 10. Report Revision 9

Tạo:

```text
docs/mcp-tool/phase-1/revision-9-rp.md
```

Report phải tách rõ:

```text
admin authorization
registry mutation/event
registry revision
session snapshot/stale policy
tools/list_changed notification
ToolHandler dispatch
in-flight guard/draining
Phase 1 stdio regression
passed/failed/ignored/blocked
working-tree/HEAD evidence
remote exact-SHA CI hoặc NOT RUN
```

Không claim Phase 2 PASS nếu bất kỳ mục nào sau đây còn `NOT IMPLEMENTED`:

```text
runtime mutation boundary
tools/list_changed delivery
in-flight draining guard
admin authorization test
```

## 11. Acceptance R9

R9 được đánh dấu **PASS local** chỉ khi:

```text
production MCP server dùng registry lifetime đúng;
tools/call dispatch qua ToolHandler;
trusted admin mutation không đi qua agent tools;
mutation event có revision/list_changed semantics rõ;
notifications/tools/list_changed được delivery/test;
snapshot policy được code/test;
Draining bảo vệ in-flight request;
Phase 1 skill isolation/checksum/revision regression vẫn PASS;
full local validation đã chạy và report ghi đúng ignored/blocked;
```

Nếu chỉ hoàn tất một phần, report phải dùng:

```text
MCP Phase 2 / Revision 9: PARTIAL local
```

Remote exact-SHA CI chỉ ghi PASS khi đã chạy đúng commit trên remote; nếu chưa thì ghi `NOT RUN`.
