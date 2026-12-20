# Agent profile R7 — Hoàn thành vertical slice native agent
# Agent profile R7 — Minimal implementation guidance

Ngày: 2026-12-15  
Đầu vào: `docs/native-agent/agent-profile-r6-rp.md`  
Kế hoạch trước: `docs/native-agent/agent-profile-r6.md`

## 1. Trả lời trực tiếp vấn đề “đã có nền tảng sao còn code dài?”

Đúng: nền tảng cơ bản đã có gần đủ. Không được tiếp tục mở thêm phase kiến trúc hoặc tạo thêm abstraction chỉ để trì hoãn integration.

R6 đã hoàn thành các phần nền tảng:

- `ProjectBinding` bất biến;
- `BindingSnapshot` không chứa secret/raw payload;
- checksum/version guards;
- fail-closed rejection matrix;
- `TurnRunner` integrated path và `NativeBridge` đã có;
- transport Anthropic Messages đã có;
- MCP/FileService/overlay primitives đã có.

Phần còn thiếu là **wiring một chiều từ HTTP `/invoke` tới project context hiện có rồi chạy một tool call hoàn chỉnh**. R7 là phase chốt vertical slice, không phải phase thiết kế lại.

Trạng thái đầu vào:

```text
R2 offline: ACCEPTED
R4 text-only offline: VERIFIED
R5: PARTIAL/BLOCKED
R6 binding contract: PASS OFFLINE
R6 production wiring: NOT RUN
R7 vertical slice: IN PROGRESS
Live provider acceptance: NOT RUN
N6: PARTIAL
```

## 2. Quyết định scope R7 — không chờ thêm quyết định owner

Giữ bảng `agents` là **global static profile metadata**. Không thêm migration/cột `project_id` vào `agents`, không tạo bảng runtime và không tạo binding subsystem mới trong R7.

Request `/invoke` được phép mang một `project_id` làm **project selector**, nhưng selector này không tạo quyền. Server phải:

1. lấy `project_id` từ request;
2. load project từ MariaDB;
3. kiểm tra project tồn tại và active;
4. kiểm tra authenticated actor có quyền trên project bằng authorization path hiện có;
5. tạo `ProjectBinding`/`BindingSnapshot` server-side;
6. chỉ sau đó mới tạo `NativeBridge` và admit provider.

Nếu codebase đã có route/context project-specific, ưu tiên tái sử dụng route/context đó thay vì thêm field mới. Tuyệt đối không suy đoán project từ profile, filesystem cwd hoặc client token.

Lý do chọn phương án này:

- không biến static profile thành runtime/project ownership table;
- không cần chờ quyết định profile one-project/multi-project;
- vẫn giữ project isolation vì `project_id` chỉ là selector, quyền do server quyết định;
- cho coder một đường code ngắn để chứng minh native agent hoạt động.

## 3. P0 — nối `/invoke` vào project binding

### 3.1 Request contract

Mở rộng request tối thiểu:

```json
{
  "message": "bounded message",
  "project_id": 123
}
```

Quy tắc:

- `message` giữ nguyên giới hạn hiện tại;
- `project_id` bắt buộc cho integrated/native tool execution;
- thiếu, zero, không tồn tại, inactive hoặc không được actor truy cập: reject trước provider;
- không nhận `gateway`, `endpoint`, `api_key`, `secret_ref`, `protocol` từ request;
- Admin Bearer chỉ xác thực ForgeRust actor, không forward upstream;
- không fallback sang text-only nếu request yêu cầu native tool execution nhưng binding fail.

Nếu chưa thể thay đổi request public ngay, dùng project context server-side đã có và ghi rõ compatibility path; không hard-code project ID trong service/test production.

### 3.2 Handler/service wiring

Sửa đường đi hiện tại:

```text
handler::invoke
  -> AuthenticatedUser
  -> InvokeRequest { message, project_id }
  -> AgentProfileService::invoke(actor_id, profile_id, project_id, message)
  -> load active project
  -> authorize actor/project
  -> build ProjectBinding
  -> binding resolver + immutable snapshot
  -> profile/gateway/model/effort/secret validation
  -> NativeBridge::create
  -> TurnRunner::integrated
```

Không đặt authorization trong handler riêng lẻ nếu service/domain path có thể dùng chung. `AgentProfileService` hiện giữ `pool`, runtime và packet registry; thêm dependency tối thiểu cần thiết hoặc gọi repository/authorization service hiện có, không tạo global singleton.

### 3.3 Binding values

Dùng các giá trị đã resolve server-side:

```text
profile_id/version: database profile
actor_id: AuthenticatedUser
project_id: authorized request selector
binding_version/checksum: deterministic server-side value
enabled: profile.enabled && project.is_active
protocol: anthropic-messages
```

Binding snapshot không chứa secret value, message raw ngoài nơi runtime bắt buộc, transcript hoặc tool payload.

## 4. P0 — bật integrated execution thật

Sau khi binding thành công, thay `TurnRunner::text_only()` bằng implementation integrated đã có. Không viết loop mới.

Acceptance tối thiểu phải chạy được offline loopback:

```text
POST /api/admin/agents/{id}/invoke
  -> authenticated actor/project
  -> NativeBridge
  -> Anthropic Messages SSE fixture
  -> text delta
  -> tool_use
  -> production MCP dispatcher
  -> FileService file_read/edit operation
  -> correlated tool_result
  -> next Messages continuation
  -> end_turn
  -> overlay commit/discard
  -> cleanup
```

Bắt buộc chứng minh:

- `tool_use_id` khớp đúng `tool_result`;
- continuation dùng cùng Messages conversation;
- MCP tool authorization dựa trên bound actor/project;
- FileService là filesystem boundary duy nhất;
- overlay không ghi nhầm project;
- tool disabled/unknown/unauthorized trả tool error;
- provider request count của rejection trước admission bằng `0`;
- secret echo/Admin token test không xuất hiện trong response/report/log;
- ACP route không bị thay đổi.

Không mở provider live trong R7.

## 5. P0 — acceptance tests phải là router integration, không chỉ unit fixture

Bổ sung hoặc phục hồi targeted test thật theo fixture hiện có:

1. **happy path**: actor + active project + profile hợp lệ → integrated tool call PASS;
2. **missing project** → 4xx, provider count 0;
3. **inactive/deleted project** → reject, provider count 0;
4. **actor không có quyền** → reject, provider count 0;
5. **project A selector nhưng authorization chỉ cho B** → reject, không đổi sang B;
6. **profile disabled/version mismatch** → reject, provider count 0;
7. **gateway/model/effort/secret invalid** → reject trước provider;
8. **tool continuation** → đúng tool ID, đúng project, đúng overlay;
9. **client abort/dropped future** → retained task cleanup;
10. **acceptance route** → dùng cùng binding resolver, idempotency không spawn duplicate.

Test phải đi qua router + auth + service + database fixture. Không dùng semantic collector hoặc gọi trực tiếp `NativeBridge::create` để tuyên bố `/invoke` PASS.

## 6. P1 — lifecycle tối thiểu, không mở rộng phase

Giữ những lifecycle guarantees đã có, chỉ nối vào vertical slice:

- register retained task trước khi HTTP future có thể bị drop;
- client abort revoke trước drain;
- `NativeBridge`, MCP session và overlay đóng theo invocation ownership;
- semaphore release sau cleanup;
- server shutdown không nhận admission mới và drain task;
- thiếu termination evidence giữ `Unconfirmed`;
- `.forgerust/tmp` chỉ chứa disposable owned artifacts;
- không ghi runtime execution vào database.

Chỉ cần test một case ở mỗi boundary trong R7; mở rộng failure matrix sau khi happy path đã được chứng minh.

## 7. P1 — format và targeted validation

R6 report ghi binding đã sửa nhưng các file cũ vẫn cần kiểm tra toàn scope. Chạy trước:

```text
cargo fmt --all --check
```

Sau đó chạy targeted:

```text
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo check --all-targets
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --lib modules::agent_profiles::binding --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --lib modules::agent_profiles::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --lib modules::agent::anthropic::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --test native_acceptance_harness --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --test <invoke-project-integration> --no-fail-fast -- --test-threads=1
git diff --check
```

Nếu integration test chưa tồn tại, coder phải tạo nó trong R7; không ghi `PASS` bằng cách thay bằng collector test. Full suite, Remote CI và provider live chỉ báo `NOT RUN` nếu chưa được yêu cầu.

## 8. Không làm trong R7

- Không tạo thêm phase/abstraction cho gateway, secret, binding hoặc runtime.
- Không đổi Claude từ `/v1/messages` sang Responses API.
- Không đưa Codex vào Claude flow.
- Không dùng ACP/Claude Code CLI fallback.
- Không thêm runtime table hoặc runtime columns vào `agents`.
- Không lấy project từ cwd/filesystem/client token.
- Không gọi provider live hoặc dùng API key thật.
- Không mở rộng CRUD ngoài phần cần để profile lookup hoạt động.
- Không refactor toàn bộ lifecycle trước khi happy path tool call chạy.

## 9. Tiêu chí R7 PASS OFFLINE

R7 được báo `PASS OFFLINE` khi một request `/invoke` thật đi qua:

```text
router
→ auth
→ profile lookup
→ project load + authorization
→ BindingSnapshot
→ NativeBridge
→ TurnRunner::integrated
→ Anthropic Messages loopback
→ MCP/FileService/overlay
→ tool_result continuation
→ terminal cleanup
```

và có evidence test cho:

- happy path tool call;
- project isolation rejection;
- no-provider fail-closed;
- no secret/Admin token leakage;
- cleanup sau terminal và client abort;
- runtime không vào database;
- ACP routes unchanged;
- fmt + targeted tests PASS.

Báo cáo phải tách:

```text
R2 offline: ACCEPTED
R6 binding contract: PASS OFFLINE
R7 native vertical slice: PASS OFFLINE hoặc BLOCKED
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Không cần chờ live provider để coder hoàn tất R7 offline vertical slice, nhưng không được dùng loopback làm bằng chứng live acceptance.
