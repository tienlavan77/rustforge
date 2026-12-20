# Phase N6 — Revision 18: Nối readiness gate vào production runner

## Trạng thái đầu vào

Theo `revision-17-rp.md`, R17 đã hoàn tất readiness reducer ở mức targeted và đạt `READY_FOR_OPERATOR` ở mức code gate. Tuy nhiên module gate chưa được nối vào production runner. Packet live mới chưa tạo; gateway/model, Anthropic Messages `/v1/messages`, upstream hard-quota/billing và exact operator consent chưa verified.

N6 vẫn `PARTIAL`. Không được hiểu `READY_FOR_OPERATOR` là approval hoặc live evidence.

## Mục tiêu R18

1. Nối `validate_ready` vào đúng production runner boundary mà không thay đổi ACP hoặc native provider contract.
2. Đảm bảo mọi provider call đều bị chặn nếu thiếu readiness, exact approval, protocol, quota, artifact binding hoặc cleanup plan.
3. Chứng minh no-provider fail-closed bằng targeted tests và preflight thật.
4. Giữ live execution ngoài phạm vi cho đến khi owner cung cấp consent và evidence đủ scope.

## Hướng dẫn code

### 1. Map production call path trước khi sửa

Dùng `code_search → code_read(expected_sha256)` để định vị:

- native CLI dispatch;
- provider factory/Anthropic Messages transport;
- runner/orchestrator trước request đầu tiên;
- `readiness::validate_ready` và provenance validator;
- approval/quota/config binding;
- collector, cleanup và owner lifecycle.

Không sửa bằng cách thêm route/debug flag riêng. Gate phải nằm ngay trước provider admission, sau khi session/project/fixture binding và packet validation hoàn tất.

### 2. Nối gate theo thứ tự fail-closed

Production runner phải thực hiện thứ tự:

1. xác thực operator/session/project/fixture;
2. rehash binary/source/config và tạo hoặc đọc packet bất biến;
3. chạy `validate_ready` với `provider_contacted=false`, request count `0`;
4. yêu cầu exact approval bind fingerprint, caps, gateway/model/protocol, quota và expiry;
5. chỉ sau khi approval hợp lệ mới cho phép provider admission;
6. khởi tạo collector/cleanup ownership trước request;
7. cập nhật lifecycle status theo evidence thực tế.

Mọi lỗi trước provider phải trả `BLOCKED`, `NOT_VERIFIED` hoặc mã lỗi typed tương ứng và không tạo HTTP request. Không nuốt lỗi, không biến `None` thành default approval, không dùng preflight PASS để tự approve.

### 3. Giữ contract provider và ACP

- Native Claude tiếp tục dùng Anthropic Messages `POST /v1/messages`.
- Không thêm `/v1/responses` vào N6; nếu gateway không hỗ trợ Messages, trả `BLOCKED: protocol mismatch`.
- Không fallback ACP, không retry/redirect/provider probe và không đọc credential từ log/CLI output.
- `claude`/`codex` ACP routes phải giữ nguyên behavior.
- Không bật test transport hoặc hold seam trong production configuration.

### 4. Evidence và cleanup

Trước provider admission phải có owner cleanup plan. Sau mỗi attempt, dù thành công hay lỗi:

- await child/session/pool cleanup;
- correlate run, packet, fixture, invocation và receipt;
- giữ `Unconfirmed` nếu revoke/termination/receipt không có trusted evidence;
- không coi TCP EOF, child exit, event count hoặc `session_closed` là đủ.

Redacted report chỉ lưu status, hashes, IDs không nhạy cảm, request count, bounded cost/quota result và diagnostic code. Không lưu prompt, source, raw payload, transcript, token hoặc secret header.

### 5. Targeted test matrix

Bổ sung tests cho production runner/gate:

- missing report/packet → no provider request;
- binary/source/config fingerprint mismatch → no provider request;
- wrong protocol (`/v1/responses`) → `PROTOCOL_MISMATCH`, no request;
- missing/expired/mismatched approval → no request;
- missing hard-quota or budget cap → no request;
- valid readiness but no approval → `READY_FOR_OPERATOR`, no request;
- provider admission only after exact approval;
- cleanup failure or missing receipt → `NOT_VERIFIED`/`Unconfirmed`, never `LIVE_PASS`;
- existing ACP route behavior unchanged.

Tests phải dùng synthetic/disposable fixtures và test-only transport nếu cần; không dùng test seam để tuyên bố live evidence.

### 6. Owner cần hỗ trợ

Báo owner ngay nếu production runner thiếu:

- gateway/model confirmation và contract `/v1/messages`;
- hard-quota/billing reference có scope, đơn vị, expiry;
- exact operator approval cho packet mới;
- runtime secret store/operator JWT, process-group/IPC hoặc fixture access;
- điểm tích hợp provider admission/cleanup không thể truy cập từ native runner.

Thông báo phải ghi file/symbol, gate đã kiểm, evidence redacted, quyết định cần owner và targeted test nghiệm thu. Không xin credential qua chat. Owner nối access không đồng nghĩa với consent live.

## Validation và tiêu chí kết thúc

Chỉ chạy targeted tests cho runner gate, no-provider assertions, readiness/status transitions, packet/approval/quota binding, cleanup và ACP regression. Chạy thêm:

- `cargo check --bin forgerust`
- `cargo fmt --all --check`
- `git diff --check`

Không chạy full suite, Remote CI, provider live, install CLI, commit hoặc push mặc định.

R18 chỉ đạt `READY_FOR_OPERATOR` khi gate đã được nối vào production runner và no-provider fail-closed evidence PASS. N6 vẫn `PARTIAL` cho đến khi owner duyệt packet mới và có trusted live evidence độc lập cho A/B/C-SSE/C-RPC.
