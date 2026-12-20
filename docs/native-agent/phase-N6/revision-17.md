# Phase N6 — Revision 17: Live-readiness gate sau provenance correction

## Trạng thái đầu vào

Theo `revision-16-rp.md`, R16 đã hoàn tất provenance/report correction và tạo `revision-15-rp.md` với trạng thái chính thức `NOT RUN/NOT VERIFIED`. R16 không có provider request.

N6 vẫn `PARTIAL` vì:

- R14 A: `NOT VERIFIED`.
- R14 B/C: `NOT RUN`.
- Upstream quota/billing: chưa verified.
- Protocol/gateway live: chưa có trusted evidence.
- R15 chỉ là retrospective report correction, không phải live acceptance.

## Mục tiêu R17

1. Dùng `ReportStatus` và `EvidencePacket` làm gate duy nhất trước live.
2. Tách rõ report correction, readiness/preflight và live acceptance.
3. Chuẩn bị một packet live mới, bất biến và có provenance đầy đủ; không reuse fingerprint của R14/R16 hoặc retrospective R15.
4. Chỉ cho phép runner tiến đến provider khi mọi điều kiện operator consent, protocol, quota và artifact binding đều PASS.

## Hướng dẫn code

### 1. Thêm live-readiness reducer fail-closed

Tạo reducer/validator bounded cho các trạng thái:

- `REPORT_CORRECTED`: report đã được sửa provenance nhưng chưa có live evidence.
- `PREPARING`: đang tạo packet, chưa được phép gọi provider.
- `READY_FOR_OPERATOR`: packet hợp lệ, chưa có exact approval.
- `APPROVED`: approval còn hạn và khớp fingerprint/caps.
- `LIVE_PASS` chỉ được sinh từ trusted live evidence của attempt hiện tại.
- `BLOCKED`, `NOT_VERIFIED`, `UNCONFIRMED` không được nâng tự động thành trạng thái cao hơn.

`REPORT_CORRECTED` và preflight PASS tuyệt đối không được map thành `APPROVED` hoặc `LIVE_PASS`.

### 2. Xây packet live mới

Packet phải bind tối thiểu:

- binary SHA và source-inventory SHA của artifact thực chạy;
- config/policy fingerprint đã redacted;
- gateway, model allowlist và Anthropic Messages `POST /v1/messages`;
- `anthropic-version: 2023-06-01` nếu contract yêu cầu;
- synthetic fixture/project/schema/root và actor binding;
- request/token/timeout/cleanup caps;
- hard-quota reference, đơn vị, scope, expiry;
- max cost được owner duyệt và approval expiry.

Nếu build, source, config, fixture, gateway, model, quota hoặc cap đổi thì tạo packet/fingerprint mới. Không reuse approval cũ.

### 3. Preflight không provider

Trước operator approval, kiểm tra:

- binary/source rehash;
- operator authentication và signed IPC;
- fixture ownership và cleanup plan;
- protocol/model/quota fields đã resolve nhưng không gửi HTTP;
- collector schema, redaction và request counter;
- process/session/pool cleanup readiness.

Preflight phải trả `provider_contacted=false`, request count `0`, và không được coi đây là live evidence.

### 4. Exact approval gate

Chỉ chấp nhận approval bind đồng thời với:

- packet fingerprint mới;
- binary/source/config SHA;
- gateway/model/protocol;
- max cost, request/token/time limits;
- operator identity và expiry.

Approval thiếu trường, hết hạn, mismatch hoặc không chứng minh hard quota phải chặn trước provider với `EVIDENCE_INCOMPLETE`/`BLOCKED`. Không xin credential qua chat và không ghi secret vào report.

### 5. Live scenario boundary

Sau approval, chạy A, B, C-SSE và C-RPC như bốn attempt độc lập, không retry, redirect, fallback ACP hoặc đổi `/v1/messages` sang `/v1/responses`.

- **A:** chứng minh `code_search`, `code_read` checksum/symbol, ranged `file_read`, semantic result và invocation/terminal/cleanup correlation.
- **B:** stage/readback overlay, không `edit_commit`, owner discard, `Absent`, disk snapshot không đổi và receipt đúng entry/session/owner.
- **C-SSE:** real text delta trước signal, signal/revoke trước drain, không `end_turn`, trusted cleanup.
- **C-RPC:** admission của invocation đang chạy, revoke-before-drain, receipt sau termination hoặc trusted prevention of admission; race/missing evidence giữ `Unconfirmed`.

Mỗi attempt phải ghi request count, terminal result, cost/quota evidence và cleanup status ở dạng redacted. Không lưu prompt, source, raw tool payload, transcript, token hoặc header bí mật.

### 6. Không nâng trạng thái khi thiếu evidence

- Provider request count không đồng nghĩa tool success.
- Child exit, TCP EOF, `session_closed` hoặc event count không tự chứng minh termination.
- Local budget marker không đồng nghĩa upstream quota.
- `NOT VERIFIED`/`Unconfirmed` phải được giữ nguyên nếu thiếu trusted provider, billing, receipt hoặc cleanup evidence.

## Phần cần owner hỗ trợ

Báo owner trước live nếu thiếu:

- gateway/model và xác nhận `POST /v1/messages`;
- hard-quota/billing reference có scope, đơn vị và expiry;
- exact consent cho packet mới, synthetic scope, max cost và caps;
- runtime secret store/operator JWT, fixture disposable, process-group hoặc IPC access;
- attestation cho binary/source inventory nếu artifact production không thể tự rehash.

Thông báo blocker phải nêu gate/file/symbol, evidence redacted, quyết định owner cần chốt, phần owner cần triển khai và targeted check nghiệm thu. Owner triển khai access không đồng nghĩa với consent live.

## Validation giới hạn

Chỉ chạy targeted tests cho reducer/status transitions, packet binding, quota/protocol gate, approval expiry/mismatch, request counter, redaction và cleanup. Chạy thêm `cargo check --bin forgerust`, `cargo fmt --all --check`, `git diff --check` nếu có thay đổi code.

Không chạy full suite, Remote CI, provider live, install CLI, commit hoặc push mặc định. Không gọi provider để kiểm tra readiness; live chỉ được phép sau exact operator approval ngoài chat.

## Tiêu chí kết thúc R17

R17 đạt một trong hai kết quả minh bạch:

1. `READY_FOR_OPERATOR` với packet mới, preflight no-provider PASS và toàn bộ blocker được liệt kê; hoặc
2. `BLOCKED/NOT_VERIFIED` với owner action cụ thể.

Chỉ sau đó mới có thể lập báo cáo live A/B/C-SSE/C-RPC. N6 không được nâng khỏi `PARTIAL` chỉ vì R16 provenance correction hoặc R17 preflight PASS.
