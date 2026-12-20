# Agent profile R4 — Hướng dẫn sửa tiếp theo
# Agent profile R4 — Coder implementation guidance

Ngày: 2026-12-15  
Đầu vào: `docs/native-agent/agent-profile-r3-rp.md`  
Kế hoạch nền: `docs/native-agent/agent-profile-r3.md`

## 1. Kết luận review R3

**R3 hiện tại: PARTIAL/BLOCKED — chưa được gọi là PASS.**

Báo cáo R3 xác nhận packet/lifecycle skeleton đã được thêm, nhưng validation còn thiếu và `src/modules/agent_profiles/invoke.rs::execute` hiện đang trả `AppError::ServiceUnavailable`. Đây là fail-closed đúng về an toàn, nhưng đồng nghĩa production native invocation chưa hoàn tất.

Vì vậy phải tách các trạng thái sau:

```text
R2 offline checkpoint: ACCEPTED
R3 packet/admission design: PARTIAL
R3 native execution path: BLOCKED until restored and tested
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Không được suy ra `R3 PASS`, `LIVE_PASS`, hoặc “agent đã chạy được” chỉ từ `packet_admission_matrix`.

## 2. Blocker P0 — khôi phục execution path trước

### 2.1 Phạm vi phải khôi phục

Coder phải khôi phục implementation đầy đủ của native `/invoke`, không thay bằng một stub mới và không bypass các boundary hiện có:

1. đọc profile từ database và tạo immutable profile snapshot;
2. validate `enabled`, `gateway`, `model`, `effort`, protocol và version;
3. resolve gateway qua server-owned `GatewayRegistry`;
4. resolve `secret_ref` qua server-owned `SecretStore`;
5. acquire invocation capacity trước upstream request;
6. tạo invocation/project/session/workspace dưới `.forgerust/tmp` theo ownership hiện có;
7. chạy Anthropic Messages `POST /v1/messages`;
8. decode SSE và xử lý text delta, `tool_use`, matching `tool_result`, terminal `end_turn`;
9. route tool qua `BoundMcpSession`/production MCP dispatcher và FileService/overlay;
10. retain task ownership khi HTTP future bị drop;
11. cleanup project/session/overlay/workspace và release permit sau cleanup;
12. trả response đã redact, không trả secret/header/raw transcript.

Claude path chỉ dùng `/v1/messages`. Không thêm `/v1/responses`, Codex adapter, ACP fallback hoặc Claude Code CLI.

### 2.2 Quy tắc fail-closed

Nếu chưa thể khôi phục execution path đầy đủ, giữ `ServiceUnavailable` là đúng hơn là fake success. Tuy nhiên phải báo cáo rõ đây là **runtime chưa triển khai**, không gọi đó là offline PASS.

Mọi lỗi trước upstream admission phải chứng minh provider request count bằng `0`:

- unknown/disabled gateway;
- wrong protocol;
- model hoặc effort ngoài allowlist;
- missing/invalid secret;
- profile disabled hoặc stale version;
- capacity full;
- runtime đang draining;
- invalid message;
- missing project/session/workspace binding.

### 2.3 Không được phá test cũ để compile

Báo cáo R3 nói `invoke.rs` và `tests.rs` từng bị cắt dở và test cũ đã bị thay bằng packet fixture. Coder phải:

- phục hồi test R2 native execution thay vì xóa chúng;
- loại bỏ fragment không thuộc Rust và unclosed delimiter;
- giữ lại HTTP Anthropic, native contract, overlay, cancellation và cleanup tests;
- thêm packet tests bên cạnh, không dùng packet tests thay thế execution tests;
- không đổi semantics chỉ để làm `cargo check` PASS.

## 3. P1 — wiring deployment configuration

### 3.1 AppState và startup

`AppState` hiện giữ `agent_profiles`, nhưng cần bảo đảm service production nhận configuration deployment-owned thay vì chỉ test configuration.

Thiết kế cần đạt:

```text
AppState
  -> AgentProfileService
      -> InvokeRuntime
      -> PacketRegistry
      -> GatewayRegistry
      -> SecretStore
```

Yêu cầu:

- production startup luôn truyền registry/secret-store rõ ràng;
- thiếu configuration thì startup fail closed hoặc service trả lỗi cấu hình đã lọc;
- không tự bật loopback transport từ environment production;
- không dùng client input để tạo endpoint, host, path, protocol hoặc provider key;
- config được snapshot cho từng invocation, không thay đổi giữa chừng;
- startup validation chỉ kiểm tra shape/policy, không probe provider;
- log chỉ dùng profile ID/version, gateway key và error code cần thiết.

### 3.2 GatewayRegistry

`GatewayRegistry` phải là boundary server-owned. Mỗi profile `gateway` chỉ là key tra cứu. Gateway snapshot phải bind tối thiểu:

- protocol `anthropic-messages`;
- base endpoint deployment-owned;
- fixed path `/v1/messages`;
- `anthropic-version: 2023-06-01`;
- allowed model IDs;
- allowed effort values;
- TLS policy;
- redirect policy;
- secret binding.

Test bắt buộc:

- unknown/disabled gateway không tạo HTTP request;
- profile cố dùng protocol Responses bị reject `PROTOCOL_MISMATCH`;
- model/effort mismatch không tạo HTTP request;
- redirect không được follow ngoài policy;
- loopback chỉ có trong test seam.

### 3.3 SecretStore

`secret_ref` không phải secret value. Adapter phải:

- resolve sau khi gateway/model/protocol đã được validate;
- kiểm tra binding đúng gateway;
- không fallback sang Admin Bearer hoặc client header;
- không ghi secret vào database, `.forgerust/tmp`, report, response, tracing hoặc error string;
- dùng sentinel test secret không phải credential thật;
- bảo đảm rotation race không làm invocation dùng nhầm scope.

Test phải kiểm tra upstream chỉ nhận sentinel tại `x-api-key`, còn ForgeRust Admin Bearer không xuất hiện.

## 4. P1 — lifecycle và retained cleanup

### 4.1 Invocation registry

`InvokeRuntime` hiện có `JoinSet`, semaphore và draining flag. Coder phải chứng minh ownership thực tế:

1. tạo invocation ID và cleanup owner trước provider admission;
2. đăng ký retained task trước khi HTTP future có thể bị drop;
3. client disconnect gửi revoke trước drain;
4. task tiếp tục chờ runner/SSE/RPC kết thúc;
5. overlay/session/project cleanup chạy qua boundary được phép;
6. permit chỉ release sau cleanup;
7. thiếu termination hoặc cleanup evidence giữ `Unconfirmed`;
8. shutdown drain có deadline và không wildcard-delete resource ngoài ownership.

Không dùng process-global cancellation cho HTTP request. Không coi TCP EOF, task join hoặc bridge authorization đơn lẻ là trusted terminal evidence.

### 4.2 Shutdown

Tích hợp `begin_draining`/`drain` của profile runtime với server shutdown thật:

- shutdown gate từ chối invocation mới;
- revoke các invocation thuộc đúng AppState/runtime đó;
- drain retained tasks;
- cleanup hoàn tất trước khi đóng database pool;
- invocation của process/app khác không bị chạm;
- timeout giữ marker `Unconfirmed` trong `.forgerust/tmp` để đối soát;
- restart không tự retry attempt dở dang.

## 5. P1 — acceptance packet và API

Packet hiện đã có unit matrix cho fingerprint, approval, expiry và idempotency. Coder cần biến nó thành contract được nối đúng với execution, không chỉ test fixture.

### 5.1 Bất biến

Packet fingerprint phải bind profile ID/version, gateway, model, effort, protocol và binary/config fingerprint. Sau khi tạo packet, thay đổi bất kỳ thành phần nào phải làm admission fail; không âm thầm cập nhật.

Packet/report chỉ được chứa metadata đã redact:

- packet/run/scenario ID;
- profile ID/version;
- gateway key và protocol;
- model/effort;
- fingerprints;
- owned disposable root/project identity;
- expiry, nonce, cap reference;
- cleanup/redaction policy;
- state và request count.

Không chứa raw prompt, transcript, SSE, tool payload, Admin token, provider header, API key hoặc private project data.

### 5.2 Acceptance route

`POST /api/admin/agents/{id}/acceptance-runs` phải:

- dùng đúng Admin authentication/RBAC middleware như các Admin route;
- nhận chỉ `packet_fingerprint` và `idempotency_key`;
- không nhận endpoint/model/secret/prompt tùy ý;
- admission packet trước khi spawn execution;
- ghi admission/ownership marker nguyên tử trước khi trả `202`;
- cùng packet + cùng idempotency key trả cùng run identity;
- key khác không bypass approval/expiry/version checks;
- invalid packet luôn provider request count `0`;
- không tự gọi live khi chỉ prepare packet;
- không tự retry sau restart.

Nếu route hiện không có Admin identity extraction giống `/invoke`, phải sửa boundary thay vì để mọi authenticated user submit acceptance.

## 6. Test matrix bắt buộc cho R4

### P0 execution

- normal offline invocation kết thúc `end_turn`;
- text delta;
- tool use và matching tool result continuation;
- malformed SSE;
- upstream error;
- timeout;
- disconnect;
- secret echo/redaction;
- wrong protocol;
- no provider call khi config invalid.

### P1 lifecycle

- real client abort sau text delta;
- dropped HTTP future nhưng retained task vẫn cleanup;
- revoke trước drain;
- server shutdown chờ cleanup;
- missing termination evidence giữ `Unconfirmed`;
- semaphore cap không vượt giới hạn;
- permit không leak sau error/abort;
- cleanup chỉ xóa owned project/root/schema.

### P1 packet/admission

- fingerprint immutable;
- profile version mismatch;
- gateway/model/effort/protocol mismatch;
- expired packet;
- missing approval;
- exact idempotency replay;
- different idempotency key không được bypass;
- restart không retry;
- acceptance body/response không lộ secret hoặc raw data.

### Regression

- CRUD không gọi provider;
- native Messages correlation/tool/overlay vẫn PASS;
- ACP routes không thay đổi;
- migration `agents` không thêm runtime columns/table;
- cleanup disposable fixture không còn project/runtime rác.

## 7. Validation sau khi sửa

Chạy targeted, không chạy live API và không dùng credential thật:

```text
cargo fmt --all --check
CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo check --bin forgerust-server
CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent_profiles::tests -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent::anthropic::tests::http_ -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent::tests -- --test-threads=1
git diff --check
```

Báo cáo từng mục là `PASS`, `FAIL`, `NOT RUN` hoặc `BLOCKED`; không đổi `NOT RUN` thành PASS vì compile check thành công.

Nếu test bị chặn bởi database/build lock, ghi rõ blocker và retry bằng target directory riêng. Không xóa hoặc sửa các tiến trình không do coder khởi chạy.

## 8. Tiêu chí hoàn tất R4

R4 chỉ đạt `PASS OFFLINE` khi:

- `execute` không còn stub `ServiceUnavailable` cho valid offline flow;
- R2 execution tests được phục hồi và PASS;
- registry/secret-store wiring fail closed và có no-provider evidence;
- lifecycle cleanup được chứng minh qua dropped future/client abort/shutdown;
- packet admission nối đúng với execution ownership và idempotency;
- không có runtime data trong database;
- không lộ secret/Admin token/raw transcript;
- targeted validation pass và diff sạch.

R4 `PASS OFFLINE` vẫn không phải live acceptance. Trạng thái sau R4 chỉ có thể là:

```text
R2 offline: ACCEPTED
R4 offline implementation: PASS hoặc PARTIAL
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Chỉ sau khi owner cung cấp gateway/quota/secret binding và thực hiện acceptance độc lập với packet đã duyệt mới được đánh giá live.

## 9. Owner inputs còn thiếu trước live

Coder không tự đoán:

1. gateway key và endpoint thật;
2. xác nhận endpoint là Anthropic Messages `/v1/messages`;
3. model/effort allowlist;
4. secret-store adapter, binding và runtime permission;
5. quota, token/request/time cap;
6. binary/source/config fingerprint được duyệt;
7. disposable project/root/actor scope;
8. Admin identity và rotation policy;
9. cleanup escalation khi provider không trả termination evidence.

Thiếu bất kỳ giá trị nào: `READY_FOR_OPERATOR` hoặc `BLOCKED`, không gọi provider.
