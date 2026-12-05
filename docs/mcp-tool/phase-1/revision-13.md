# ForgeRust MCP Tool — Phase 2 / Revision 13
## Hướng dẫn hoàn tất operator transport và concurrent drain harness

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-12-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 12

R12 đã được nghiệm thử đầy đủ phần đã triển khai:

```text
MCP library tests: PASS
MCP stdio tests: PASS
Full cargo test --all-targets: PASS
Phase 1 isolation/checksum/revision regression: PASS
Snapshot stale enforcement: PASS
MCP Phase 2: PARTIAL
```

Không được claim Phase 2 PASS vì hai acceptance runtime vẫn chưa có evidence:

```text
operator/test transport mutation trên live McpServerState và notification ordering qua stdout;
concurrent in-flight drain bằng barrier/channel.
```

R13 chỉ tập trung hoàn tất hai gap này và chạy lại regression sau khi thêm code/test.

## 2. Phạm vi R13

Bắt buộc triển khai:

1. Trusted operator/test transport nội bộ, không phải agent tool.
2. Live registry mutation trên cùng `McpServerState` và session đang phục vụ.
3. Parse sequence notification → response qua transport boundary thật.
4. Concurrent drain harness dùng Barrier/Notify/channel.
5. Lifecycle fixture publish/enable/disable tối thiểu.
6. Targeted và full validation sau toàn bộ thay đổi.

Không làm trong R13:

```text
HTTP/Streamable HTTP/Agent SDK — Phase 3;
persistent admin CLI/API và capability policy đầy đủ — Phase 4;
arbitrary filesystem, shell hoặc network tools;
đưa mutation vào MCP agent tools/call;
viết lại skill search/load/source-loader.
```

## 3. Operator/test transport boundary

Tạo boundary test-only hoặc internal tương đương:

```text
TrustedOperatorFixture
  -> McpServerState::admin
  -> live ToolRegistry mutation
  -> RegistryEvent subscriber
  -> Session notification queue
  -> stdio/JSON-RPC framing path
```

Yêu cầu bảo mật:

```text
actor phải là Admin/trusted fixture;
Agent actor bị từ chối trước khi mutate;
không thêm method registry mutation vào tools/list;
không thêm mutation vào tools/call;
không nhận project_id/root/path/loader từ agent;
không log handler/path/schema/content/secret.
```

Persistent CLI/admin API có thể tiếp tục deferred Phase 4, nhưng test phải dùng đúng live state object mà session đang tham chiếu. Không tạo registry riêng để giả lập event.

## 4. Notification ordering production-like test

Test phải exercise transport path thật, không chỉ gọi `notification_frame()` hoặc queue API trực tiếp.

Trình tự bắt buộc:

```text
1. Tạo một McpServerState duy nhất.
2. Tạo session bound vào state đó.
3. Initialize session với listChanged=true.
4. Trusted operator mutate live registry, ví dụ Enabled -> Disabled.
5. RegistryEvent được subscriber nhận.
6. Session queue nhận list_changed notification.
7. Gửi request JSON-RPC kế tiếp qua harness transport.
8. Parse toàn bộ message output theo frame/line như production.
9. Xác nhận notification hợp lệ và response hợp lệ.
```

Notification phải đúng:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Assertions:

```text
notification có jsonrpc=2.0;
notification có method đúng;
notification không có id;
response kế tiếp có id đúng request;
notification không bị nhét vào result/error;
stdout không có debug text hoặc skill content;
Draft register/invalid mutation không tạo notification;
client listChanged=false không panic và không nhận notification;
```

Nếu stdin production không hỗ trợ admin mutation, dùng internal test transport có cùng framing/flush implementation và ghi rõ đó là test-only trusted path. Không mở admin path cho untrusted MCP client.

## 5. Live lifecycle fixture

Fixture phải chứng minh mutation tác động registry đang phục vụ session:

```text
bootstrap Enabled tool ở revision N;
Admin begin_drain/disable hoặc lifecycle mutation hợp lệ;
revision lên N+1 đúng một lần;
RegistryEvent có old/new revision và status;
notification được queue nếu public list visibility đổi;
tools/list trước refresh vẫn theo snapshot policy;
refresh thấy status mới;
tools/call mới bị từ chối theo status/stale contract.
```

Test authorization:

```text
Agent -> ToolNotAllowed/unauthorized;
revision không đổi;
không event;
không notification.
```

Test invalid transition:

```text
mutation reject;
revision không đổi;
không event;
không notification.
```

## 6. Concurrent in-flight drain harness

Viết test concurrency thực sự bằng `tokio::sync::Barrier`, `Notify`, `oneshot` hoặc channel. Không dùng sleep timing làm đồng bộ chính.

Flow bắt buộc:

```text
1. Tạo live registry với tool Enabled.
2. Task A lookup/acquire invocation guard.
3. Task A báo đã vào handler qua channel rồi chờ release signal.
4. Assert active_count = 1.
5. Admin gọi begin_drain trên cùng registry.
6. Task B thử invocation mới.
7. Assert task B nhận tool_draining.
8. Assert task A vẫn chạy, handler chưa bị remove.
9. Release task A.
10. Await task A hoàn tất.
11. Assert guard drop đưa active_count = 0.
12. Disable/remove chỉ thành công sau active_count = 0.
```

Implementation assertions:

```text
registry lock không giữ khi handler chờ/chạy;
guard drop giảm active count khi success/error/cancel;
Draining chặn call mới;
active call được hoàn tất;
remove/disable trước zero bị ToolRegistryConflict;
remove/disable sau zero theo lifecycle policy thành công;
không có race hoặc flaky sleep-based assertion.
```

Nếu handler fixture cần callback, callback phải chỉ dùng để block/release trong test; không mở capability filesystem/network/shell.

## 7. Tests cần tạo hoặc mở rộng

Dùng target phù hợp layout crate, tối thiểu phải có coverage tương đương:

```text
tests/mcp_live_registry.rs
tests/mcp_tools_list_changed.rs
tests/mcp_drain.rs
```

Các test phải là production-like behavior, không chỉ enum/unit assertions:

```text
live_operator_mutation_reaches_session
stdio_notification_precedes_next_response
unauthorized_operator_does_not_mutate
invalid_mutation_has_no_event
concurrent_drain_rejects_new_call_and_releases_old_call
remove_waits_for_active_invocation
```

## 8. Validation bắt buộc

Sau khi thêm implementation và tests, chạy lại toàn bộ:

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

Phải ghi output thực tế:

```text
passed
failed
ignored
blocked
warnings
```

Nếu một test runtime mới fail hoặc chưa tồn tại, không claim Phase 2 PASS. Nếu full suite fail sau khi thêm harness, trạng thái phải là PARTIAL/FAIL tùy nguyên nhân.

## 9. Report Revision 13

Sau khi code và test xong, tạo:

```text
docs/mcp-tool/phase-1/revision-13-rp.md
```

Report phải tách rõ:

```text
trusted operator/test transport
live McpServerState mutation
RegistryEvent subscriber
stdio notification ordering
snapshot/stale regression
concurrent in-flight drain
admin authorization
Phase 1 regression
full all-target validation
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không dùng full suite PASS của R12 làm evidence thay cho việc chạy lại sau R13.

## 10. Acceptance R13

Chỉ được báo:

```text
MCP Phase 2: PASS local
```

khi đồng thời đạt:

```text
live operator fixture mutate đúng McpServerState;
RegistryEvent đi tới session subscriber thật;
notification được serialize/flush/parse qua transport boundary;
notification ordering trước response kế tiếp được chứng minh;
Agent không có mutation capability;
concurrent drain harness PASS;
call mới bị từ chối khi Draining;
call cũ hoàn tất và guard drop về zero;
remove/disable được bảo vệ khi active_count > 0;
Phase 1 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu bất kỳ điều kiện nào, kết luận bắt buộc là:

```text
MCP Phase 2 / Revision 13: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
