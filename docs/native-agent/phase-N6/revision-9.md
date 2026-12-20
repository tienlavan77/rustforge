# Phase N6 — Revision 9: Chuẩn bị nghiệm thu trên binary production

## Trạng thái đầu vào

[Báo cáo R8](revision-8-rp.md) xác nhận A whole-flow offline qua verifier production và B native lifecycle receipt offline đều `PASS`; dedicated harness cũng chạy C-SSE offline. A gọi `verify_native` qua API host trong artifact `cfg(test)`; B đăng ký observation qua hook `cfg(test)` nhưng receipt do owner production phát. Binary workspace build và preflight thiếu key `PASS` trong phạm vi đó. Live A/B/C `NOT RUN`; N6 `PARTIAL`.

R9 không viết lại verifier/receipt đã có. Mục tiêu là chứng minh trên **binary production** rằng host có thể kích hoạt và thu đúng bằng chứng A/B, kiểm tra preflight không gọi provider, rồi chuẩn bị hồ sơ để operator quyết định live. Không đánh đồng binary production đã build, đường handler production trong test hoặc loopback với live acceptance.

## 1. Truy vết host boundary trước khi sửa

Load ForgeRust Coder skill. Dùng `code_search(include_related: true)` → `code_read` với `expected_sha256` cho entrypoint/dispatch, `verify_native`/`ReadContract`, native binding, `HostEditControl::observe_entry`/`EntryReceipt`, owner close và collector; tìm và đọc lại symbol/caller sau khi sửa. Ghi rõ fallback và SHA thực nếu index stale hoặc helper không indexed. Thay đổi nhỏ nhất, dùng lại API và lifecycle hiện có.

Xác định điểm host tin cậy nhận contract, bind đúng project/actor/session/profile và cung cấp kết quả bounded cho runner. Không để model, tool args hoặc env tùy ý chọn binding, contract, path hoặc transport. Không thêm debug route, dump transcript, endpoint override, quyền MCP mới hay đường đi tắt quanh CLI binding để lấy evidence. Nếu không có điểm tích hợp host an toàn trên binary production, ghi `BLOCKED` cho ca tương ứng và mô tả boundary còn thiếu; không thay bằng test seam.

## 2. A — gọi đúng verifier trên binary production

- Host chuẩn bị `ReadContract` từ fixture synthetic đã pin trước request: selected symbol, code/file checksums, statement, project/actor và range. Seed qua FileService, index qua parser/repository production, không chèn symbol/graph trực tiếp.
- Dùng fixture hai dòng của R8: `[2,2]` one-based inclusive, kết thúc ở EOF để `truncated=false` phản ánh pagination toàn file. Không đổi semantics FileRead, không chấp nhận range gần đúng, không lấy checksum/range/statement expected từ output model.
- Xác minh đường production gọi `verify_native`, không chỉ chạy native CLI thường. Proof phải nhận structured `code_search` → `code_read` → `file_read` từ chain thật, bind symbol/path/checksum/range, current/stale flags, session và RPC/invocation correlation. Đối chiếu statement synthetic theo verifier one-pass; không gọi đây là đánh giá ngữ nghĩa tự do.
- Host/collector chỉ giữ verdict và failure code bounded; không lưu stdout thô, statement trả về, source, prompt hay tool payload. `Pass` của verifier không chứng minh exit: collector phải kiểm tra riêng `end_turn`, session/pool cleanup và child exit thành công; không có framing lỗi, truncation hoặc overflow. Thiếu verdict không được thay bằng hash stdout hay exit 0.

## 3. B — thu receipt không dùng hook test

- Với staged profile, host chụp disk snapshot qua FileService trước stage, xác nhận `edit_file` và `file_read` đọc từ overlay, rồi đăng ký observation cho **đúng entry, project/workspace/session** trước close qua boundary host hiện có hoặc tích hợp nhỏ đã được xác định ở mục 1. Yêu cầu bằng chứng entry thực sự tồn tại trước close; receipt chưa có terminal evidence không phải `Absent`.
- Chỉ giữ receipt/status bounded, không giữ `HostEditControl`, `EditContext`, lease, storage handle hoặc quyền approve/commit để quan sát sau close. Await close/discard thực tế và pool cleanup; yêu cầu `Absent` do owner xác nhận sau discard đúng workspace. `StillPresent`, `PermissionDenied`, `SessionGone`, `StorageError`, timeout hoặc thiếu receipt không được coi là `Absent`.
- Snapshot lại disk qua FileService; content/checksum không đổi. Không có `edit_commit` trong catalog model và không gọi commit/publication. Không đọc DB nội bộ hoặc đưa `DiscardProbe`/hook `cfg(test)` vào release. Nếu production runner không thể đăng ký và thu receipt an toàn, giữ B `BLOCKED` dù test R8 PASS.

## 4. C — tiêu chí runner, không mở rộng cancellation claim

Collector chỉ signal child do chính nó spawn, chưa reap, sau `text_delta` thực; không dùng PID caller hoặc sleep làm trigger. Yêu cầu `cancel_signal`, revoke trước drain, owner session/pool cleanup, child exit không thành công và không `end_turn`. Nếu có RPC cần bằng chứng kết thúc, chỉ nhận trusted receipt đúng invocation sau dispatcher terminate hoặc chứng minh admission bị ngăn. Lỗi framing, mismatch, thiếu evidence hoặc không rõ termination giữ `Unconfirmed`; EOF/event count không thay receipt. Không ép live lock/query, không chạy lại DB-lock matrix, không gọi cancellation là rollback. C-RPC offline báo riêng.

## 5. Preflight và hồ sơ operator

- Build lại `target/debug/forgerust` nếu source production đổi; xác minh SHA-256 ngay trên binary định chạy, ghi source manifest gồm dirty/untracked inputs và config inventory redacted. Không dùng SHA test artifact hoặc HEAD làm đại diện; không hash/log API key hay dump env.
- Dùng project/actor/schema disposable duy nhất, actor active/Admin, root dưới `.forgerust/tmp`; A/C read-only và B staged. Không dùng project 10, dữ liệu thật, DB user/schema ứng dụng. Await cleanup đúng tài nguyên sở hữu kể cả khi assertion fail.
- Preflight không mạng: xác minh đường host/binding, artifact, collector limits/deadline và điều kiện từ chối trước HTTP trong phạm vi thực chạy. Không thử gateway, không đọc key vào log, không gọi preflight PASS cho matrix chưa chạy. Nếu không thể chứng minh một gate offline, báo `NOT VERIFIED` hoặc `BLOCKED`, không dùng provider smoke để thay.
- Hồ sơ duyệt phải nêu exact binary SHA, gateway/model, contract `POST /v1/messages` và `anthropic-version: 2023-06-01`, fixture synthetic, nội dung gửi đi (gồm tool continuations), max tokens, request cap tính cả continuations, timeout từng request/toàn lượt và budget. Chỉ khi đủ production evidence boundary **và** được operator duyệt mới chạy tối đa một lượt mỗi ca, không retry. Nếu gateway chỉ hỗ trợ `/v1/responses`, dừng `BLOCKED: protocol mismatch` và tách workstream ngoài N6. Không đổi ACP hay fallback route.

## 6. Validation và tiêu chí kết thúc

Chạy hẹp theo thay đổi: A host wiring/negative verdict gates hoặc B receipt lifecycle/scope/error gates; C-RPC chỉ khi cancellation boundary thay đổi. Khi sửa Rust, chạy format/check, `cargo check --bin forgerust`, build binary khi cần pin artifact và `git diff --check`. Không full suite, Remote CI, cài CLI, Git commit/push hoặc live mặc định.

Báo riêng offline `cfg(test)`, production preflight, live từng ca và Remote CI; ghi đúng số pass/fail/ignored và không cộng scenario `harness=false` vào libtest. R9 có thể hoàn thành phần chuẩn bị mà live vẫn `NOT RUN`. N6 chỉ `PASS` khi cả A/B/C live trên artifact production có đủ bằng chứng tương ứng; nếu chưa, giữ `PARTIAL`.
