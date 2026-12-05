# ForgeRust MCP Tool — Phase 2 / Revision 14
## Hướng dẫn hoàn tất live operator transport và notification ordering

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-13-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 13

R13 đã được nghiệm thử và có evidence PASS cho phần lớn Phase 2:

```text
Live state ownership: PASS targeted
Trusted admin boundary: PASS
Snapshot stale/refresh: PASS
Concurrent drain barrier/channel: PASS
ToolHandler dispatch: PASS
Phase 1 isolation/checksum/revision: PASS
Full cargo test --all-targets: PASS
MCP Phase 2: PARTIAL
```

Chỉ còn thiếu acceptance runtime cuối:

```text
trusted operator/test transport trên cùng live stdio state;
RegistryEvent -> subscriber/session queue -> notification line;
notification ordering trước response kế tiếp qua framing path;
negative tests Draft/invalid/Agent mutation không tạo event/notification.
```

Không được claim Phase 2 PASS chỉ từ notification frame unit test.

## 2. Phạm vi R14

Bắt buộc triển khai và nghiệm thử:

1. Internal trusted operator transport/test harness.
2. Mutation trên đúng `McpServerState` đang phục vụ session.
3. Subscriber/queue delivery thật.
4. JSON-RPC notification ordering qua cùng framing/flush boundary.
5. Negative event/notification tests.
6. Full regression sau khi thêm transport harness.

Không làm trong R14:

```text
HTTP/Streamable HTTP/Agent SDK — Phase 3;
persistent admin CLI/API và full capability policy — Phase 4;
arbitrary filesystem, shell hoặc network tools;
đưa registry mutation vào agent tools/call;
viết lại skill search/load/source-loader.
```

## 3. Internal trusted operator transport

Tạo transport chỉ dành cho trusted operator/test fixture, tương đương:

```text
TrustedOperatorTransport
  -> McpServerState
  -> ToolRegistryAdmin
  -> live mutation
  -> RegistryEvent
  -> session subscriber
  -> bounded notification queue
  -> stdio framing/flush path
```

Yêu cầu:

```text
không đăng ký transport này trong agent tools/list;
không cho agent gửi actor Admin hoặc capability mutation;
không nhận project_id/root/path/loader từ untrusted request;
đối tượng operator dùng cùng state object với session;
mutation fail không đổi revision và không queue event;
không log handler/path/schema/content/secret.
```

Persistent CLI/admin endpoint vẫn deferred Phase 4. R14 cần chứng minh runtime bằng internal trusted fixture/path, không cần expose API vận hành cho agent.

## 4. Live mutation ordering test

Test phải chạy trên state/session thật và đi qua framing/flush implementation dùng bởi stdio. Không gọi riêng `notification_frame()` để thay cho integration test.

Trình tự bắt buộc:

```text
1. Tạo một `McpServerState` duy nhất.
2. Tạo một session bound vào state đó.
3. Initialize bằng client `listChanged=true`.
4. Trusted operator gọi mutation public-list, ví dụ Enabled -> Disabled.
5. Cùng live registry tạo `RegistryEvent`.
6. Subscriber của session nhận event.
7. Session queue chứa `notifications/tools/list_changed`.
8. Gửi request JSON-RPC kế tiếp qua test stdio framing.
9. Flush queue theo production contract.
10. Parse toàn bộ stdout/message stream.
```

Assertions bắt buộc:

```text
notification có jsonrpc=2.0;
method = notifications/tools/list_changed;
notification không có id;
response kế tiếp có jsonrpc=2.0 và id chính xác;
notification là message riêng, không nằm trong result/error;
stdout không có debug text, skill content hoặc secret;
mutation tác động đúng live state;
```

Nếu framing là newline-delimited, parse từng dòng như binary integration test. Nếu framing abstraction khác, dùng parser production tương ứng. Test không được tự tạo output giả ngoài transport path.

## 5. Notification policy và negative tests

Phải chứng minh event/notification policy:

```text
Enabled -> Disabled/Removed: list_changed=true và có notification;
Draft register: list_changed=false, không notification;
invalid transition: không revision change, không event, không notification;
Agent actor mutation: unauthorized, không revision change, không event, không notification;
client listChanged=false: không panic, không gửi notification cho client đó;
queue bounded: không enqueue vô hạn.
```

Test phải kiểm tra cả registry revision và số lượng event/notification, không chỉ error code.

Không dùng agent `tools/call` để tạo mutation. Việc agent bị từ chối phải được test độc lập với trusted operator fixture.

## 6. Session/snapshot interaction

Sau live mutation:

```text
session snapshot cũ vẫn deterministic theo explicit refresh policy;
notification báo client cần refresh;
tools/list trước refresh giữ contract đã chọn;
refresh cập nhật snapshot từ live registry;
project_id và ToolPolicy không đổi;
tools/call trước/sau refresh trả đúng stale/status error.
```

R14 không được làm mất các guard đã PASS ở R13:

```text
project A/B isolation;
global/project source boundary;
checksum/revision evidence;
Draining và active invocation guard;
ToolHandler dispatch.
```

## 7. Tests cần tạo hoặc mở rộng

Dùng target phù hợp layout crate, tối thiểu coverage tương đương:

```text
tests/mcp_live_registry.rs
tests/mcp_tools_list_changed.rs
tests/mcp_stdio.rs
```

Tên test gợi ý:

```text
trusted_live_mutation_reaches_stdio_notification_queue
notification_is_before_next_response_in_message_stream
draft_mutation_has_no_list_changed_notification
invalid_mutation_has_no_event_or_notification
agent_mutation_is_rejected_without_registry_change
client_without_list_changed_does_not_receive_notification
```

Các test phải exercise runtime-like state ownership, subscriber and framing path; không chỉ kiểm tra enum hoặc JSON builder.

## 8. Validation bắt buộc

Sau khi code và test xong, chạy lại tất cả:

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

Report phải ghi output thực tế:

```text
passed
failed
ignored
blocked
warnings
```

Không dùng full-suite PASS của R13 thay cho việc chạy lại sau R14 changes. Nếu transport test fail hoặc chưa được chạy, Phase 2 không được báo PASS.

## 9. Report Revision 14

Sau khi implementation và validation hoàn tất, tạo:

```text
docs/mcp-tool/phase-1/revision-14-rp.md
```

Report phải tách rõ:

```text
trusted operator transport
live McpServerState ownership
RegistryEvent subscriber
session notification queue
stdio framing/flush ordering
negative mutation/event tests
snapshot interaction
concurrent drain regression
Phase 1 regression
full all-target validation
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy các dòng PASS cũ nếu command chưa chạy lại sau implementation R14.

## 10. Acceptance R14

Chỉ được báo:

```text
MCP Phase 2: PASS local
```

khi tất cả điều kiện đồng thời đạt:

```text
trusted operator mutate đúng live McpServerState;
RegistryEvent được subscriber thật nhận;
notification được queue và flush qua stdio framing path;
message stream parse được notification hợp lệ;
notification ordering trước response kế tiếp được chứng minh;
Draft/invalid/Agent mutation không tạo event/notification;
client listChanged=false không panic;
snapshot/stale/refresh behavior vẫn PASS;
concurrent drain vẫn PASS;
Phase 1 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu một điều kiện, kết luận bắt buộc là:

```text
MCP Phase 2 / Revision 14: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
