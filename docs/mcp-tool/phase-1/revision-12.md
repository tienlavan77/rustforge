# ForgeRust MCP Tool — Phase 2 / Revision 12
## Hướng dẫn hoàn tất production harness, stale enforcement và concurrent drain

> Ngày: 2026-12-04
>
> Nguồn: `docs/mcp-tool/phase-1/revision-11-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận Revision 11

R11 đã được nghiệm thử phần đã code:

```text
cargo fmt/check: PASS
cargo check --all-targets: PASS
MCP library targeted tests: PASS
mcp_stdio targeted tests: PASS
git diff --check: PASS
MCP Phase 2: PARTIAL
```

Không được claim Phase 2 PASS vì các mục sau vẫn chưa có evidence production:

```text
live operator mutation trên cùng McpServerState của stdio session;
notification ordering integration với JSON-RPC sequence thật;
ToolSnapshotStale enforcement trong tools/call;
concurrent drain harness bằng barrier/channel;
full cargo test --all-targets sau R11 refactor.
```

R12 phải code và nghiệm thử các mục này, không chỉ cập nhật report.

## 2. Phạm vi R12

Bắt buộc hoàn tất:

1. Production-like operator fixture dùng live server state.
2. Notification subscriber/flush ordering test qua stdio boundary.
3. Stale snapshot revision enforcement và refresh semantics.
4. Concurrent in-flight drain bằng synchronization thật.
5. Full local regression sau toàn bộ thay đổi.

Không làm trong R12:

```text
HTTP/Streamable HTTP/Agent SDK — Phase 3;
persistent admin CLI/API và capability policy đầy đủ — Phase 4;
arbitrary filesystem, shell hoặc network tools;
viết lại skill search/load/source-loader;
đưa registry mutation vào agent tools/call.
```

## 3. Live operator mutation fixture

Tạo test fixture/service boundary tương đương:

```text
McpServerState::new()
  -> tạo một live ToolRegistry
  -> tạo Session trỏ tới state đó
  -> trusted operator gọi state.admin
  -> mutation trên đúng registry đang phục vụ session
  -> RegistryEvent tới subscriber/session queue
```

Không được tạo registry thứ hai trong operator test để giả lập mutation.

Test tối thiểu:

```text
Agent actor -> unauthorized error, revision không đổi;
Admin actor -> mutation hợp lệ, revision tăng đúng một lần;
invalid transition -> error, revision không đổi, không event;
visibility mutation -> event list_changed=true;
Draft register -> không notification vì chưa public;
session project_id và ToolPolicy không đổi;
```

Persistent CLI/admin endpoint vẫn có thể deferred Phase 4, nhưng internal operator fixture phải gọi live state thật.

## 4. Notification ordering qua stdio

Bổ sung integration test đọc toàn bộ stdout JSON-RPC message sequence. Test phải xác nhận:

```text
1. live operator mutation tạo RegistryEvent;
2. event được subscriber nhận;
3. session queue chứa notification;
4. notification được flush theo transport contract;
5. JSON-RPC notification có method:
   notifications/tools/list_changed
6. notification không có id;
7. response kế tiếp vẫn là JSON-RPC response hợp lệ;
8. stdout không có text/debug/content ngoài protocol.
```

Frame hợp lệ:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/tools/list_changed"
}
```

Yêu cầu test:

```text
parse message theo line/frame như production;
không gọi trực tiếp notification builder để thay cho transport test;
không dùng tools/call để cấp quyền admin;
client listChanged=false không panic và không nhận notification;
Draft/invalid mutation không tạo notification;
queue bounded, không được tăng vô hạn.
```

Nếu stdio không thể nhận operator mutation từ stdin mà không vi phạm security boundary, dùng internal test transport/harness được ghi rõ trong code và report. Nhưng queue flush và serialization phải qua transport path thật, không chỉ gọi method riêng lẻ.

## 5. Enforce stale snapshot trong `tools/call`

Hiện tại R11 mới có error type/mapping. R12 phải enforce revision policy.

Dùng policy explicit refresh:

```text
session snapshot ở registry revision N;
registry mutation -> revision N+1;
session nhận list_changed;
tools/list trước refresh trả snapshot revision N;
tools/call theo policy stale rõ ràng;
refresh_snapshot -> revision N+1;
tools/list sau refresh thấy state mới.
```

Khuyến nghị contract:

```text
nếu request cần registry state mới nhưng snapshot revision < live revision:
trả tool_snapshot_stale;
không tự động đổi project_id/policy;
không tự động cấp tool mới;
```

`tools/call` phải kiểm tra:

```text
snapshot revision;
live registry revision;
tool có trong snapshot;
status live;
capability policy;
invocation guard;
```

Test bắt buộc:

```text
snapshot N + registry N+1 -> call trả tool_snapshot_stale theo policy;
refresh giữ nguyên project_id và ToolPolicy;
refresh snapshot N+1 -> call hợp lệ nếu tool Enabled;
Disabled/Removed/Draining vẫn trả typed stable error;
project A không thấy tool/policy của project B.
```

Không lộ mutex, pointer, SQL, path hoặc internal revision details ngoài error contract đã định nghĩa.

## 6. Concurrent drain harness

Viết test concurrency thực sự bằng `tokio::sync::Barrier`, `Notify`, oneshot hoặc channel:

```text
1. Tool ở Enabled;
2. task A acquire guard và chờ release signal;
3. xác nhận active_count = 1;
4. Admin gọi begin_drain trên cùng live registry;
5. task B gọi tool mới -> tool_draining;
6. task A được release và hoàn tất;
7. guard A drop -> active_count = 0;
8. disable/remove trước zero phải bị chặn;
9. disable/remove sau zero thành công.
```

Không dùng `sleep` làm synchronization chính.

Implementation phải bảo đảm:

```text
registry lock không giữ khi handler chạy;
guard drop giảm counter khi success/error/cancel;
Draining từ chối invocation mới;
active invocation không mất handler;
remove không xóa definition khi active_count > 0;
```

Test nên assert thứ tự bằng channel/barrier, tránh race và flake. Nếu dùng fixture handler, fixture chỉ được dùng để chứng minh lifecycle/lock semantics và không mở thêm filesystem/network capability.

## 7. Full validation bắt buộc

Sau khi hoàn tất code R12 phải chạy lại tất cả, không dùng kết quả full suite cũ của R10/R9:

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

Report phải tách rõ:

```text
passed
failed
ignored
blocked
warnings
```

Nếu full suite fail sau R12, trạng thái Phase 2 không được là PASS. Nếu environment-specific tests bị ignored, ghi đúng test name và điều kiện; không gọi ignored là passed.

## 8. Report Revision 12

Sau khi code/test xong tạo:

```text
docs/mcp-tool/phase-1/revision-12-rp.md
```

Report cần có:

```text
live McpServerState/operator fixture
RegistryEvent subscriber
stdio notification ordering
snapshot stale/refresh enforcement
ToolHandler dispatch
concurrent in-flight drain
Phase 1 isolation/checksum/revision regression
full all-target result
passed/failed/ignored/blocked
working-tree/HEAD
remote exact-SHA CI hoặc NOT RUN
```

Không copy các dòng PASS của R11 nếu chưa chạy lại command tương ứng sau sửa đổi.

## 9. Acceptance R12

Chỉ báo:

```text
MCP Phase 2: PASS local
```

khi tất cả điều kiện sau đều đạt:

```text
operator mutation dùng đúng live McpServerState;
agent không có admin mutation capability;
RegistryEvent được subscriber thật nhận;
notifications/tools/list_changed được serialize và parse qua stdio path;
notification ordering được test;
ToolSnapshotStale được enforce trong tools/call;
refresh policy giữ nguyên project/policy;
concurrent drain harness PASS;
ToolHandler dispatch không dùng hard-code name list;
Phase 1 regression PASS;
full cargo test --all-targets PASS;
git diff --check PASS.
```

Nếu còn thiếu bất kỳ mục nào, kết luận bắt buộc là:

```text
MCP Phase 2 / Revision 12: PARTIAL local
```

Remote exact-SHA CI ghi `NOT RUN` nếu chưa chạy. Không commit, push hoặc trigger remote CI nếu chưa được yêu cầu.
