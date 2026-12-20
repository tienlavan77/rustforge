# Agent profile R6 — Hướng dẫn xử lý project binding và nối native execution
# Agent profile R6 — Coder implementation guidance

Ngày: 2026-12-15  
Đầu vào: `docs/native-agent/agent-profile-r5-rp.md`  
Kế hoạch trước: `docs/native-agent/agent-profile-r5.md`

## 1. Kết luận review R5

**R5: PARTIAL/BLOCKED — giữ fail-closed đúng, nhưng chưa thể bật native tool loop vì `/invoke` chưa có project binding server-owned.**

R5 đã xác minh blocker là blocker kiến trúc thật:

- `AgentProfileRecord` hiện chỉ chứa profile/gateway/model/effort/secret metadata;
- `/invoke` chỉ nhận profile ID và authenticated actor ID;
- `NativeBridge` cần actor + project + lifecycle/staged context;
- lấy project từ request body, query, header tùy ý hoặc đoán project sẽ phá project isolation;
- `TurnRunner` integrated path và `NativeBridge` đã tồn tại, nên không được viết tool loop thứ hai.

Trạng thái phải giữ nguyên:

```text
R2 offline: ACCEPTED
R4 text-only offline: VERIFIED
R5 native tool/overlay: BLOCKED — thiếu project binding server-owned
R5 lifecycle/integration: PARTIAL
R6 project binding design: IN PROGRESS
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Không đánh dấu `R5 PASS OFFLINE` chỉ vì all-target compile và semantic harness PASS.

## 2. Quyết định kiến trúc bắt buộc

### 2.1 Không đưa project tùy ý từ client vào execution

`POST /api/admin/agents/{id}/invoke` không được nhận `project_id` tự do trong body để mở quyền tool. Admin Bearer chỉ xác thực caller với ForgeRust; không phải project authorization và không được forward upstream.

Nếu API cần project context, nó phải được resolve server-side từ một trong các mô hình được owner chấp thuận:

1. authenticated server context đã bind actor với project trước khi gọi profile;
2. một binding/mapping server-owned riêng giữa agent profile và project scope;
3. một invocation route chứa project identity do router resolve và authorize, không phải giá trị client dùng để bypass policy.

Không tự chọn mô hình chỉ dựa trên tên field. Coder phải ghi rõ:

- ai sở hữu binding;
- binding được lưu ở đâu;
- ai được tạo/sửa/xóa;
- cách kiểm tra actor membership/authorization;
- binding version/checksum nào được đưa vào immutable invocation snapshot;
- behavior khi binding bị xóa, disabled, stale hoặc mismatch.

### 2.2 Không thêm `project_id` vào `agents` một cách máy móc

Bảng `agents` đã được định nghĩa là static profile table. Không biến nó thành runtime table hoặc tự thêm project scope nếu một profile cần dùng cho nhiều project.

Chỉ thêm cột vào `agents` nếu owner xác nhận semantic là **mỗi profile chỉ thuộc đúng một project** và CRUD authorization đã được thiết kế đầy đủ. Nếu profile có thể dùng nhiều project, tạo binding domain riêng hoặc resolve từ server context; không nhét danh sách project hoặc raw JSON runtime state vào profile.

Dù chọn phương án nào, không lưu:

- runtime execution;
- raw API key;
- raw prompt/transcript/tool payload;
- mutable current invocation state;
- arbitrary client endpoint/route;
- quyền project không được kiểm chứng.

### 2.3 Fail-closed trước provider và trước tool

Thứ tự bắt buộc:

```text
Admin authentication
  -> profile lookup + enabled/version validation
  -> server-owned project binding resolution
  -> actor/project authorization
  -> gateway/model/effort/protocol validation
  -> immutable invocation snapshot
  -> SecretStore resolve
  -> NativeBridge::create(actor, project, lifecycle, staged)
  -> provider admission
  -> TurnRunner::integrated(NativeBridge)
```

Nếu project binding thiếu, không tồn tại, không thuộc actor, disabled, stale, checksum mismatch hoặc không tạo được staged/lifecycle context:

- trả lỗi fail-closed;
- provider request count phải bằng `0`;
- không tạo tool session;
- không tạo overlay mutation;
- cleanup mọi resource đã tạo trước lỗi;
- không fallback sang text-only để che lỗi binding nếu endpoint được yêu cầu native tools.

Text-only path chỉ được giữ như compatibility behavior được định nghĩa rõ; không được dùng nó để báo native agent đã chạy thành công khi tool-capable execution không thể bind project.

## 3. P0 — thiết kế và triển khai server-owned binding

### 3.1 Chọn boundary domain trước khi sửa code

Cần lập một decision record ngắn trong code/docs, trả lời:

- `AgentProfile` là global hay project-scoped;
- `/invoke` gọi trên project context nào;
- acceptance packet fingerprint có bao gồm project binding/version không;
- profile snapshot có chứa project ID và binding checksum đã được authorize không;
- profile update/delete có ảnh hưởng invocation đang chạy không;
- admin CRUD có được cấp quyền thay đổi project binding hay chỉ profile metadata;
- cách revoke binding đang chạy và cách drain retained task.

Không cho coder tự giải quyết bằng cách thêm `project_id` vào request body.

### 3.2 Snapshot phải bất biến

Sau khi binding được resolve và authorize, tạo snapshot nội bộ chứa tối thiểu:

```text
profile_id
profile_version
gateway/model/effort
secret_ref (reference only)
actor_id
project_id
project/binding version or checksum
lifecycle/invocation id
protocol = anthropic-messages
```

Snapshot không chứa secret value, raw prompt hoặc raw transcript. Thay đổi profile/binding sau admission không được đổi project hoặc gateway của invocation đang chạy.

### 3.3 Authorization test matrix

Phải có test production boundary cho:

- actor hợp lệ + project binding hợp lệ: được phép tạo `NativeBridge`;
- actor không thuộc project: fail trước provider;
- project không tồn tại/deleted: fail trước provider;
- binding disabled/revoked: fail trước provider;
- binding version stale: fail trước provider;
- profile disabled/deleted/version mismatch: fail trước provider;
- project từ body/header/query khác binding server-side: reject, không override;
- admin token của caller khác không được dùng làm upstream secret;
- cross-project profile reuse chỉ được phép khi binding policy cho phép;
- provider request counter bằng `0` cho mọi rejection trước admission.

Không dùng test unit thuần `NativeBridge::create` để thay thế router + auth + database integration.

## 4. P0 — nối integrated native flow sau khi binding PASS

Chỉ sau khi có server-owned binding và authorization tests mới thay text-only path bằng integrated path.

Luồng cần exercise:

```text
resolved binding
  -> NativeBridge::create
  -> TurnRunner::integrated
  -> Anthropic Messages SSE
  -> tool_use
  -> BoundMcpSession / production dispatcher
  -> FileService/index/overlay
  -> correlated tool_result
  -> same Messages conversation
  -> end_turn
  -> close + cleanup
```

Yêu cầu:

- dùng implementation `TurnRunner`/`NativeBridge` hiện có;
- không copy `run_inner`, correlation hoặc cleanup vào `agent_profiles`;
- `tool_use_id` phải map đúng pending invocation;
- tool không tồn tại, disabled hoặc unauthorized phải thành tool error, không thành provider success;
- FileService là filesystem boundary duy nhất;
- overlay commit/discard phụ thuộc terminal outcome;
- external discovery/host access vẫn bị deny;
- mọi cancellation/revoke phải revoke trước drain;
- thiếu trusted termination evidence giữ `Unconfirmed`.

### 4.1 Text-only compatibility phải minh bạch

Nếu `/invoke` tiếp tục cho phép text-only profile:

- profile capability phải được xác định từ server-side configuration;
- response/report phải phân biệt `text-only` và `tool-capable`;
- không giả định text-only đã chứng minh MCP/FileService/overlay;
- acceptance packet cho native tool run không được admit text-only profile;
- không dùng fallback tự động từ tool-capable sang text-only khi binding hoặc tool initialization lỗi.

## 5. P1 — migration/API/CRUD implications

Nếu chọn binding riêng:

- tạo migration/schema tối thiểu cho binding, chỉ static ownership/configuration;
- unique constraint chống duplicate profile-project binding;
- enabled/revoked/version/updated-at semantics rõ ràng;
- foreign keys/cleanup policy không xóa runtime history vì runtime history không thuộc DB;
- CRUD endpoint riêng hoặc nested endpoint với authorization rõ ràng;
- optimistic version check cho update/delete;
- list/get không trả secret value hoặc internal filesystem path.

Nếu chọn `project_id` trực tiếp trên `agents`:

- ghi rõ profile cardinality là one-profile/one-project;
- migration rollback và existing rows phải fail closed, không tự gán project;
- CRUD create/update bắt buộc kiểm tra actor/admin scope;
- không cho đổi project khi invocation đang active;
- test profile được dùng xuyên project phải bị reject nếu policy one-project;
- acceptance packet fingerprint phải bind profile version + project identity/version.

Không thêm `models`, `route`, `endpoint_ref`, `max_*`, cost/quota fields hoặc runtime execution columns trái với quyết định profile trước đó.

## 6. P1 — acceptance route phải dùng cùng binding path

`POST /api/admin/agents/{id}/acceptance-runs` không được có một binding logic riêng khác `/invoke`.

Acceptance admission phải bind:

```text
packet fingerprint
profile/version
project/binding version or checksum
actor/admin authorization
idempotency key
protocol = anthropic-messages
```

Test bắt buộc:

- packet approved nhưng binding revoked trước execution: fail closed, zero provider request;
- packet của project A dùng cho project B: reject;
- profile update sau packet creation: fingerprint/version mismatch;
- cùng packet + cùng idempotency key không spawn duplicate;
- restart không tự retry provider;
- packet admission không tự gọi live provider;
- valid admission tạo disposable runtime ownership ngoài database runtime tables;
- response không trả binding internals, secret hoặc raw packet payload.

Code hiện tại `acceptance_run` chỉ gọi `admit_acceptance` và trả `202`; còn `packet_admission_matrix` là unit fixture. Coder phải bổ sung router/auth/database path trước khi báo acceptance route PASS.

## 7. P1 — lifecycle sau khi binding được nối

Giữ `InvokeRuntime` retained ownership và bổ sung evidence ở route thật:

1. register task trước khi handler có thể bị drop;
2. client abort revoke trước drain;
3. NativeBridge/session/overlay đóng theo invocation ownership;
4. server shutdown chặn admission mới và drain task đang chạy;
5. semaphore release sau cleanup, không trước;
6. owned `.forgerust/tmp` root được cleanup scoped;
7. timeout, provider disconnect và tool failure phân biệt terminal status;
8. thiếu termination receipt không được báo `Closed`.

Cần test:

- abort trước provider response;
- abort giữa text delta và tool_use;
- abort khi tool call pending;
- dropped HTTP future nhưng retained task vẫn cleanup;
- shutdown khi SSE/RPC pending;
- concurrent invocation không dùng nhầm project/binding;
- profile/binding update trong lúc invocation chạy không mutate snapshot.

## 8. P1 — giữ source và validation sạch

R5 report ghi `cargo fmt --all --check` vẫn FAIL ở `handler.rs`, `packet.rs`, `service.rs`. R6 không được mở rộng integrated flow trên source chưa format sạch.

Thứ tự validation:

```text
cargo fmt --all --check
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo check --all-targets
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --lib modules::agent_profiles::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --lib modules::agent::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --lib modules::agent::anthropic::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --test native_acceptance_harness --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --test <project-binding-integration> --no-fail-fast -- --test-threads=1
git diff --check
```

Chỉ chạy test có database theo fixture/schema mà project hỗ trợ. Nếu MariaDB/router integration chưa có, báo `NOT RUN` hoặc `BLOCKED`, không dùng semantic collector để thay thế.

Không gọi provider live, không dùng secret thật, không chạy Remote CI nếu chưa được owner yêu cầu.

## 9. Tiêu chí hoàn tất R6

R6 chỉ đạt `PASS OFFLINE` khi có đủ:

- decision record về profile scope và project binding;
- binding server-owned, không nhận project tùy ý từ client;
- actor/project authorization được kiểm chứng trên router + database path;
- immutable snapshot chứa binding identity/version/checksum;
- no-provider matrix cho mọi lỗi binding/authorization/version;
- `NativeBridge` integrated path chạy qua production MCP/FileService/overlay;
- `tool_use`/`tool_result` continuation đúng conversation;
- client abort/dropped future/server shutdown cleanup evidence;
- acceptance route dùng cùng binding và idempotency path;
- rustfmt, targeted tests và diff check PASS;
- runtime execution vẫn không lưu trong database;
- không lộ secret/Admin token/raw transcript/tool payload.

Trạng thái sau R6 phải ghi riêng:

```text
R2 offline: ACCEPTED
R5: PARTIAL/BLOCKED hoặc PASS OFFLINE
R6 project binding: PASS hoặc BLOCKED
R6 integrated native flow: PASS hoặc NOT RUN
Live provider acceptance: NOT RUN
N6: PARTIAL
```

## 10. Owner input bắt buộc trước khi coder chốt schema

Owner phải xác định:

1. profile là global hay project-scoped;
2. một profile có được dùng cho nhiều project không;
3. binding được quản lý bởi admin hay project owner;
4. `/invoke` nhận project context từ route nào;
5. profile/binding revoke semantics;
6. acceptance packet có bind project/binding version không;
7. actor membership/RBAC source of truth;
8. cleanup policy khi project bị xóa hoặc binding bị revoke.

Thiếu các quyết định này, coder chỉ nên hoàn thiện fail-closed design và tests; không tự chốt migration hoặc mở tool execution.
