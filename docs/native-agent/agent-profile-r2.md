# Agent profile — Hướng dẫn sửa R2

## 1. Phạm vi review

Đã đọc `docs/native-agent/agent-profile-rp.md`, gồm kết quả triển khai ban đầu và phần R1. R1 đã hoàn tất ở boundary CRUD:

- migration `agents` up/down;
- Admin CRUD;
- redacted `AgentProfileResponse` không trả `secret_ref`;
- list có `page`, `limit`, giới hạn tối đa và total;
- update có optimistic `id + version` guard;
- CRUD không resolve secret và không gọi provider.

Đã kiểm tra thêm các boundary hiện có:

- `src/modules/agent/anthropic/tests.rs::transport`: test-only loopback transport thay endpoint sau khi production policy đã validate;
- `src/cli/commands/agent_native.rs::execute_host_selected`: native runner đã có flow bind, provider, run, cancellation và cleanup pool;
- `src/modules/agent_profiles/model.rs::AgentProfileResponse`: response đã redaction `secret_ref`.

**Kết luận:** CRUD profile đã đủ để làm nền, nhưng agent vẫn chưa thể được gọi qua HTTP. R2 phải tạo vertical slice `/invoke` offline trước; chưa được gọi provider live.

## 2. Mục tiêu R2

1. Thêm `POST /api/admin/agents/{id}/invoke` với contract message rõ ràng.
2. Tái sử dụng native runner/Anthropic Messages transport hiện có; không tạo agent loop thứ hai trong HTTP handler.
3. Resolve `gateway`, `model`, `effort`, `secret_ref` qua boundary server-side; không nhận endpoint, API key hay model override từ request.
4. Chạy runtime trong `.forgerust/tmp`, project/session-bound và FileService-bound.
5. Có test transport offline chứng minh message/model/effort, secret boundary, tool correlation và cleanup.
6. Giữ Admin token là authorization của ForgeRust; không truyền token này tới provider.

## 3. Contract HTTP bắt buộc

### Request

```http
POST /api/admin/agents/{id}/invoke
Authorization: Bearer <ForgeRust-admin-token>
Content-Type: application/json

{"message":"Đọc và giải thích fixture này"}
```

Quy tắc:

- Body chỉ có `message`; reject field tùy ý nếu API dùng strict deserialization.
- `message` phải là UTF-8, không rỗng sau trim và có bounded byte length trước khi chạy.
- Không nhận `api_key`, `token`, `gateway`, `endpoint`, `model`, `effort`, `project_id`, `root`, `prompt_history`, tool list hoặc run path.
- Admin Bearer token chỉ được middleware dùng để xác thực/authorize; tuyệt đối không đưa vào prompt, header upstream, secret resolver, log hoặc report.
- Profile phải `enabled = true`; profile bị disable hoặc không tồn tại phải fail trước provider admission.
- Response không được chứa secret, raw upstream headers, raw provider payload, raw tool input hoặc transcript không được redact.

### Response shape đề xuất

Với invoke synchronous, trả kết quả đã lọc sau khi runner terminal và cleanup hoàn tất. Nếu runner asynchronous, trả `202` với `invocation_id` và status/report chỉ lưu trong memory hoặc `.forgerust/tmp`, không thêm bảng runtime. Không được trả `200` chỉ vì đã tạo task.

HTTP status tối thiểu:

- `400`: JSON/message/field invalid;
- `401/403`: thiếu hoặc không đủ Admin authorization;
- `404`: profile không tồn tại;
- `409`: profile bị thay đổi/disable trước admission hoặc invocation key xung đột;
- `422`: gateway/model/effort/secret binding không hợp lệ;
- `502/504`: upstream/timeout đã được cleanup nhưng không có agent success;
- `500`: lỗi nội bộ đã redact.

## 4. Kiến trúc triển khai

### 4.1 Route và handler

Đăng ký route invoke trong cùng router Admin và cùng middleware `authenticate_with_app_state` + `require_role` như CRUD. Handler chỉ:

1. parse/validate request;
2. gọi service invoke;
3. map lỗi thành status đã lọc;
4. trả response.

Handler không được tự xây Messages payload, tự resolve secret, tự chạm filesystem hoặc tự tạo MCP/tool dispatcher.

### 4.2 Profile snapshot và registry

Tạo internal snapshot bất biến cho mỗi invocation:

```text
profile_id
profile_version
gateway_key
model
optional_effort
secret_ref
```

Snapshot phải được tạo trước admission và dùng xuyên suốt invocation. Nếu Admin sửa/xóa profile sau đó, invocation đang chạy không được đọc config mới giữa các lượt continuation. Disable/delete chỉ chặn admission mới; không tự hủy invocation đang chạy.

Tạo trait/service server-side, ví dụ:

```text
GatewayRegistry::resolve(gateway_key)
SecretStore::resolve(secret_ref, gateway_binding)
```

Registry phải trả protocol và endpoint đã cấu hình; client không được cung cấp URL tùy ý. Cần kiểm tra:

- gateway tồn tại trong allowlist;
- gateway bind đúng protocol;
- N6 Claude dùng `POST /v1/messages` và Anthropic Messages SSE;
- model thuộc allowlist của gateway;
- effort được gateway/model hỗ trợ, hoặc `None` thì omit;
- secret reference tồn tại, đúng scope gateway và chỉ được materialize trong transport boundary.

Nếu hệ thống chưa có production registry/secret store, tạo interface seam và test double chỉ trong test. Không coi `gateway` là URL và không coi `secret_ref` là API key.

### 4.3 Native transport và runner

Tái sử dụng transport/runner native hiện có. Đối chiếu với:

- `src/modules/agent/anthropic/tests.rs::transport` — loopback chỉ dành cho test;
- `src/cli/commands/agent_native.rs::execute_host_selected` — flow bind/run/cancel/cleanup đã có.

Không copy `execute_host_selected` vào HTTP handler và không dùng `tokio::signal::ctrl_c()` làm cancellation source cho request server. Server phải có request-owned cancellation token/owner, revoke trước drain, await dispatcher/transport và cleanup guard.

N6 protocol lock:

- Claude native: `POST /v1/messages`;
- dùng `model` từ profile snapshot;
- `effort` chỉ serialize khi policy/transport hỗ trợ;
- không thêm `/v1/responses`, Codex adapter, ACP fallback hoặc retry trong R2;
- HTTP 200 không phải bằng chứng agent thành công: phải decode SSE, correlate tool call/result và nhận terminal evidence.

## 5. Message và token boundary

### Message

- Map `message` thành user message duy nhất của invocation theo Messages API contract.
- Không nối secret, Admin token, database record hoặc filesystem path vào message.
- Nếu agent cần project context, lấy qua binding/session/FileService, không nhận root tùy ý từ client.
- Giới hạn kích thước input trước khi tạo workspace/provider request.

### Token/secret

- `Authorization: Bearer` của request chỉ xác thực ForgeRust.
- `secret_ref` chỉ là lookup key. Secret store trả API key trong memory cho transport; không serialize ra `AgentProfileResponse`.
- API key không được ghi DB, `.forgerust/tmp`, tracing, error string, test report hoặc provider result.
- Không log toàn bộ request headers. Nếu test cần chứng minh header, dùng sentinel in-memory và assertion rằng sentinel không xuất hiện trong output/log.
- Không gọi provider probe trong CRUD hoặc trước khi mọi admission/cleanup ownership đã sẵn sàng.

## 6. Runtime và cleanup

Mỗi invocation tạo workspace riêng dưới:

```text
.forgerust/tmp/native-invoke/<invocation_id>/
```

Yêu cầu:

- `invocation_id` do server tạo, không lấy nguyên từ client làm path;
- project/session binding được kiểm tra trước tool dispatch;
- đọc/ghi file qua FileService và overlay, không dùng `std::fs` trực tiếp cho project data;
- agent không có quyền `edit_commit` tự động; nếu có staged edit thì chỉ đọc lại/verify rồi discard theo policy;
- cleanup guard luôn chạy khi success, error, timeout, client disconnect hoặc panic boundary;
- cancellation: revoke trước drain, invocation-specific receipt, giữ `Unconfirmed` nếu thiếu termination evidence;
- không tự retry sau process restart và không biến disconnect thành `LIVE_PASS`.

Runtime report nếu cần chỉ là report redact trong `.forgerust/tmp`, bounded size/retention. Không tạo `agent_runs` hoặc bảng runtime.

## 7. Offline test transport

Tạo test-only transport seam dựa trên Anthropic Messages SSE hợp lệ:

1. trả text delta thật;
2. phát `tool_use`;
3. nhận request continuation có `tool_result` đúng invocation/tool id;
4. trả terminal `end_turn`;
5. có fixture pending để test cancellation sau text delta hoặc khi RPC đang chạy.

Test transport:

- không được bật bằng biến môi trường production thông thường;
- không thay đổi production endpoint/auth/decoder/model policy;
- không được dùng làm first-party/gateway live evidence;
- phải assert request không chứa Admin token và API key chỉ xuất hiện ở transport boundary.

## 8. Test bắt buộc

### Invoke admission

- non-Admin `401/403`;
- profile missing/disabled `404/409` và provider request count `0`;
- invalid message/oversized body `400` và request count `0`;
- unknown gateway, unsupported protocol, model mismatch, effort mismatch, missing secret hoặc wrong secret scope fail closed và request count `0`;
- client không thể override gateway/model/effort/endpoint/secret;
- profile update/delete sau snapshot không đổi config invocation hiện tại.

### Provider/runner

- fake Anthropic SSE text delta + `end_turn` trả kết quả đúng;
- tool call/result correlation đúng, không nhận tool result của invocation khác;
- request payload dùng đúng model và optional effort;
- test kiểm tra Admin token không đi upstream;
- malformed SSE, upstream error, timeout, client disconnect đều cleanup và không trả success;
- cancellation thực sự revoke trước drain; thiếu trusted receipt thì `Unconfirmed`.

### CRUD regression

- response list/get/create/update không lộ `secret_ref`;
- pagination vẫn bounded;
- stale version concurrent update chỉ một request thành công;
- CRUD provider request count bằng `0`;
- migration disposable `up -> read/write -> down -> up`;
- ACP route hiện tại không bị thay đổi.

## 9. Validation và báo cáo

Chỉ chạy targeted validation:

```text
cargo fmt --all --check
cargo check --bin forgerust-server
cargo test --test <agent-profile-crud> -- --test-threads=1
cargo test --test <agent-profile-invoke-offline> -- --test-threads=1
cargo test --lib <changed-agent-module> -- --test-threads=1
git diff --check
```

Báo cáo phải tách `PASS`, `FAIL`, `IGNORED`, `NOT RUN`. Không chạy full suite, Remote CI hoặc provider live mặc định. Không dùng `cargo check` để thay cho integration evidence.

## 10. Không làm trong R2

- Không gọi provider live hoặc tiêu ngân sách thật.
- Không thêm Codex/Responses.
- Không dùng ACP làm fallback.
- Không thêm bảng runtime.
- Không thêm `max_*`, `run_timeout_seconds` hoặc cost fields vào bảng `agents`.
- Không cho client truyền URL/API key/model/effort để bypass profile.
- Không commit/push hoặc thay đổi tài liệu report ngoài phạm vi coder được giao nếu chưa có yêu cầu.

## 11. Trạng thái sau R2

R2 chỉ được xem là hoàn tất khi có:

- route `/invoke` chạy qua middleware Admin;
- profile snapshot + gateway/secret registry boundary;
- native Messages transport được gọi qua runner hiện có;
- offline tool-use, message/model/effort/token và cleanup tests pass;
- CRUD regression vẫn pass;
- không có provider request live.

Sau R2 vẫn còn riêng acceptance-runs N6, owner consent packet, live gateway/quota verification và bốn ca A/B/C-SSE/C-RPC. Khi chưa có các bằng chứng đó, trạng thái vẫn là `N6: PARTIAL`.
