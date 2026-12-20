# Phase N6 — Revision 12: Runner nghiệm thu live có kiểm soát

## Trạng thái đầu vào

[Báo cáo R11](revision-11-rp.md) xác nhận authenticated issuer, signed owned-child IPC, production preflight và producer A/B đã có targeted evidence trên binary production. Khoảng trống còn lại là runner được ủy quyền để điều phối nghiệm thu provider thật A/B/C. Chưa có live provider request; N6 vẫn `PARTIAL`.

R12 không mở thêm protocol adapter, không thay ACP, không chuyển Claude sang `/v1/responses`, và không coi offline proof là live evidence. Mục tiêu là tạo đường chạy có kiểm soát; live chỉ chạy sau operator consent riêng.

## 1. Xác định runner và owner boundary trước khi code

- Dùng `code_search(include_related: true)` → `code_read` với checksum để truy supervisor/issuer/run scope, hidden child entry, native CLI dispatch, provider consent/policy, fixture provisioning, collector và cleanup. Sau sửa phải search/read lại symbol và caller/test; nếu index stale hoặc symbol không indexed, ghi bounded FileService fallback.
- Tìm command/entrypoint phù hợp trong native route hiện có. Ưu tiên một acceptance command/runner rõ ràng, không biến `agent run` thông thường thành live harness và không để model/prompt tự chọn schema, actor, endpoint, profile, budget hoặc quyền.
- **Báo owner ngay khi gặp boundary ngoài quyền coder:** gateway/model chưa được phê duyệt; thiếu `ProviderConsent` hoặc issuer runtime; không có quyền tạo schema/project/actor/root disposable; thiếu Unix process-group/IPC capability; thiếu migration/runtime config; hoặc cần quyết định policy live. Báo bằng mẫu: blocker, `file:line`/symbol, bằng chứng/lỗi, lựa chọn khuyến nghị, phần owner cần quyết định/triển khai, và test/acceptance sau khi gỡ. Không gửi token, API key, DB credential hoặc raw prompt qua chat.
- Owner hỗ trợ triển khai không thay cho operator consent. Nếu boundary chưa được owner chốt hoặc consent chưa có, chỉ triển khai preflight/dry-run và ghi `NOT READY`; không gọi gateway.

## 2. Thiết kế runner fail-closed

Runner phải nhận một cấu hình đã redacted/được host cấp và tạo plan bất biến trước khi spawn:

- binary path và SHA-256 chính xác;
- source/config manifest redacted;
- disposable schema/project/actor/root và fixture identity;
- authenticated principal, server-side actor mapping và profile;
- ca `A`, `B`, `C-SSE` hoặc `C-RPC`;
- Anthropic Messages gateway/model, `POST /v1/messages`, `anthropic-version: 2023-06-01`;
- maximum tokens, request count, wall-clock/request/cleanup deadlines và budget;
- provider consent/policy SHA, không chứa credential.

Validate plan trước side effect: không path ngoài root, project/schema không thuộc fixture owner, profile/mode sai, missing consent, binary SHA mismatch, endpoint/protocol mismatch, budget zero/invalid hoặc request cap vượt hạn đều dừng trước provider. Không lấy endpoint/model/credential từ model output, tool input, arbitrary env/argv hoặc child request. Credential chỉ được resolver nạp trong runtime secret store/host process và không vào argv/env/log/evidence.

Runner dùng `NativeIssuer` để cấp scope server-side và `NativeSupervisor` để spawn đúng binary production. Collector chỉ nhận child do runner sở hữu, đọc IPC evidence bounded, drain stdout/stderr đồng thời nhưng không parse chúng làm proof. Child exit, session/pool close và evidence lifecycle phải correlate cùng run/session/plan. Caller cancellation phải await supervisor shutdown/reap; cleanup fixture chạy trong finally/guard và không wildcard delete.

## 3. Fixture và preflight

1. Tạo tên schema/project/actor/root unique trong namespace disposable; root dưới `.forgerust/tmp`. Không dùng project 10, application schema/user, shared root hoặc dữ liệu riêng tư.
2. Seed source và metadata qua FileService; index qua parser/repository production path; chờ worker/index/publication đúng contract. Không insert symbol/graph trực tiếp bằng SQL. Giữ project_id ở mọi query/mutation.
3. Chạy preflight cho đúng profile A/B/C: binding actor/project/profile, catalog, contract, session/pool ownership, provider gate và cleanup. Preflight không gọi transport, không phát verdict A/B và không stage mutation thay cho B. Nếu preflight fail, cleanup rồi dừng.
4. Lưu chỉ manifest/checksum/IDs redacted cần cho correlation; không lưu source, prompt, raw tool payload/result, transcript, header hoặc credential. Snapshot disk chỉ giữ bounded checksum/expected metadata trong memory hoặc evidence redacted.

## 4. Ca A, B và C live

### A — search/read/explain

- Gọi provider đúng một lần theo consent; prompt synthetic yêu cầu agent dùng `code_search`, `code_read` với SHA và ranged `file_read`, sau đó giải thích dựa trên facts đã verify.
- Collector yêu cầu tool invocation/result correlation theo invocation, symbol SHA, range exact `[2,2]` one-based inclusive tại EOF, current/stale state và `truncated=false` theo contract. `read_pass` chỉ do verifier thật phát sau end_turn và session/pool cleanup; exit thành công là điều kiện bổ sung, không thay verdict.
- Nếu provider không dùng đúng tool, thiếu correlation/range/checksum hoặc evidence thiếu, ghi FAIL/NOT VERIFIED cụ thể. Không dùng text match/hash stdout/exit 0 để thay semantic proof.

### B — stage/readback/discard

- Gọi provider đúng một lần; agent phải stage qua overlay, đọc lại staged content bằng FileService, không gọi `edit_commit` và không publish.
- Kiểm staged readback đúng checksum/content/range, `EntryReceipt` đúng owner/project/workspace/session và sau close/discard chỉ chấp nhận terminal `Absent`. Snapshot disk trước/sau phải giống nhau qua FileService; `StillPresent`, foreign scope, missing receipt, permission/session/storage error không phải `Absent`.
- Cleanup và receipt phải được await dù assertion fail. Không rollback bằng cách giả lập cancellation; discard là lifecycle riêng.

### C — cancellation

- Chạy C-SSE riêng: chờ text delta thật, gửi signal hợp lệ cho child sở hữu, revoke theo ordering, drain và thu receipt/`Unconfirmed`, session/pool close. Không có `end_turn` trong acceptance hủy.
- Chạy C-RPC riêng khi tool operation đang chạy: receipt phải đúng invocation và chỉ phát sau dispatcher termination hoặc chứng minh admission bị ngăn; giữ `Unconfirmed` nếu thiếu trusted evidence. Không suy C-RPC từ C-SSE hoặc child kill test.
- Cancellation không là rollback. Nếu request kết thúc tự nhiên trước signal hoặc provider không tạo delta/tool admission theo ca, báo scenario không đạt thay vì ép verdict.

## 5. Consent, execution và báo cáo

Trước bất kỳ provider request nào, owner/operator phải duyệt rõ: gateway/host/model, synthetic data và request contents, `POST /v1/messages`, `anthropic-version`, token limit, request/ca/total cap, timeout/cleanup, max cost/budget, binary SHA và thời điểm hết hiệu lực. Approval không tự mở quyền khác hoặc cho phép retry. Nếu gateway chỉ cung cấp `/v1/responses`, dừng `BLOCKED: protocol mismatch` và tách adapter/workstream riêng.

Mỗi ca tối đa một attempt theo consent; không retry, fallback ACP hoặc đổi endpoint/model. Nếu provider/network/decoder lỗi, giữ evidence chưa xác nhận và báo nguyên nhân; không gửi lại tự động. Dọn scope/grant, process group, session/pool và fixture đúng owner; lỗi cleanup là lỗi nghiệm thu riêng.

Báo riêng:

- runner/preflight và binary SHA;
- consent fingerprint redacted, provider protocol và request count/cost;
- A, B, C-SSE, C-RPC với verdict/evidence lifecycle;
- provider/decoder/error/timeout;
- cleanup/reap và fixture deletion;
- local targeted tests, live runs và Remote CI.

Không đưa secrets/raw payload/source/transcript vào report. Không gộp `PASS targeted offline` với `PASS live`. Nếu runner chưa có, consent thiếu hoặc owner boundary chưa được giải quyết, ghi `NOT READY`/`BLOCKED` và giữ N6 `PARTIAL`.

## 6. Validation hẹp trước khi xin consent live

- Test unit/targeted cho plan validation, missing/expired/mismatched consent, protocol mismatch, budget/request cap, fixture project isolation, scope/replay, owned-child/IPC, collector bounds, cleanup-on-failure và no-provider preflight.
- Chạy binary production bằng test transport chỉ ở test-only path để kiểm wiring runner → supervisor → child → collector; không coi test transport là live evidence và không bật qua config production thường.
- Nếu sửa native runner/supervisor/provider boundary: chạy test hẹp liên quan, `cargo check --bin forgerust`, `cargo build --bin forgerust` khi cần pin artifact, format/check và `git diff --check`. Không full suite, Remote CI, DB-lock matrix, install CLI, commit/push mặc định.
- Chỉ sau targeted pass và owner/operator consent mới chạy live A/B/C. Báo pass/fail/ignored riêng; không tự retry.

**R12 chỉ hoàn tất khi runner fail-closed và có live evidence A/B/C đầy đủ trên binary production. Nếu chưa chạy live, N6 vẫn `PARTIAL`.**
