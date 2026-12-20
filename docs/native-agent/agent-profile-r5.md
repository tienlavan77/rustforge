# Agent profile R5 — Hướng dẫn sửa tiếp theo
# Agent profile R5 — Coder implementation guidance

Ngày: 2026-12-15  
Đầu vào: `docs/native-agent/agent-profile-r4-rp.md`  
Kế hoạch trước: `docs/native-agent/agent-profile-r4.md`

## 1. Kết luận review R4

**R4 hiện tại: PARTIAL — text-only execution đã được khôi phục, nhưng native agent flow chưa hoàn tất.**

R4 đã loại bỏ stub `ServiceUnavailable` khỏi đường đi hợp lệ và đã chạy `TurnRunner` + Anthropic Messages transport. Tuy nhiên `execute()` hiện khởi tạo `TurnRunner::text_only()`, nên tool call không thể đi qua `NativeBridge`, MCP dispatcher, FileService hoặc overlay. Vì vậy chưa thể gọi đây là agent thực thi đầy đủ.

Trạng thái phải giữ tách biệt:

```text
R2 offline checkpoint: ACCEPTED
R4 text-only offline path: VERIFIED
R5 native tool/overlay path: BLOCKED until integrated and tested
R5 lifecycle/integration evidence: PARTIAL
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Không được chuyển thành `R5 PASS OFFLINE` chỉ vì compile, 4 HTTP transport tests, 8 native contract tests hoặc 1 packet test đã PASS.

## 2. Blocker P0 — nối native tool loop thật

### 2.1 Không dùng `text_only()` cho agent profile

Trong `src/modules/agent_profiles/invoke.rs::execute`, thay vì hard-code `TurnRunner::text_only()`, coder phải dùng runner/configuration có khả năng xử lý tool use của native agent hiện có.

Không được tự viết một tool loop thứ hai trong `agent_profiles`. Hãy tái sử dụng native orchestration/transport hiện có để giữ cùng semantics correlation, cancellation, budgets, redaction và terminal evidence.

Luồng bắt buộc:

```text
profile snapshot
  -> GatewayRegistry + SecretStore
  -> Anthropic Messages /v1/messages
  -> SSE decoder
  -> TurnRunner/native orchestrator
  -> tool_use
  -> BoundMcpSession + production MCP dispatcher
  -> FileService/index/overlay
  -> tool_result
  -> cùng conversation tiếp tục
  -> end_turn
  -> cleanup
```

Claude vẫn chỉ dùng Anthropic Messages. Không thêm `/v1/responses`, Codex adapter, ACP fallback, Claude Code CLI hoặc endpoint do client cung cấp.

### 2.2 Tool boundary

Tool input/output phải đi qua production boundary, không gọi trực tiếp filesystem hoặc fake dispatcher trong integration test:

- project/session binding được tạo trước tool execution;
- `BoundMcpSession` giữ đúng actor/project scope;
- dispatcher chỉ expose tools được phép;
- FileService chịu trách nhiệm read/write/delete và root confinement;
- overlay mutation được publish/discard đúng lifecycle;
- tool result được correlate với đúng `tool_use_id`;
- tool error được trả lại trong cùng turn, không biến thành success;
- external discovery/host access vẫn bị deny theo policy;
- không đưa raw tool payload, secret hoặc private project data vào response/report.

### 2.3 Conversation continuation

Phải chứng minh continuation bằng test loopback Anthropic Messages:

1. server gửi text delta;
2. server gửi `tool_use` có `tool_use_id`;
3. native orchestrator gọi đúng MCP tool;
4. tool result được đưa vào request tiếp theo của cùng conversation;
5. transport nhận `end_turn`;
6. response chỉ chứa output đã redact;
7. invocation/session/overlay cleanup hoàn tất.

Không chấp nhận test chỉ kiểm tra event count, TCP EOF hoặc `tool_use` parse mà không chứng minh tool được thực thi qua production dispatcher và result quay lại provider conversation.

## 3. Blocker P0 — phục hồi regression tests R2

Report R4 xác nhận `agent_profiles/tests.rs` vẫn chỉ còn packet fixture. Coder phải phục hồi test cũ hoặc tái tạo tương đương qua production path, không xóa capability để làm suite xanh.

Bộ tối thiểu cần có:

- CRUD agent không gọi provider;
- valid `/invoke` text flow;
- `tool_use`/`tool_result` continuation;
- FileService read/write qua project root;
- overlay commit/discard;
- project/session binding và actor authorization;
- malformed SSE;
- upstream error/redirect/timeout/disconnect;
- cancellation sau text delta và trong tool call;
- dropped HTTP future giữ retained cleanup;
- secret echo không lộ credential/Admin Bearer;
- runtime không tạo database record ngoài profile/fixture metadata được phép.

Mỗi test phải chỉ rõ evidence: provider request count, tool invocation/correlation, overlay state, cleanup state và terminal status. Không ghi raw key, raw header, raw prompt hoặc raw transcript.

## 4. P1 — lifecycle integration thật

### 4.1 `InvokeRuntime` ownership

R4 mới xác nhận `execute` text flow, chưa chứng minh retained cleanup. Coder phải nối invocation task với registry hiện có:

1. tạo invocation ID và owned disposable root trước admission;
2. register retained task trước khi HTTP future có thể drop;
3. client disconnect gửi revoke trước drain;
4. runner chờ provider/tool/RPC termination;
5. close/discard overlay và session;
6. cleanup project/workspace chỉ trong ownership scope;
7. release semaphore sau cleanup;
8. thiếu receipt hoặc termination evidence giữ `Unconfirmed`.

Không gọi `execute()` trực tiếp trong unit test để tuyên bố lifecycle PASS nếu route/runtime path chưa được exercise.

### 4.2 Client abort và shutdown

Thêm HTTP integration tests dùng client abort thật:

- abort sau text delta;
- abort khi đang chờ tool result;
- future handler bị drop nhưng retained task vẫn cleanup;
- server shutdown khi SSE/RPC còn pending;
- shutdown gate từ chối invocation mới;
- drain đúng `AppState`/runtime, không chạm task process khác;
- timeout không release permit sớm;
- timeout thiếu termination evidence báo `Unconfirmed`.

Không dùng process-global `ctrl_c()` để đại diện cho client disconnect. Không coi TCP EOF hoặc `JoinHandle` completion đơn lẻ là trusted cleanup proof.

## 5. P1 — acceptance route integration

R4 report xác nhận packet matrix nhưng chưa có disposable MariaDB HTTP integration. Coder cần kiểm tra route thật:

```http
POST /api/admin/agents/{id}/acceptance-runs
Authorization: Bearer <ForgeRust-admin-token>
Content-Type: application/json

{"packet_fingerprint":"...","idempotency_key":"..."}
```

Test phải chứng minh:

- non-Admin bị từ chối;
- body không nhận prompt, endpoint, model, secret hoặc upstream headers;
- packet missing/expired/version mismatch/not approved không tạo provider request;
- valid packet + đúng approval ghi ownership/admission marker nguyên tử trước `202`;
- cùng packet + cùng idempotency key trả cùng run identity và không spawn duplicate;
- key khác không bypass approval hoặc expiry;
- restart không tự retry;
- acceptance preparation không tự gọi provider;
- response không lộ packet internals, secret hoặc raw runtime data.

Nếu acceptance route hiện chỉ là service/unit fixture, phải thêm router + database + auth integration trước khi tuyên bố route PASS.

## 6. P1 — deployment binding và protocol guard

Giữ các boundary đã có trong R4 và mở rộng evidence:

- profile `gateway` chỉ là server-side registry key;
- endpoint/path/protocol không đến từ client;
- protocol phải là `anthropic-messages` với fixed `/v1/messages`;
- model/effort phải nằm allowlist của gateway;
- SecretStore resolve sau validation và không fallback Admin Bearer;
- TLS/redirect policy được enforce;
- loopback transport chỉ compile/test seam;
- configuration được snapshot cho invocation;
- profile update/delete sau admission không đổi snapshot đang chạy.

Test no-provider cần đếm request upstream bằng 0 cho mọi lỗi trước admission. Test sentinel cần chứng minh key chỉ hiện ở expected `x-api-key`, không xuất hiện trong logs/reports/responses.

## 7. P1 — rustfmt và source integrity

R4 vẫn có `cargo fmt --all --check` FAIL ở handler/packet/service. Coder phải:

- chạy rustfmt trên các file native-agent liên quan;
- kiểm tra không còn fragment ngoài Rust, unclosed delimiter hoặc dead test replacement;
- giữ bilingual module/function documentation;
- không format hoặc sửa không liên quan ngoài scope nếu làm tăng diff khó review;
- rà lại `git diff --check` và source checksum sau edit.

`cargo check` PASS không thay thế rustfmt, integration test hoặc production-path evidence.

## 8. Validation bắt buộc R5

Chạy targeted, không gọi provider live và không dùng credential thật:

```text
cargo fmt --all --check
CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo check --all-targets
CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo test --lib modules::agent_profiles::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo test --lib modules::agent::anthropic::tests::http_ --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo test --lib modules::agent::tests --no-fail-fast -- --test-threads=1
CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo test --test native_acceptance_harness --no-fail-fast -- --test-threads=1
git diff --check
```

Nếu test harness cần MariaDB hoặc build lock, ghi chính xác `BLOCKED/NOT RUN`, dùng target directory riêng và không dừng/xóa process không do coder khởi chạy.

Báo cáo tách riêng:

```text
PASS
FAIL
NOT RUN
BLOCKED
```

Local/loopback evidence không phải provider live evidence; baseline commit cũ không xác nhận code commit mới.

## 9. Tiêu chí hoàn tất R5

R5 chỉ đạt `PASS OFFLINE` khi đồng thời có:

- native `/invoke` chạy được text và tool continuation qua production MCP/FileService/overlay boundary;
- tool result correlate đúng `tool_use_id` và quay lại cùng Messages conversation;
- R2 regression tests được phục hồi/tái tạo và PASS;
- client abort, dropped future và server shutdown có retained cleanup evidence;
- acceptance route có router/auth/database integration và no-provider matrix;
- GatewayRegistry/SecretStore/protocol/model/effort validation fail closed;
- rustfmt, targeted tests và diff check PASS;
- không lộ secret/Admin token/raw transcript;
- không lưu runtime executions vào database.

R5 `PASS OFFLINE` vẫn chỉ là checkpoint kỹ thuật:

```text
R2 offline: ACCEPTED
R5 offline implementation: PASS hoặc PARTIAL
Live provider acceptance: NOT RUN
N6: PARTIAL
```

Chỉ owner-approved packet + gateway thật + secret binding thật + acceptance độc lập mới có thể mở đánh giá live. Không tự chuyển trạng thái sang `LIVE_PASS`.

## 10. Owner input trước live

Coder không tự đoán:

1. gateway key và endpoint deployment;
2. xác nhận gateway hỗ trợ Anthropic Messages `/v1/messages`;
3. model/effort allowlist;
4. SecretStore adapter, `secret_ref` và runtime permission;
5. quota/request/token/time cap;
6. approved binary/source/config fingerprint;
7. disposable project/root/actor scope;
8. Admin identity/RBAC và rotation policy;
9. cleanup escalation khi provider không trả trusted termination evidence.

Thiếu bất kỳ mục bắt buộc nào: `READY_FOR_OPERATOR` hoặc `BLOCKED`, không gọi provider.
