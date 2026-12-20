# Phase N6 — Revision 13: Consent và live execution gate

## Trạng thái đầu vào

[Báo cáo R12](revision-12-rp.md) xác nhận runner `native-acceptance`, production preflight, fixture/index/publication, signed child IPC và offline A/B/C-SSE/C-RPC orchestration đã có targeted evidence. Live provider chưa chạy. N6 vẫn `PARTIAL` vì chưa có operator consent cụ thể, hard-quota/budget reference và trusted live evidence trên binary production.

R13 không mở thêm provider adapter, không thay ACP, không đổi Claude khỏi Anthropic Messages `POST /v1/messages`, và không dùng test transport để giả lập live. Mục tiêu là chuẩn hóa gate và thực thi live có kiểm soát sau approval.

## 1. Trước khi code: xác định phần còn thiếu

- Dùng `code_search(include_related: true)` → `code_read` với SHA để truy `native-acceptance` CLI, `AcceptanceRunner`, manifest/fingerprint, approval parser, `ProviderConsent`, `NativeIssuer`, `NativeSupervisor`, provider policy, collector, cleanup và report reducer. Sau mọi thay đổi phải search/read lại symbol, caller và test; nếu index stale/symbol mới, ghi bounded FileService fallback.
- Không sửa production runner để “cho pass” bằng cách bỏ approval, nới request cap, lấy credential từ ambient env, bỏ binary pin, bỏ cleanup, coi HTTP 200 là success hoặc parse stdout làm evidence.
- Nếu phát hiện mismatch giữa report và code, trước hết giữ trạng thái `NOT VERIFIED`, ghi reproduction và sửa report/code contract nhỏ nhất; không tự gọi provider để điều tra.

## 2. Consent packet bất biến và fail-closed

Tạo một consent packet redacted, bất biến và fingerprint toàn bộ nội dung có ảnh hưởng acceptance:

- binary path + SHA-256 và source-manifest SHA;
- gateway HTTPS, model allowlist/selected model, exact `POST /v1/messages`, `anthropic-version: 2023-06-01`;
- synthetic fixture identity và mô tả request contents bounded;
- ca được phép: A, B, C-SSE, C-RPC;
- `max_tokens`, request/ca/total cap, wall/request/cleanup deadlines;
- provider hard-quota reference, max-cost budget, currency/unit và expiry;
- operator identity/fingerprint và policy version.

Approval phải bind đúng fingerprint, expiry và binary/policy recheck. Không deserialize một approval opaque từ caller thành quyền mới; runner chỉ chấp nhận chuỗi/format chính xác do CLI hiển thị. Từ chối trước provider nếu thiếu field, fingerprint khác, hết hạn, binary/source/config/model/protocol thay đổi, budget/cap vượt policy, operator bị revoke/inactive, project/schema/root không còn owner hoặc provider protocol khác Messages. Không coi local cap là hard provider quota; nếu quota/cost không có bằng chứng, cost giữ `NOT VERIFIED`.

Credential không nằm trong packet/report/argv/env child. Host runtime resolver mới đọc secret từ file/secret store được phép; redact mọi diagnostic. Không log raw URL headers, JWT, API key, prompt, source, tool payload/result hay transcript.

## 3. Dry-run và owner handoff

Trước approval live, runner phải chạy dry-run no-provider:

1. Hash artifact và manifest; kiểm path/root, binary existence, source/config policy.
2. Auth operator qua shared principal resolver, xác nhận active/Admin hiện hành và server-side actor mapping.
3. Provision unique schema/project/actor/root dưới `.forgerust/tmp`; seed qua FileService; index qua production worker/parser/repository/publication.
4. Chạy preflight đúng từng profile, signed IPC, catalog, session/pool ownership và collector readiness; không gọi provider.
5. Xuất manifest/fingerprint redacted để operator xem; cleanup/reap đầy đủ trước khi kết thúc dry-run.

**Owner phải hỗ trợ khi:** gateway/model chưa được phê duyệt hoặc chỉ có `/v1/responses`; provider hard quota/budget reference không thể xác nhận; runtime secret store/operator JWT chưa cấp; môi trường không cho tạo disposable schema/project/root hoặc process-group/IPC; migration/config deployment chưa có. Báo cụ thể `file:line`/symbol, lỗi/bằng chứng, quyết định cần owner, phần owner cần triển khai và test nghiệm thu. Không yêu cầu owner gửi credential qua chat. Owner hỗ trợ runtime không phải consent để gọi live.

## 4. Live runner theo ca

Chỉ chạy live khi operator nhập approval chính xác với fingerprint và budget; mỗi ca là một attempt độc lập, không retry/fallback/redirect ngầm. Re-auth operator và re-hash binary ngay trước spawn; nếu thay đổi thì dừng.

### A — read/search/explain

- Provider request dùng Messages `/v1/messages`; agent phải gọi `code_search`, `code_read` với expected SHA và ranged `file_read` trên fixture.
- Verifier đối chiếu invocation/result theo đúng ID, project/actor/session, symbol SHA, exact one-based inclusive range `[2,2]` tại EOF, checksum/current/truncation contract và explanation facts. `read_pass` chỉ đến từ verifier thật; stdout hash, exit 0, text match hoặc HTTP status không đủ.
- Chỉ PASS sau `end_turn`, terminal session/pool cleanup, trusted collector evidence và child exit thành công. Thiếu một điều kiện là `FAIL` hoặc `NOT VERIFIED` theo nguyên nhân.

### B — stage/readback/discard

- Agent stage qua overlay, đọc lại bằng FileService exact path/range/checksum/content, không gọi `edit_commit`/publish.
- Kiểm `EntryReceipt` đúng owner/project/workspace/session và close/discard lifecycle. Chỉ sau owner discard và receipt terminal mới chấp nhận `Absent`; snapshot disk trước/sau qua FileService phải giống nhau.
- `StillPresent`, foreign scope, receipt sai invocation, storage/session/permission error hoặc cleanup thiếu không phải Absent. Không biến cancellation thành rollback và không xóa disk để làm test pass.

### C — C-SSE và C-RPC tách biệt

- **C-SSE:** chờ real text delta từ provider, signal đúng child chưa reap và do runner sở hữu, revoke trước drain, thu invocation-specific receipt hoặc `Unconfirmed`, đóng session/pool và cleanup. Không chấp nhận `end_turn` cho scenario bị hủy.
- **C-RPC:** chỉ bắt đầu khi có trusted admission của đúng tool invocation đang chạy; signal/cancel theo contract, revoke trước drain, receipt chỉ sau dispatcher termination hoặc proven admission prevention. Không suy từ child kill/reap test hoặc C-SSE.
- Nếu provider/tool hoàn tất trước signal, không có readiness, decoder lỗi hoặc thiếu trusted receipt, case là `NOT VERIFIED`/`Unconfirmed`; không bật test-only hold seam trên production để ép race.

## 5. Sau mỗi ca và dừng khẩn cấp

- Await supervisor shutdown, child process-group reap, IPC close, session/pool close, grant revoke/cleanup và fixture cleanup trong mọi nhánh lỗi. Cleanup lỗi là failure riêng; không sang ca kế tiếp khi ownership chưa rõ.
- Một request/ca, cap tổng theo consent; không retry khi network/provider/decoder/timeout lỗi. Không suy `request_count=null` thành zero hoặc cost zero. Chỉ báo cost khi upstream/billing evidence đáng tin cậy; nếu không, `NOT VERIFIED`.
- Nếu phát hiện dữ liệu không synthetic, endpoint/protocol/model sai, consent mismatch, secret leak, project scope mismatch hoặc child không thuộc owner: dừng ngay, revoke/cleanup, không gửi lại. Không tự kill process ngoài ownership.
- Báo riêng A, B, C-SSE, C-RPC, provider/decoder errors, cleanup/reap, request count/cost evidence, local targeted tests và Remote CI. Không gộp offline PASS với live PASS.

## 6. Validation trước và sau live

Trước consent: chạy targeted tests cho packet fingerprint/expiry/substitution, protocol/model/cap/budget/artifact guards, no-provider preflight, fixture isolation/cleanup, owned-child collector bounds và cancellation reducer. Chạy `cargo check --bin forgerust`, build artifact để pin SHA, format và `git diff --check` khi code đổi; không full suite hoặc Remote CI mặc định.

Sau live: không rerun tự động. Đối chiếu report với packet fingerprint, binary SHA, exact request count, ca đã chạy, evidence lifecycle và cleanup. Nếu live fail/partial, sửa theo evidence cụ thể rồi xin consent mới; không reuse approval hoặc retry dưới cùng fingerprint nếu artifact/policy thay đổi.

Nếu provider thật chỉ hỗ trợ `/v1/responses`, dừng `BLOCKED: protocol mismatch` và mở workstream adapter riêng ngoài N6. Không fallback ACP.

**R13 chỉ hoàn tất khi A/B/C-SSE/C-RPC đều có trusted provider evidence trên production binary đúng SHA và consent. Nếu thiếu consent, quota, runtime access hoặc evidence, N6 vẫn `PARTIAL`.**
