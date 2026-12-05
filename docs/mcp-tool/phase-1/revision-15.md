# ForgeRust MCP Tool — Phase 2 / Revision 15
## Hướng dẫn hoàn tất test-only operator subprocess channel

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-14-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 14

R14 đã được nghiệm thử đầy đủ phần internal production-like path:

```text
Trusted operator live state: PASS
RegistryEvent -> session queue: PASS
JSON-RPC notification framing: PASS
Notification ordering: PASS internal helper/state fixture
Agent/invalid mutation negative tests: PASS
Client listChanged=false: PASS
Snapshot stale/refresh: PASS
Concurrent drain: PASS
Phase 1 regression: PASS
Full all-targets: PASS
MCP Phase 2: PARTIAL
```

R14 chưa đạt PASS đầy đủ vì chưa có subprocess stdio thật cho trusted operator channel. Internal helper test chưa chứng minh rằng binary process, stdout framing và operator mutation trong cùng process hoạt động cùng nhau.

R15 chỉ cần đóng gap này. Persistent admin CLI/API vẫn deferred Phase 4 và không cần expose mutation cho agent.

## 2. Phạm vi R15

Bắt buộc triển khai/test:

1. Test-only hoặc internal trusted operator channel trong subprocess MCP thật.
2. Channel phải tách khỏi untrusted agent `tools/call` method surface.
3. Operator mutation phải tác động đúng live `McpServerState` của subprocess.
4. Parse stdout message sequence gồm notification và response.
5. Chạy lại targeted và full regression sau channel test.

Không làm trong R15:

```text
persistent production admin CLI/API — Phase 4;
HTTP/Streamable HTTP/Agent SDK — Phase 3;
đưa admin mutation vào agent tools/list hoặc tools/call;
arbitrary filesystem, shell hoặc network tools;
viết lại skill search/load/source-loader.
```

## 3. Thiết kế trusted subprocess channel

Có thể chọn một trong các cơ chế test-only sau:

```text
một control channel riêng ngoài stdin MCP, ví dụ Unix domain socket/pipe được tạo bởi test harness;
hoặc operator control fd/side-channel chỉ bật trong test configuration;
hoặc internal test binary mode được xác định rõ bằng environment/feature flag không bao giờ expose trong agent protocol.
```

Khuyến nghị dùng side-channel riêng để giữ stdin/stdout MCP contract nguyên vẹn:

```text
MCP client stdin -> JSON-RPC agent requests
MCP server stdout -> JSON-RPC responses/notifications
Trusted test operator side-channel -> live McpServerState admin mutation
```

Yêu cầu bắt buộc:

```text
side-channel không được parse như MCP tools/call;
side-channel không xuất hiện trong tools/list;
agent không thể gửi Admin actor qua stdin MCP;
side-channel chỉ được tạo trong test/internal mode;
operator authorization được kiểm tra trước mutation;
không nhận project_id/root/path/loader từ untrusted MCP request;
không log handler/path/schema/content/secret.
```

Nếu repository chưa có cách bật test-only mode, tạo abstraction để integration test gọi trusted control port/socket được cấp riêng khi spawn binary. Không biến đây thành production public endpoint.

## 4. Subprocess acceptance sequence

Integration test phải spawn binary MCP thật, tương tự `tests/mcp_stdio.rs`, và giữ process sống đủ lâu để thực hiện operator mutation.

Trình tự tối thiểu:

```text
1. Tạo fixture database/project/global root cần cho MCP process.
2. Spawn binary với project context cố định.
3. Gửi initialize qua stdin MCP.
4. Xác nhận initialize quảng bá listChanged=true.
5. Gửi tools/list và ghi snapshot/list baseline.
6. Gọi trusted operator side-channel để disable một tool trên live state.
7. Đọc stdout theo JSON-RPC frame/line parser.
8. Xác nhận có notification:
   {"jsonrpc":"2.0","method":"notifications/tools/list_changed"}
9. Gửi request JSON-RPC kế tiếp, ví dụ tools/list hoặc ping.
10. Xác nhận response có id đúng và message ordering hợp lệ.
11. Xác nhận tools/list/call phản ánh snapshot/stale policy đã chọn.
12. Đóng operator channel và kết thúc subprocess sạch sẽ.
```

Nếu notification được flush trước response kế tiếp theo contract, assertion phải chứng minh thứ tự message thật từ stdout. Không gọi helper nội bộ trực tiếp để thay thế subprocess evidence.

## 5. Security tests cho subprocess channel

Bắt buộc test:

```text
agent stdin không thể gọi operator mutation bằng method MCP giả;
unknown/admin method từ untrusted stdin bị từ chối;
agent không thể truyền actor=Admin;
agent không thể override project_id/root/path/loader;
operator channel không được công bố trong tools/list;
operator unauthorized request không đổi revision/event/notification;
notification không lộ internal path, handler, SQL, skill content hoặc secret;
side-channel đóng/lỗi không làm MCP stdout protocol hỏng.
```

Test phải phân biệt rõ:

```text
trusted test side-channel = control plane;
MCP stdin/tools/call = agent data plane.
```

Không dùng test bypass để gọi mutation rồi ghi nhận như agent-facing behavior.

## 6. Runtime state và lifecycle assertions

Subprocess test phải chứng minh state là live và dùng chung:

```text
operator mutation revision tăng đúng một lần;
RegistryEvent được publish từ live registry;
session nhận notification;
tools/list trước refresh giữ snapshot policy;
refresh/stale behavior đúng contract;
Draining/Disabled status được áp dụng cho call mới;
project context không đổi;
Phase 1 global/project/checksum/revision guards vẫn hoạt động.
```

Có thể chỉ disable một static tool cho test. Không cần persistent registration lifecycle ở R15 nếu register/publish admin API vẫn deferred Phase 4, nhưng operator channel phải exercise mutation thật trên live server.

## 7. Tests cần tạo hoặc mở rộng

Mở rộng `tests/mcp_stdio.rs` hoặc tạo target tương đương:

```text
tests/mcp_operator_stdio.rs
```

Coverage tối thiểu:

```text
real_subprocess_operator_mutation_emits_list_changed
notification_precedes_next_real_json_rpc_response
agent_cannot_access_operator_channel
operator_mutation_uses_live_server_state
operator_channel_failure_preserves_mcp_protocol
```

Test phải spawn binary thật và parse output thật; không chỉ gọi module function hoặc framing helper.

## 8. Validation bắt buộc

Sau implementation/test, chạy lại:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_operator_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --test mcp_tools_list_changed --no-fail-fast -- --test-threads=1
cargo test --test mcp_tool_snapshot --no-fail-fast -- --test-threads=1
cargo test --test mcp_drain --no-fail-fast -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report phải ghi đúng:

```text
passed
failed
ignored
blocked
warnings
```

Nếu subprocess operator test chưa chạy, fail, flaky hoặc bị bỏ qua, không claim Phase 2 PASS.

## 9. Report Revision 15

Sau khi hoàn tất tạo:

```text
docs/mcp-tool/phase-1/revision-15-rp.md
```

Report phải tách riêng:

```text
subprocess trusted operator channel
live McpServerState mutation
stdout notification framing/order
agent data-plane isolation
snapshot/stale behavior
concurrent drain regression
Phase 1 regression
full all-target validation
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy PASS từ R14 nếu chưa chạy lại command sau R15.

## 10. Acceptance R15

Chỉ báo:

```text
MCP Phase 2: PASS local
```

khi đồng thời đạt:

```text
binary subprocess thật được spawn;
trusted operator side-channel mutate đúng live McpServerState;
MCP stdin không có quyền mutation;
RegistryEvent/queue hoạt động trong subprocess;
stdout có notification JSON-RPC hợp lệ không id;
notification ordering trước response kế tiếp được parse từ output thật;
snapshot/stale/refresh behavior PASS;
concurrent drain PASS;
Phase 1 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu điều kiện subprocess này, kết luận bắt buộc là:

```text
MCP Phase 2 / Revision 15: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
