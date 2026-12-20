# Agent profile — Hướng dẫn sửa R3

## 1. Kết luận từ báo cáo R2

Đã đọc `docs/native-agent/agent-profile-r2-rp.md` và đối chiếu các boundary triển khai:

- R2 đã có migration/CRUD `agents` và `POST /api/admin/agents/{id}/invoke`.
- Request chỉ nhận `message`, Admin authorization không được chuyển tới upstream.
- Profile snapshot, `GatewayRegistry`, `SecretStore`, Messages SSE, tool continuation, overlay và cleanup đã có test offline.
- Các test mục tiêu PASS; full suite, Remote CI và provider live chưa chạy.
- AppState production mặc định **chưa có registry/secret-store live**, nên profile enabled vẫn fail closed `503`.

**R3 không tạo thêm agent loop hoặc bảng runtime.** R3 hoàn thiện deployment binding, hardening lifecycle và chuẩn bị acceptance; không tự gọi provider live.

## 2. Mục tiêu R3

1. Cấu hình thật `GatewayRegistry` và `SecretStore` từ deployment-owned configuration.
2. Chứng minh profile `agents` gọi đúng gateway/model/effort và secret đúng scope mà không làm lộ credential.
3. Bảo đảm request cancellation, client disconnect và server shutdown không làm mất cleanup ownership.
4. Bổ sung idempotency/admission guard phù hợp mà không lưu runtime vào database.
5. Tạo acceptance packet offline bất biến cho mỗi live attempt; chỉ owner/admin API explicit action mới cho phép provider admission.
6. Giữ Claude native ở Anthropic Messages `/v1/messages`; không thêm Codex/Responses hoặc ACP fallback.

## 3. R3-1 — Deployment configuration boundary

### 3.1 Gateway registry

Triển khai registry do server sở hữu, không lấy trực tiếp từ request hoặc bảng `agents` như URL tùy ý. Mỗi `gateway` trong profile là key tra cứu tới một entry đã cấu hình:

```text
gateway key
provider/protocol = anthropic-messages
base endpoint
allowed models
allowed effort values
TLS/redirect policy
secret binding
```

Registry phải:

- reject gateway unknown/disabled;
- reject endpoint không phải HTTPS trong production, trừ loopback test seam;
- pin `POST /v1/messages` và `anthropic-version` đúng policy;
- cấm redirect và retry ngoài policy;
- kiểm tra `model` thuộc allowlist của gateway;
- kiểm tra `effort` được gateway/model hỗ trợ; `None` thì omit;
- không cho profile tự đổi path, protocol, host hoặc header;
- trả một immutable `GatewaySnapshot` cho invocation.

Nếu tương lai thêm Codex, tạo provider-specific adapter/workstream riêng. Không đưa `/v1/responses` vào R3 Claude path.

### 3.2 Secret store

`secret_ref` chỉ là reference server-side. Implement adapter thật theo secret store của deployment với các nguyên tắc:

- resolve chỉ sau khi profile/gateway/model/protocol đã validate;
- kiểm tra secret reference bind đúng gateway;
- API key tồn tại trong memory tối thiểu cần thiết, không serialize/clone tùy tiện;
- không lưu vào DB, `.forgerust/tmp`, tracing, response, panic/error string hoặc acceptance report;
- secret lookup fail closed, không fallback sang environment/client header;
- không cho Admin Bearer token làm provider key;
- test adapter bằng sentinel không phải credential thật.

Owner phải cung cấp cho coder: loại secret store, binding format, quyền runtime, rotation behavior và cách revoke. Không dùng owner token/API key trong test hoặc tài liệu.

### 3.3 Startup fail-closed

`AppState::new`/startup phải nhận configuration rõ ràng. Không tự bật live transport chỉ vì có environment variable hoặc profile `enabled`.

- Không có registry/secret store: `/invoke` trả lỗi cấu hình đã lọc, provider request count `0`.
- Registry/secret store không đầy đủ: fail trước HTTP admission.
- Config thay đổi trong runtime không làm thay đổi snapshot invocation hiện tại.
- Log chỉ ghi gateway key/profile id/version/error code; không ghi URL nhạy cảm, secret ref nếu không cần, header hoặc payload.

Bổ sung startup validation có thể chạy offline: kiểm tra schema/config shape và policy, nhưng **không provider probe**.

## 4. R3-2 — Invocation lifecycle hardening

### 4.1 HTTP future bị drop

R2 đã có `InvokeRuntime` giữ `JoinSet` để cleanup sau dropped future. R3 phải kiểm tra ownership thật:

1. tạo invocation ID, workspace, project/session binding và cancellation owner trước provider admission;
2. đăng ký task vào runtime registry trước khi HTTP future có thể trả/abandon;
3. khi client disconnect, gửi revoke trước drain;
4. task retained tiếp tục await runner termination, overlay close/discard, project metadata cleanup và root cleanup;
5. chỉ release semaphore sau cleanup hoàn tất;
6. không trả success nếu termination/cleanup evidence thiếu;
7. shutdown chờ registry drain với deadline; quá deadline giữ `Unconfirmed` và không xóa cưỡng bức khi chưa chứng minh ownership.

Test cần dùng client abort thật, không chỉ gọi helper cancellation. Không dùng `ctrl_c()` process-global trong HTTP path.

### 4.2 Server shutdown

Thêm lifecycle test:

- invocation đang chờ SSE hoặc RPC;
- gọi shutdown signal của app;
- registry revoke/drain tất cả invocation của app đó;
- await cleanup trước database pool close;
- không nhận invocation mới sau shutdown gate;
- không nhầm task của process/app khác;
- báo cáo incomplete là `Unconfirmed`, không `PASS`.

Nếu shutdown timeout, giữ marker/report trong `.forgerust/tmp/native-invoke/<id>/` để đối soát theo owner; không wildcard-delete root/schema.

### 4.3 Admission và concurrency

Giữ cap đồng thời hiện có và chứng minh:

- cap được acquire trước provider request;
- profile disabled/update/delete không ảnh hưởng snapshot đã admitted;
- invocation bị reject khi capacity đầy, không chờ vô hạn và không gửi provider;
- semaphore permit không leak sau error/abort;
- mỗi invocation có receipt/cancellation state riêng;
- không có retry tự động hoặc duplicate request do reconnect.

## 5. R3-3 — Acceptance packet không lưu runtime DB

Tạo packet bất biến trong `.forgerust/tmp/native-invoke/<id>/` hoặc thư mục acceptance riêng, không tạo bảng `agent_runs`. Packet chỉ chứa dữ liệu cần audit đã redact:

- packet/run/scenario ID;
- profile ID + profile version;
- gateway key + protocol `/v1/messages`;
- model + optional effort;
- binary/source/config fingerprint;
- disposable project/fixture/root identity;
- request/token/time caps do owner đặt ngoài bảng `agents`;
- quota/budget reference đã được owner xác nhận, không tự suy ra;
- expiry, nonce và packet fingerprint;
- initial state `NOT_RUN`, request count `0`;
- cleanup plan và redaction policy.

Không lưu:

- API key hoặc secret material;
- raw prompt/message, transcript, raw SSE, raw tool input/output;
- Admin token, provider headers hoặc private project data;
- runtime history vào database.

Packet fingerprint phải bind tới đúng profile version và binary/config. Sửa profile, binary, gateway, model, effort, expiry hoặc cap sau khi packet tạo phải làm packet không hợp lệ; không âm thầm cập nhật.

## 6. R3-4 — Admin API admission chuẩn bị live

R3 chỉ chuẩn bị contract, chưa gọi live tự động. API nên tách khỏi `/invoke`:

```http
POST /api/admin/agents/{id}/acceptance-runs
Authorization: Bearer <ForgeRust-admin-token>
Content-Type: application/json

{"packet_fingerprint":"...","idempotency_key":"..."}
```

Quy tắc:

- chỉ Admin mới được gọi;
- body không nhận endpoint/model/API key/prompt tùy ý;
- packet phải tồn tại, chưa hết hạn, đúng profile fingerprint và protocol;
- exact approval của admin token là hành động cho phép đợt chạy, không hỏi lại giữa các scenario;
- idempotency key chỉ chống submit lặp trong cùng packet, không tạo runtime DB;
- invalid/missing/expired/mismatched packet fail closed với provider request count `0`;
- trước provider admission phải có workspace, collector, cleanup owner, quota/cap checks;
- trả `202` chỉ khi task ownership/admission record trên filesystem đã được ghi nguyên tử; không trả success chỉ vì spawn task;
- restart không tự retry và không tự biến attempt dở dang thành `PASS`.

`/invoke` dành cho thao tác agent thông thường; `acceptance-runs` dành cho nghiệm thu live có packet/consent riêng. Không trộn hai semantics.

## 7. Test bắt buộc R3

### Registry/secret

- unknown/disabled gateway: fail trước provider request;
- wrong protocol `/v1/responses`: `PROTOCOL_MISMATCH`, request count `0`;
- model/effort không nằm allowlist: fail closed;
- secret missing, wrong scope, rotation race: fail closed;
- Admin Bearer không xuất hiện trong upstream;
- sentinel key chỉ xuất hiện ở expected `x-api-key` và không có trong report/log/response;
- HTTPS/redirect policy được kiểm tra; loopback chỉ ở `cfg(test)`.

### Lifecycle

- client abort sau text delta;
- RPC đang chạy bị revoke trước drain;
- missing receipt/termination evidence giữ `Unconfirmed`;
- server shutdown chờ cleanup;
- timeout không release permit sớm;
- concurrent cap không vượt quá 4;
- retained task hoàn thành cleanup sau HTTP future drop;
- không xóa nhầm schema/root ngoài ownership.

### Packet/admission

- packet immutable;
- profile version/fingerprint mismatch;
- expired packet;
- missing quota/budget/owner approval;
- valid packet không có approval không được provider admission;
- exact packet + approval chỉ tạo một attempt với cùng idempotency key;
- restart không retry;
- acceptance API không lộ raw message/headers/credential.

### Regression

- CRUD không gọi provider;
- invoke offline vẫn PASS;
- ACP routes không đổi;
- native Messages correlation/tool/overlay tests vẫn PASS;
- migration và disposable fixture cleanup được kiểm tra.

## 8. Owner cần cung cấp trước live

Coder không được tự đoán các giá trị sau:

1. gateway key và endpoint thực tế;
2. xác nhận gateway hỗ trợ Anthropic Messages `POST /v1/messages`;
3. model ID và effort allowlist;
4. secret-store adapter, secret reference và runtime permission;
5. quota hard limit, đơn vị, scope, expiry và nguồn đối soát;
6. binary/source/config fingerprint sẽ được duyệt;
7. disposable project/root/actor permission;
8. giới hạn request, token, timeout và retention report;
9. issuer/identity của Admin token và policy rotation;
10. cleanup escalation khi provider/gateway không trả termination evidence.

Thiếu bất kỳ mục bắt buộc nào thì trạng thái là `READY_FOR_OPERATOR` hoặc `BLOCKED`, không gọi provider.

## 9. Validation policy

Chạy targeted, không full suite mặc định:

```text
cargo fmt --all --check
cargo check --bin forgerust-server
cargo test --lib modules::agent_profiles::tests -- --test-threads=1
cargo test --lib modules::agent::anthropic::tests::http_ -- --test-threads=1
cargo test --lib modules::agent::tests -- --test-threads=1
git diff --check
```

Bổ sung test module cho startup config, retained cleanup, shutdown, packet immutability và acceptance admission. Báo cáo tách `PASS`, `FAIL`, `IGNORED`, `NOT RUN`; phân biệt evidence offline/loopback với live gateway evidence. Không chạy live API, không dùng API key thật, không commit/push mặc định.

## 10. Tiêu chí hoàn tất R3

R3 chỉ đạt `READY_FOR_OPERATOR` khi:

- startup được cấu hình qua registry/secret-store boundary thật hoặc fail closed rõ ràng;
- gateway/model/effort/protocol binding được kiểm tra trước admission;
- client abort và shutdown giữ cleanup ownership đến terminal state;
- packet immutable và acceptance API có no-provider fail-closed matrix;
- không có runtime table, raw secret hoặc raw transcript;
- targeted tests và regression pass;
- chưa có tuyên bố `LIVE_PASS` nếu chưa chạy đúng gateway với owner-approved packet.

N6 sau R3 vẫn là `PARTIAL` cho tới khi owner xác nhận gateway/quota/consent và chạy độc lập A, B, C-SSE, C-RPC với evidence trusted.
