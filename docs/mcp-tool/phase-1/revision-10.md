# ForgeRust MCP Tool — Phase 2 / Revision 10
## Hướng dẫn hoàn tất runtime wiring, notification delivery và production drain

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-9-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 9

Revision 9 đã được nghiệm thử cho phần đã triển khai và kết quả chính xác là:

```text
Registry/admin model: PASS
Registry event semantics: PASS
Invocation guard unit behavior: PASS
Phase 1 regression: PASS
MCP Phase 2: PARTIAL
```

Không được đổi trạng thái thành PASS vì bốn phần runtime còn thiếu:

```text
registry state chưa được sở hữu bởi live server state;
registry event chưa đi qua subscriber/stdio notification queue;
snapshot refresh/stale policy chưa được code;
concurrent production drain chưa được test.
```

R10 là coding revision để hoàn tất bốn phần này. Không chỉ viết report hoặc thêm test rỗng.

## 2. Phạm vi R10

R10 phải triển khai và nghiệm thử:

1. `McpServerState` sở hữu registry trong suốt server lifetime.
2. Trusted admin mutation tác động đúng registry live.
3. Registry event được chuyển tới session notification queue.
4. `notifications/tools/list_changed` được flush hợp lệ trên stdio.
5. Snapshot policy rõ ràng, có refresh explicit/internal và stale handling.
6. Concurrent drain harness chứng minh call đang chạy được hoàn tất, call mới bị từ chối.
7. `tools/call` vẫn dispatch qua `ToolHandler`, không quay lại hard-code theo tên.

Không làm trong R10:

```text
HTTP/Streamable HTTP/Agent SDK — MCP Phase 3;
persistent admin API và capability policy đầy đủ — MCP Phase 4;
arbitrary filesystem, shell hoặc network tools;
viết lại skill search/load/source-loader;
đưa admin mutation thành agent MCP tool.
```

## 3. Server state và ownership

Thay mô hình tạo registry riêng trong `Session` bằng state rõ ownership:

```rust
pub struct McpServerState {
    pub registry: ToolRegistry,
    pub admin: ToolRegistryAdmin,
    pub sessions: ...,
}

pub struct Session {
    project_id: Option<u64>,
    policy: ToolPolicy,
    snapshot: ToolSnapshot,
    discovered: HashMap<u64, DiscoveryEvidence>,
    notifications: VecDeque<Value>,
    client_list_changed: bool,
}
```

Yêu cầu:

```text
một stdio process có một McpServerState;
registry được bootstrap một lần khi server khởi tạo;
request không tạo registry mới;
admin mutation và tools/list/tools/call nhìn cùng registry live;
không dùng process-global mutable singleton;
project_id của session không bị mutation thay đổi;
Phase 3 vẫn có thể thay transport mà không đổi registry domain.
```

Nếu chưa cần nhiều session ở stdio, vẫn phải tách `McpServerState` khỏi `Session` để chứng minh ownership đúng. Không dùng `Session::new()` để bootstrap một registry mới cho từng session/request.

## 4. Live admin mutation path

Giữ admin ngoài MCP agent tool surface. Tạo một đường gọi nội bộ đáng tin cậy:

```text
trusted operator fixture
  -> McpServerState.admin
  -> ToolRegistry mutation
  -> RegistryChange
  -> RegistryEvent
  -> subscribed sessions
```

Mọi mutation phải:

```text
kiểm tra actor trước khi đổi state;
revision tăng đúng một lần;
mutation fail không đổi registry;
mutation fail không phát event;
không expose handler/path/schema secret;
phát event cho registry live đang phục vụ session.
```

Không bắt buộc thêm CLI admin ở R10. Nếu chưa có CLI, ghi rõ persistent CLI/admin API deferred Phase 4; không tạo command giả.

## 5. Event subscriber và notification queue

Bổ sung subscriber hoặc channel nội bộ. Mỗi session phải nhận event nếu event làm thay đổi danh sách tool mà policy của session có thể thấy.

Event tối thiểu:

```rust
pub struct RegistryEvent {
    pub old_revision: u64,
    pub new_revision: u64,
    pub name: String,
    pub version: String,
    pub list_changed: bool,
}
```

Queue chỉ chứa protocol notification an toàn:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Bắt buộc:

```text
notification không có id;
notification không chứa registry revision nội bộ nếu contract không yêu cầu;
notification không chứa handler, path, SQL, skill content hoặc secret;
Draft register không queue notification;
invalid mutation không queue notification;
list visibility mutation queue đúng một notification;
client listChanged=false không panic và không nhận notification;
queue bounded, không cho mutation làm tràn bộ nhớ vô hạn.
```

### Stdio flush contract

Chọn và code một contract deterministic:

```text
sau mỗi request xử lý mutation nội bộ, flush notification trước response kế tiếp;
hoặc drain notification queue qua một API test/transport boundary rõ ràng.
```

Với stdio request/response hiện tại, không ghi notification lẫn vào JSON response. Mỗi dòng stdout phải là một JSON-RPC message độc lập. Nếu notification được gửi trước response kế tiếp, integration harness phải parse được cả response và notification theo thứ tự protocol hợp lệ.

## 6. Snapshot policy và stale behavior

Dùng policy B của R9:

```text
initialize -> session snapshot ở revision N;
registry mutation -> live revision N+1;
session nhận tools/list_changed;
tools/list vẫn trả snapshot cũ cho tới refresh;
refresh explicit/internal -> snapshot mới;
```

Thêm API nội bộ tương đương:

```rust
impl Session {
    fn refresh_snapshot(&mut self, registry: &ToolRegistry);
}
```

API refresh phải giữ nguyên:

```text
project_id;
ToolPolicy;
discovered evidence không tự biến thành authorization;
FileService/global loader boundary.
```

`tools/call` phải xử lý nhất quán:

```text
tool không có trong snapshot -> tool_not_allowed hoặc tool_not_found;
status hiện tại Draining -> tool_draining;
Disabled/Removed -> typed stable MCP error;
capability thiếu -> tool_not_allowed;
snapshot stale -> typed internal error nếu policy yêu cầu;
```

Không để session tự thấy tool mới chỉ vì registry đã đổi nếu chưa refresh. Test phải chứng minh cả trước và sau refresh.

## 7. Production concurrent drain

Dùng test harness thực sự với barrier/channel hoặc equivalent:

```text
1. bootstrap tool Enabled;
2. bắt đầu call làm handler chờ barrier;
3. xác nhận active_count = 1;
4. admin gọi begin_drain;
5. call thứ hai bị từ chối với tool_draining;
6. call thứ nhất được release và hoàn tất;
7. guard drop đưa active_count về 0;
8. disable/remove chỉ thành công sau khi active_count = 0;
9. handler/definition không bị xóa khi call thứ nhất còn chạy.
```

Yêu cầu lock:

```text
registry lock chỉ dùng lookup/status/acquire guard;
shared skill handler chạy ngoài mutable registry lock;
guard drop giảm counter kể cả khi handler trả lỗi;
không timeout giả nếu timeout chưa có contract;
cancellation không làm active counter bị kẹt.
```

Test production có thể dùng một handler fixture nội bộ an toàn; không cần gọi database thật để chứng minh lock/drain semantics. Nhưng phải là concurrency test, không chỉ gọi các method tuần tự.

## 8. `ToolHandler` dispatch regression

`tools/call` phải làm theo flow:

```text
lookup name trong live registry;
kiểm tra snapshot/policy/status;
acquire invocation guard;
match definition.handler;
gọi shared skill workflow;
release guard.
```

Xóa các danh sách tên hard-code được dùng như nguồn sự thật thứ hai:

```rust
if !matches!(name, "skills_discover" | ...)
```

Tên chỉ dùng để lookup. `ToolHandler` quyết định flow. Bootstrap phải bảo đảm static definition hợp lệ; handler không được do agent cung cấp qua request.

## 9. Tests bắt buộc

Tạo hoặc mở rộng các integration targets tương đương:

```text
tests/mcp_live_registry.rs
tests/mcp_tools_list_changed.rs
tests/mcp_tool_snapshot.rs
tests/mcp_drain.rs
```

### Live registry

```text
server tạo một registry duy nhất;
admin mutation nhìn thấy bởi live tools/list sau refresh;
request không tạo registry mới;
agent không gọi được admin path;
invalid mutation không đổi revision.
```

### Notification

```text
Enable/Disable/Remove visibility mutation tạo notification;
Draft register không tạo notification;
notification JSON-RPC không có id;
notification flush không làm hỏng response ordering;
client không hỗ trợ listChanged không panic;
notification bounded và không lộ nội bộ.
```

### Snapshot

```text
snapshot ở revision N không tự thấy tool tại N+1;
list_changed được nhận;
refresh thấy tool mới;
project context/policy vẫn giữ nguyên;
call trước refresh bị xử lý theo stale policy;
call sau refresh dùng definition live phù hợp.
```

### Drain

```text
concurrent in-flight call hoàn tất;
call mới sau Draining bị từ chối;
active_count về zero khi guard drop;
disable/remove trước zero bị chặn;
disable/remove sau zero thành công;
handler chạy ngoài registry lock.
```

## 10. Validation commands

Chạy các lệnh sau và ghi output trung thực vào report:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_live_registry --no-fail-fast -- --test-threads=1
cargo test --test mcp_tools_list_changed --no-fail-fast -- --test-threads=1
cargo test --test mcp_tool_snapshot --no-fail-fast -- --test-threads=1
cargo test --test mcp_drain --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu target nào chưa tồn tại, phải tạo test production tương ứng hoặc report rõ blocker. Không đánh dấu PASS bằng test unit thay thế cho test runtime bắt buộc.

## 11. Report Revision 10

Sau khi code và test xong, tạo:

```text
docs/mcp-tool/phase-1/revision-10-rp.md
```

Report phải có:

```text
live server state ownership
trusted admin path
registry revision/event
notification queue và flush order
snapshot refresh/stale policy
ToolHandler dispatch
concurrent in-flight drain
Phase 1 isolation/checksum/revision regression
passed/failed/ignored/blocked
working-tree/HEAD evidence
remote exact-SHA CI hoặc NOT RUN
```

Không claim Phase 2 PASS nếu còn một mục `NOT IMPLEMENTED` trong các mục sau:

```text
live registry wiring
notification delivery
snapshot refresh/stale policy
concurrent drain
admin authorization
```

## 12. Acceptance R10

MCP Phase 2 / R10 chỉ được kết luận:

```text
PASS local
```

khi tất cả điều kiện sau đều đạt:

```text
registry được bootstrap một lần và tồn tại suốt server lifetime;
tools/call dùng ToolHandler từ registry;
trusted admin mutation tác động live state;
mutation event đi tới session subscriber;
notifications/tools/list_changed được flush/test như JSON-RPC thật;
snapshot cũ/mới và refresh policy được test;
Draining bảo vệ call đang chạy bằng concurrent harness;
agent không có admin mutation capability;
Phase 1 production regression PASS;
full local validation PASS;
```

Nếu còn thiếu bất kỳ mục nào, dùng đúng:

```text
MCP Phase 2 / Revision 10: PARTIAL local
```

Remote exact-SHA CI chỉ ghi PASS khi đã chạy trên đúng commit remote. Nếu chưa chạy, ghi `NOT RUN`. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
