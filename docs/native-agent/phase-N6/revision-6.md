# Phase N6 — Revision 6: Hoàn thiện semantic evidence và production acceptance

## Trạng thái đầu vào

Theo [báo cáo R5](revision-5-rp.md), hai bổ sung offline đã PASS: probe discard sau close và regression C-RPC với admission/revoke/drain/termination receipt. Production build và preflight không mạng cũng PASS. N6 vẫn `PARTIAL`; live A/B/C chưa chạy.

Hai giới hạn còn lại phải giữ nguyên, không che bằng smoke output:

- **A semantic evidence:** loopback đã kiểm tra tool/result correlation và output hash, nhưng hash stdout không chứng minh explanation chứa đúng facts từ fixture/index. R5 đã đánh dấu production là `BLOCKED` vì collector chưa có verifier semantic bounded.
- **B production observation:** `DiscardProbe` chỉ tồn tại `cfg(test)`. Dedicated executable chứng minh được cleanup bằng storage-only probe, nhưng binary production chưa có host-side read-only boundary an toàn để xác minh entry overlay biến mất sau close.

R6 chỉ xử lý hai boundary evidence này và chuẩn bị acceptance có điều kiện. Không thêm Anthropic/Codex Responses vào N6; Claude native tiếp tục Anthropic Messages `POST /v1/messages`, `anthropic-version: 2023-06-01`. Không đổi ACP `claude`/`codex`, không fallback giữa ACP và native, không làm lại R4/R5 regression đã PASS.

## 1. Quy tắc khảo sát và phạm vi sửa

Trước khi code, load ForgeRust skill phù hợp. Với mỗi boundary mới, dùng `code_search` bounded và `include_related: true` khi lần caller/callee/test/import; ngay sau mỗi kết quả dùng `code_read(path, symbol, expected_sha256)`. Sau sửa phải search/read lại symbol, caller và test với checksum mới. Chỉ dùng `file_read` hẹp cho docs/config/helper không indexed và ghi rõ fallback trong report.

Các điểm cần map trước khi chọn thiết kế: collector và observer schema, output của native CLI, `BoundMcpSession`/owner lifecycle, overlay storage ownership, `agent_native` production binding, FileService snapshot, dispatcher receipts và permission boundary. Không suy source từ search result. Nếu không tìm thấy một boundary an toàn trong production path, kết quả là `BLOCKED`, không tạo test-only shortcut rồi gọi là production evidence.

Giữ fixture disposable: project/actor/schema riêng, root dưới `.forgerust/tmp`, seed bằng FileService và index qua parser/repository production. Không dùng project 10, DB user ứng dụng, wildcard schema cleanup, kill worker/query không sở hữu, hoặc dữ liệu dự án thật. Await cleanup ngay cả khi assertion fail. Không log raw stdout, prompt, source, tool payload/result, credentials, raw headers hay HTTP body.

## 2. A — semantic verifier bounded

### Mục tiêu

Xác nhận explanation của ca A dựa trên facts đã quan sát qua tool chain thật:

1. `code_search` chọn đúng symbol/fixture.
2. `code_read` dùng checksum hiện hành.
3. `file_read` trả đúng range đã yêu cầu.
4. Tool/result correlation đúng invocation.
5. Explanation nhắc đúng các facts tổng hợp đã được phép kiểm tra, không cần lưu transcript hoặc source content.

### Thiết kế

- Tách `FactBundle` host-side tối thiểu, tạo từ kết quả tool đã được kiểm tra. Chỉ chứa booleans, bounded identifiers/labels cần thiết, checksum hoặc digest đã được phép, line/range và invocation identity bounded. Không đưa full source, prompt, raw tool input/result, credential hoặc stdout vào observer.
- Verifier nhận explanation stream theo kiểu bounded/one-pass hoặc callback redacted; chỉ giữ state machine và verdict code. Không giữ raw transcript. Xác định rõ normalization: whitespace/case/punctuation nào được bỏ qua; không dùng substring mơ hồ khiến explanation đúng giả vì trùng từ.
- Nếu cần kiểm tra checksum, so sánh token/digest trong memory với `FactBundle`; digest không thay việc kiểm tra symbol/range/correlation. Không ghi digest liên kết được với source thật vào log nếu không cần.
- Chặn completion nếu semantic verifier chưa nhận terminal evidence hoặc explanation không khớp. `PASS` chỉ khi facts, tool correlation, terminal `end_turn`, cleanup và child exit đều đúng. Parse lỗi, stream truncation, overflow, mismatch hoặc thiếu fact là `FAIL`/`Unconfirmed` theo contract; không nâng thành PASS.
- Viết negative tests bounded: explanation thiếu checksum, sai range, sai symbol, lấy fact từ invocation khác, duplicate/ambiguous phrase, malformed UTF-8/stream truncation và output vượt cap. Các test phải chứng minh verifier không cần raw payload để đưa verdict.

### Boundary production

Ưu tiên verifier chạy trong host harness trước khi dữ liệu rời process hoặc trên một observer API đã tồn tại và redacted. Không thêm `--dump-transcript`, debug env, endpoint override, stdout raw mode hoặc quyền đọc overlay vào binary production chỉ để làm test dễ hơn. Nếu production CLI chỉ trả explanation không có cách redacted để verifier nhận facts, báo `BLOCKED: semantic evidence boundary` và giữ live A ở trạng thái chưa nghiệm thu.

## 3. B — production observation boundary

Mục tiêu là phân biệt bốn trạng thái sau close, không đánh đồng chúng:

- entry thực sự absent sau discard;
- entry còn tồn tại;
- probe bị từ chối do permission/session policy;
- storage/handle/owner đã lỗi hoặc chưa hoàn tất cleanup.

Thiết kế được chấp nhận chỉ khi host-side observation có binding rõ tới đúng disposable project/workspace/session overlay và không mở quyền mutation:

1. Xác định owner nào tạo overlay, thời điểm `close/discard` hoàn tất và storage lifetime sau close.
2. Tạo read-only observation capability riêng, không truyền `EditContext`, `HostEditControl`, approval token, lease giữ owner hoặc commit path vào probe.
3. Trước close, kiểm tra entry stage tồn tại qua capability và đối chiếu với session `file_read` readback.
4. Await owner/session/pool cleanup thực tế; không dùng `session_closed`, EOF hoặc permission error làm surrogate.
5. Sau close, capability phải trả kết quả phân biệt được `Absent` với `PermissionDenied`, `SessionGone`, `StorageError` và `StillPresent`. Chỉ `Absent` là evidence discard.
6. FileService host snapshot trước/sau vẫn phải chứng minh content và checksum trên disk không đổi. Không gọi `edit_commit`/publication.

Nếu capability này không thể được cấp trong production mà không làm thay đổi permission/ownership contract, giữ `BLOCKED: overlay post-close evidence`; không đưa storage handle `cfg(test)` vào release binary, không expose overlay qua MCP tool/model và không dùng database nội bộ trực tiếp từ harness.

## 4. C — cancellation evidence giữ đúng phạm vi

R6 không biến C-RPC offline thành live evidence. Giữ hai nhãn rõ:

- **C-SSE:** whole-flow binary/collector, text delta thật → signal tới child do harness sở hữu → runtime cancellation/revoke → drain/receipt chỉ nếu có pending invocation → session/pool cleanup → reap. Không có `end_turn`; child exit không thành công.
- **C-RPC:** regression offline production dispatcher đã PASS ở R5. Tiếp tục yêu cầu admission/revoke/drain/receipt cùng invocation; không giả lập provider live hoặc DB lock.

Receipt chỉ phát sau termination thực tế hoặc trusted proof ngăn admission; mismatch, framing error, missing evidence hay uncertain termination giữ `Unconfirmed`. Không dùng EOF, event count, `bridge_call_authorized` hoặc collector timeout để sinh `Closed`. Cancellation không đồng nghĩa rollback.

## 5. Artifact, fixture và live gate

- Tạo manifest cho đúng `forgerust` production binary, source dirty/untracked và redacted config. Ghi SHA-256 artifact thực tế; không lấy HEAD hoặc artifact R5 đại diện.
- Binding live, nếu được phép, chỉ dùng project/actor/schema disposable đã kiểm tra, root `.forgerust/tmp`, actor active/Admin, profile read-only cho A/C và staged cho B. Không dùng project 10, schema ứng dụng, factory test hoặc dữ liệu thật.
- Preflight phải fail-closed khi thiếu key/config, sai route, sai binding, sai protocol hoặc collector ownership/deadline. Preflight PASS không phải live PASS.
- **Không tự chạy live.** Cần operator duyệt riêng gateway/model, giữ `/v1/messages`, dữ liệu fixture/tool/request được gửi, artifact/checksum, max tokens/timeout, số request tối đa gồm continuation, timeout tổng và budget. Tối đa một lượt mỗi ca đã duyệt, không retry. Nếu gateway chỉ có `/v1/responses`, dừng `BLOCKED: protocol mismatch` và lập kế hoạch adapter ngoài N6.
- Nếu A semantic hoặc B post-close evidence vẫn không có nguồn an toàn trên production, báo đúng `BLOCKED`; không bù bằng loopback, fake metadata, hash stdout hoặc permission nới rộng. N6 chỉ PASS khi A/B/C live có evidence bắt buộc đầy đủ.

## 6. Validation hẹp

- Chạy unit/integration filter mới của semantic verifier và negative matrix.
- Chạy ca B boundary mới và regression overlay hiện có nếu thay lifecycle/observation code.
- Chỉ chạy collector target nếu schema/contract collector thay đổi; không lặp lại toàn target nếu không đổi.
- Khi sửa Rust: `cargo check --bin forgerust`, `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check`; build production binary chỉ cho artifact/preflight.
- Báo cáo riêng `offline`, `production preflight`, `live`, `Remote CI`; phân biệt `PASS`, `FAIL`, `BLOCKED`, `NOT RUN` và `Unconfirmed`. Ghi pass/fail/ignored, không cộng harness scenario vào libtest.
- Không chạy full suite, N4 DB-lock matrix, Remote CI, live provider, cài CLI, commit hoặc push mặc định.
