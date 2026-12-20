# Phase N6 — Revision 15: Xác minh provider và consent live

## Trạng thái đầu vào

Theo báo cáo R14, authentication operator đã được gỡ đúng boundary: token mới xác thực thành công, production `ReadOnly/Staged` preflight và cleanup đều PASS. R14 vẫn `PARTIAL`: A/B/C-SSE/C-RPC chưa chạy, provider requests vẫn `0`, và `preflight-only-quota-unverified` chưa phải bằng chứng hard quota upstream.

Pin preflight gần nhất chỉ là đầu vào tham khảo, không tự cấp phép live:

- Run: `083a64d6-7878-4487-b414-43c78b815b81`.
- Binary SHA: `sha256:2fe27b5564a9ff1870f7855733b32b73723cba92828e92f1606683444275aa52`.
- Source inventory SHA: `sha256:a25c01d9b4fd71f90fb523f84f34f7eea23c354c1047ee2ac205e3a2336ed943`.
- Fingerprint này là fingerprint preflight; phải tạo packet/fingerprint mới cho live.

## Mục tiêu R15

1. Xác minh bằng chứng provider contract và upstream hard quota mà không gửi request thăm dò ngoài consent.
2. Tạo live packet bất biến gắn binary/source/config, gateway/model, Anthropic Messages `/v1/messages`, synthetic scope, request/token/time caps, budget, quota reference và expiry.
3. Chạy preflight no-provider cuối cùng, rồi chỉ chạy A/B/C-SSE/C-RPC sau exact operator approval.
4. Báo cáo từng ca độc lập, giữ `NOT VERIFIED`/`Unconfirmed` khi thiếu evidence; không biến preflight hoặc local policy validation thành live PASS.

## Phần coder triển khai

### 1. Provider contract gate

- Kiểm tra cấu hình đã resolve đúng `POST /v1/messages`, `anthropic-version: 2023-06-01`, model allowlist và auth mode được phép; redact endpoint/header/credential trong report.
- Không dùng HTTP probe để suy protocol hoặc quota. Contract evidence phải đến từ tài liệu/configuration được owner xác nhận hoặc dry-run được consent rõ ràng.
- Nếu gateway thực tế chỉ cung cấp `/v1/responses`, dừng với `BLOCKED: protocol mismatch`; không thêm Responses adapter vào N6, không fallback ACP.

### 2. Quota/budget gate

- Bổ sung/giữ validator yêu cầu upstream hard-quota reference có scope rõ: credential/tenant, model, time window, currency/unit, request/token limit và expiry.
- Phân biệt ba trạng thái: `preflight-only`, `operator-approved-budget`, `upstream-quota-verified`. Không map reference placeholder hoặc local cap thành quota verified.
- `request_count=null`, cost chưa biết, quota hết hạn hoặc không khớp packet phải giữ `NOT VERIFIED` và chặn trước provider.
- Không log giá trị bí mật, billing identifier nhạy cảm, raw URL, header, prompt, source, transcript hoặc raw payload.

### 3. Packet và approval

- Rehash binary/source inventory thực chạy sau build và trước từng ca; nếu pin/config/fixture thay đổi, tạo packet mới.
- Packet phải bind policy/operator fingerprint, binary/source SHA, gateway/model/protocol, synthetic request scope, quota reference, max cost microUSD, request/token/timeout/cleanup caps và expiry.
- Operator xem packet thực tế và nhập đúng `APPROVE <fingerprint> <max_cost_microusd>`. Không reuse fingerprint preflight hoặc approval cũ.
- Giữ một attempt cho mỗi scenario, tối đa 4 HTTP requests/scenario kể cả continuation và 16 toàn run, 4096 output tokens/request, 15 giây request/turn, 5 giây cleanup/owner, 30 giây child wall. Không diễn giải một attempt thành một HTTP request.

### 4. Live scenario runner

- Chạy A, B, C-SSE và C-RPC như bốn invocation độc lập qua runner production; không child thủ công, retry, redirect, fallback hay test hold seam.
- A phải có tool/result correlation đúng invocation, `code_search`, `code_read` checksum/symbol, ranged `file_read`, semantic verdict, terminal evidence và cleanup.
- B phải có stage/readback overlay, không commit/publish, receipt đúng entry/session/owner, `Absent` sau discard và disk snapshot độc lập không đổi.
- C-SSE phải có real text delta trước signal, revoke-before-drain, không `end_turn`, trusted terminal evidence và cleanup.
- C-RPC phải chứng minh admission của invocation đang chạy, revoke-before-drain và receipt sau dispatcher termination hoặc trusted prevention of admission. Race/missing receipt/cleanup giữ `Unconfirmed`.
- Sau từng ca phải await supervisor, process, session, pool và fixture cleanup; lỗi cleanup chặn ca tiếp theo.

## Phần cần owner hỗ trợ

Báo owner/runtime trước khi chạy live nếu thiếu một mục sau:

- Tài liệu hoặc cấu hình được owner xác nhận về gateway HTTPS, model allowlist và `POST /v1/messages`.
- Upstream hard-quota reference có scope, expiry, currency/unit và limit; budget live tối đa được duyệt.
- Consent packet: synthetic contents, số request tối đa, token cap, timeout, cleanup deadline, model, gateway, binary/source SHA và thời điểm hết hạn.
- Quyền tạo fixture disposable hoặc runtime process-group/private IPC nếu khác môi trường preflight.

Khi báo blocker, ghi `file:line`/symbol hoặc gate name, diagnostic đã redacted, evidence đã có, quyết định owner cần chốt, phần owner cần đặt/triển khai và targeted check xác nhận. Không yêu cầu API key/JWT/password qua chat; owner đặt secret qua host config/secret store.

## Quy trình thực thi và dừng

1. Owner xác nhận protocol/quota/budget/consent ngoài chat.
2. Coder chạy preflight no-provider với artifact/config/inventory thực tế; mọi mismatch dừng trước provider.
3. Operator xem packet mới và nhập exact approval.
4. Runner chạy từng ca một lần; ghi evidence đã redacted riêng từng ca.
5. Thiếu provider contract, trusted quota, receipt, cleanup, request count hoặc cost evidence thì báo `NOT VERIFIED`/`Unconfirmed`, không retry.
6. Chỉ nâng N6 khỏi `PARTIAL` khi A/B/C-SSE/C-RPC đều có trusted live evidence trên đúng binary/source pin và quota/billing evidence đủ scope. File này là kế hoạch, không phải consent live hay báo cáo đã chạy.

## Validation giới hạn

Chỉ chạy targeted tests cho packet/quota/protocol/runner/reducer và các boundary bị sửa; `cargo check --bin forgerust`, `cargo fmt --all --check`, `git diff --check` nếu cần. Không full suite, Remote CI, install CLI, commit/push hoặc provider live nếu chưa có consent rõ ràng. Không sửa ACP, thêm Anthropic/Codex Responses vào N6 hoặc nới auth/permission để làm xanh báo cáo.
