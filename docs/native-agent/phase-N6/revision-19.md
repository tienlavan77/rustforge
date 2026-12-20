# Phase N6 — Revision 19: Chuẩn bị consent packet và live execution gate

## Trạng thái đầu vào

Theo `revision-18-rp.md`, R18 đã nối `EvidencePacket + readiness::validate_ready` vào production runner và chứng minh no-provider fail-closed bằng targeted production preflight. R18 đạt `READY_FOR_OPERATOR` ở mức readiness code gate, nhưng N6 vẫn `PARTIAL`.

Các điểm chưa được chứng minh:

- provider protocol/gateway/model thực tế chưa được owner xác nhận;
- upstream hard-quota và billing/cost chưa có evidence đủ scope, đơn vị và expiry;
- exact consent packet live chưa được tạo hoặc phê duyệt;
- R14 A vẫn `NOT_VERIFIED`, B/C-SSE/C-RPC vẫn `NOT_RUN`;
- chưa có trusted live evidence cho request, tool correlation, overlay, cancellation, receipt và cleanup.

Không dùng `READY_FOR_OPERATOR`, production preflight hoặc no-provider PASS để suy ra approval hay live PASS.

## Mục tiêu R19

1. Tạo packet live bất biến, có provenance đầy đủ và khác fingerprint dry-run/preflight.
2. Đưa toàn bộ điều kiện operator cần xác nhận vào một consent record fail-closed.
3. Kiểm tra live runner từ packet validation đến approval callback mà chưa gửi provider request nếu consent chưa hợp lệ.
4. Chuẩn bị runner cho bốn attempt độc lập: A, B, C-SSE và C-RPC.
5. Chỉ chuyển sang execution sau khi owner xác nhận protocol, quota, budget và exact consent; không tự gọi provider.

## Hướng dẫn code

### 1. Xác định boundary trước khi chỉnh sửa

Dùng quy trình bắt buộc:

`code_search → code_read(path, symbol, expected_sha256) → hiểu boundary → sửa → code_search → code_read`

Định vị lại:

- `live_runner::job` và điểm gọi provider admission;
- `EvidencePacket`, provenance validator và `readiness::validate_ready`;
- kiểu approval/consent và callback của operator;
- transport Anthropic Messages;
- collector, invocation receipt, cancellation và cleanup;
- test production preflight hiện có của R18.

Không tạo route/debug endpoint mới để thu evidence. Không đưa credential, prompt, source, raw payload hoặc transcript vào packet.

### 2. Thiết kế packet live bất biến

Packet phải bind tối thiểu:

- run ID và scenario ID;
- binary SHA, source inventory SHA và config SHA;
- project/fixture IDs disposable, root confinement và actor/operator identity đã xác thực;
- gateway/model đã được owner xác nhận;
- protocol chính xác `POST /v1/messages`, API version và transport policy;
- request cap từng scenario/toàn run, output-token cap, timeout, cleanup deadline;
- hard-quota reference gồm scope, đơn vị, giới hạn, expiry và nguồn xác nhận;
- max cost/budget được duyệt;
- packet expiry và nonce/fingerprint;
- trạng thái ban đầu `NOT_RUN`, request count `0`, cleanup plan và redaction policy.

Tạo packet mới cho live. Không reuse fingerprint R14/R16/R17 hoặc packet preflight. Sau khi tạo, rehash và từ chối mọi mutation; approval phải bind toàn bộ fingerprint/caps/expiry, không bind chỉ run ID.

### 3. Consent reducer fail-closed

Bổ sung hoặc hoàn thiện reducer để phân biệt:

- `READY_FOR_OPERATOR`: packet hợp lệ, chưa có approval;
- `APPROVED`: exact approval hợp lệ, chưa có request;
- `BLOCKED`: sai protocol, quota, budget, fingerprint, expiry hoặc identity;
- `NOT_VERIFIED`: thiếu evidence sau attempt;
- `UNCONFIRMED`: termination/revoke/receipt không chứng minh được;
- `LIVE_PASS`: chỉ sau khi scenario evidence và cleanup đầy đủ.

Điều kiện `APPROVED` phải kiểm tra đồng thời:

1. exact packet fingerprint;
2. operator identity và issuer hợp lệ;
3. gateway/model/protocol `/v1/messages`;
4. quota reference và budget có scope/expiry;
5. request/token/timeout caps;
6. binary/source/config SHA;
7. approval chưa hết hạn và chưa bị revoke.

Không có default approval, không dùng biến môi trường tùy ý để bypass, không coi actor ID hoặc test issuer là consent live.

### 4. No-provider approval boundary

Giữ production preflight no-provider trước approval. Thêm targeted tests chứng minh:

- thiếu packet → không gọi provider;
- fingerprint đổi sau approval → `PROVENANCE_MISMATCH`, không request;
- protocol `/v1/responses` → `PROTOCOL_MISMATCH`, không request;
- quota/budget thiếu hoặc hết hạn → `BLOCKED`, không request;
- approval bind sai caps/model/expiry → không request;
- packet hợp lệ nhưng chưa approval → `READY_FOR_OPERATOR`, không request;
- exact approval hợp lệ mới được admission.

Test có thể dùng synthetic/disposable fixture và test-only transport ở boundary test, nhưng không được báo cáo test transport là provider live evidence.

### 5. Chuẩn bị bốn scenario độc lập

Mỗi scenario dùng fixture/run scope riêng, một attempt, không retry:

- **A — search/read/explain:** xác minh tool/result correlation, project binding, symbol checksum, range và semantic facts; report bounded, không raw transcript.
- **B — overlay:** stage → readback từ overlay → close/discard → xác nhận `Absent` → đọc disk qua FileService và so sánh snapshot độc lập.
- **C-SSE:** nhận text delta thật → signal → revoke trước drain → receipt/`Unconfirmed` → session/pool cleanup.
- **C-RPC:** RPC đang chạy phải có invocation-specific admission, revoke-before-drain và trusted termination receipt; không suy từ C-SSE.

Mỗi case phải ghi request count/cost evidence, terminal status, cleanup owner và correlation IDs redacted. Thiếu evidence thì giữ `NOT_VERIFIED` hoặc `UNCONFIRMED`.

### 6. Owner cần hỗ trợ

Báo owner cụ thể nếu thiếu:

- xác nhận gateway/model và hỗ trợ `POST /v1/messages`;
- hard-quota/billing reference có scope, đơn vị, expiry;
- exact approval cho packet fingerprint mới;
- runtime secret store/operator issuer, process-group/IPC hoặc fixture permission;
- quyền xem cost/request evidence sau run.

Thông báo phải nêu `file:line` hoặc symbol, gate đã kiểm, evidence redacted, quyết định owner cần chốt, phần owner cần triển khai và targeted test nghiệm thu. Không gửi API key, JWT, raw header hay private payload qua chat. Owner hỗ trợ runtime không đồng nghĩa với việc đã duyệt live.

## Validation và tiêu chí kết thúc

Chỉ chạy targeted validation cho packet immutability, consent reducer, no-provider boundary, protocol/quota/expiry mismatch, approval binding, cleanup transitions và ACP regression. Chạy thêm:

- `cargo check --bin forgerust`
- `cargo fmt --all --check`
- `git diff --check`

Không chạy full suite, Remote CI, provider live, install CLI, commit hoặc push mặc định. Nếu owner chưa cung cấp consent/quota/protocol, kết thúc ở `READY_FOR_OPERATOR` hoặc `BLOCKED`, không retry và không probe provider.

R19 chỉ hoàn tất readiness khi packet/consent boundary có targeted evidence PASS. N6 chỉ có thể nâng khỏi `PARTIAL` sau trusted live evidence độc lập cho A/B/C-SSE/C-RPC, request/cost evidence và cleanup/receipt đầy đủ.
