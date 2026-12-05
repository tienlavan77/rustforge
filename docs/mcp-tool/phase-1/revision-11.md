# ForgeRust MCP Tool — Phase 2 / Revision 11
## Hướng dẫn hoàn tất live notification, stale enforcement và concurrent drain

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-10-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 10

R10 đã được nghiệm thử đúng phần đã code:

```text
Targeted MCP tests: PASS
Phase 1 skill/isolation targeted regression: PASS
Server-state ownership: PASS code/unit
ToolHandler live lookup: PASS targeted
MCP Phase 2: PARTIAL
```

Không được ghi Phase 2 PASS vì còn các gap đã xác nhận:

```text
live RegistryEvent -> session subscriber chưa hoàn tất;
notification chưa được flush thực tế trên stdio;
ToolSnapshotStale chưa được enforce;
admin operator fixture chưa mutation live state qua runtime;
concurrent production drain harness chưa có;
full cargo test --all-targets chưa chạy lại sau state refactor.
```

R11 là coding và verification revision, không phải chỉ là closeout report.

## 2. Phạm vi R11

Phải triển khai:

1. Live registry event subscription tới session.
2. Stdio notification ordering và flush contract.
3. Snapshot stale detection/refresh policy.
4. Trusted operator mutation harness tác động live server state.
5. Concurrent in-flight drain test bằng barrier/channel.
6. Full local regression sau toàn bộ thay đổi.

Không làm:

```text
HTTP/Streamable HTTP/Agent SDK — Phase 3;
persistent admin CLI/API và full capability policy — Phase 4;
arbitrary filesystem, shell hoặc network tools;
viết lại skill domain/source-loader;
đưa mutation thành tools/call của agent.
```

## 3. Live registry event subscription

`McpServerState` phải là nguồn registry duy nhất trong lifetime process. Khi trusted operator mutation gọi state facade:

```text
admin authorization
  -> live ToolRegistry mutation
  -> RegistryChange
  -> RegistryEvent
  -> subscriber/session queue
```

Yêu cầu:

```text
mutation hợp lệ tăng revision đúng một lần;
mutation bị reject không đổi revision và không phát event;
chỉ event list_changed=true mới tạo protocol notification;
notification chỉ tới session có policy nhìn thấy visibility change;
agent session không thể gọi admin facade;
project_id và ToolPolicy của session không bị event thay đổi.
```

Nếu stdio chỉ có một session, vẫn phải test đường event qua state/subscriber thật, không gọi queue trực tiếp để giả lập kết quả.

## 4. Stdio notification contract

Triển khai notification hợp lệ:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Contract transport phải rõ và test được:

```text
notification không có id;
mỗi stdout line là một JSON-RPC message độc lập;
notification không bị nhét vào result/error response;
notification được flush trước response kế tiếp sau mutation;
không có notification cho Draft register hoặc invalid mutation;
client listChanged=false không panic và không nhận notification;
queue bounded và không lộ handler/path/schema/content/secret.
```

Vì giao thức stdio hiện tại nhận request từ stdin, cần thêm một operator/test harness đáng tin cậy để mutation live state trong cùng process hoặc expose một internal test transport. Không đưa operator mutation vào agent `tools/call`.

Test phải parse toàn bộ stdout thành sequence message và xác nhận thứ tự:

```text
mutation event
-> notifications/tools/list_changed
-> response request tiếp theo
```

Nếu implementation chọn flush notification ngay sau một internal mutation, ghi rõ framing/order trong report và test theo đúng contract đó.

## 5. Snapshot stale policy

Chọn và thực hiện policy deterministic:

```text
session snapshot ở revision N;
registry mutation lên revision N+1;
session nhận list_changed nhưng snapshot chưa đổi;
tools/list trả snapshot cũ trước refresh;
refresh explicit/internal cập nhật snapshot;
```

Thêm typed error tương đương:

```rust
ToolRegistryError::ToolSnapshotStale
```

hoặc error type/module tương đương nếu codebase đã có abstraction riêng.

`tools/call` phải kiểm tra theo thứ tự:

```text
1. tool có trong session snapshot không;
2. snapshot có stale theo policy không;
3. tool status live có nhận call mới không;
4. capability/policy có cho phép không;
5. acquire invocation guard;
6. dispatch bằng ToolHandler ngoài registry lock.
```

Policy lỗi phải ổn định, không lộ lock hoặc internal details:

```text
snapshot stale -> tool_snapshot_stale hoặc typed stable equivalent;
Draining -> tool_draining;
Disabled/Removed -> tool_disabled/tool_not_found;
không trong snapshot -> tool_not_allowed/tool_not_found.
```

Test bắt buộc chứng minh:

```text
revision N snapshot không tự thấy tool mới ở N+1;
list_changed không tự làm thay đổi snapshot nếu chọn explicit refresh;
refresh giữ nguyên project_id và policy;
call trước refresh trả stale/allowed result đúng policy;
call sau refresh dùng snapshot mới.
```

## 6. Trusted operator live mutation harness

Không cần persistent CLI ở R11, nhưng phải có fixture/service test gọi đúng live state:

```text
trusted operator fixture
  -> McpServerState admin facade
  -> mutate registry đang phục vụ session
  -> event subscriber
  -> queue/notification
  -> tools/list + refresh assertion
```

Test tối thiểu:

```text
agent actor mutation bị reject;
trusted actor publish/enable/disable được;
registry revision thay đổi đúng một lần;
notification chỉ phát khi public list visibility đổi;
tools/list cũ giữ snapshot trước refresh;
refresh thấy trạng thái mới;
project context không đổi.
```

Không được chỉ instantiate một registry mới trong test rồi gọi method; test phải dùng cùng state object mà session đang tham chiếu.

## 7. Concurrent in-flight drain harness

Tạo test thực sự chạy concurrency bằng `tokio::sync::Barrier`, `Notify`, channel hoặc equivalent:

```text
1. ToolDefinition ở Enabled;
2. request A acquire invocation guard và chờ barrier;
3. assert active_count = 1;
4. trusted admin gọi begin_drain trên cùng live registry;
5. request B gọi cùng tool và nhận tool_draining;
6. release barrier cho request A;
7. request A hoàn tất;
8. guard drop đưa active_count về 0;
9. disable/remove thành công sau đó;
10. assertion handler không bị gỡ trong lúc request A chạy.
```

Yêu cầu implementation:

```text
registry lock không giữ trong lúc handler chạy;
guard drop giảm count kể cả khi handler trả lỗi/cancel;
Draining chặn invocation mới;
active_count > 0 chặn disable/remove theo policy;
không dùng sleep timing làm synchronization chính;
```

Đây phải là concurrent test, không thay bằng chuỗi gọi tuần tự các registry method.

## 8. Regression và validation bắt buộc

Sau khi code xong phải chạy lại từ đầu, đặc biệt là full suite sau state refactor:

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

Phải ghi rõ:

```text
passed
failed
ignored
blocked
warnings
```

Hai test môi trường có thể ignored chỉ được ghi ignored nếu output thực tế xác nhận như vậy; không biến ignored thành PASS.

Nếu bất kỳ lệnh bắt buộc nào fail, không claim Phase 2 PASS.

## 9. Report Revision 11

Sau khi implementation và validation hoàn tất, tạo:

```text
docs/mcp-tool/phase-1/revision-11-rp.md
```

Report phải tách riêng:

```text
live state ownership
admin authorization và operator harness
RegistryEvent subscription
notification queue và stdio ordering
snapshot stale/refresh policy
ToolHandler dispatch
concurrent in-flight drain
Phase 1 isolation/checksum/revision regression
full-suite result
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy nguyên các dòng “PASS” từ R10 nếu R11 chưa chạy lại sau thay đổi.

## 10. Acceptance R11

Chỉ kết luận:

```text
MCP Phase 2: PASS local
```

khi tất cả điều kiện sau đồng thời đạt:

```text
live registry duy nhất trong server lifetime;
trusted mutation tác động đúng live state;
RegistryEvent đi qua subscriber thật;
notifications/tools/list_changed được parse/test trên stdio;
snapshot stale và refresh policy được enforce;
concurrent drain test PASS;
ToolHandler dispatch không hard-code name list;
agent không có mutation capability;
Phase 1 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu một điều kiện, kết luận bắt buộc là:

```text
MCP Phase 2 / Revision 11: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
