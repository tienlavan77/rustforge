# Phase N6 — Revision 8: Hoàn tất A whole-flow và khóa acceptance boundary

## Trạng thái đầu vào

Theo [báo cáo R7](revision-7-rp.md), semantic verifier và negative matrix offline đã PASS. B đã có bounded post-close receipt trong production path và test `native_production_entry_receipt` PASS. Tuy nhiên whole-flow A vẫn FAIL với `RangeMismatch`; A chưa được nối thành evidence PASS từ tool-chain native thực. C-SSE live và live A/B/C chưa chạy. N6 vẫn `PARTIAL`.

R8 không được sửa bằng cách làm verifier dễ dãi hơn. Claude native vẫn dùng Anthropic Messages `POST /v1/messages` với `anthropic-version: 2023-06-01`; không thêm Anthropic/Codex Responses, không đổi ACP, không fallback giữa ACP và native.

## 1. Mục tiêu và quy tắc khảo sát

Mục tiêu duy nhất của R8 là làm cho A whole-flow đạt một canonical contract có thể kiểm chứng, đồng thời xác nhận B receipt thực sự đi qua native lifecycle. Nếu không đạt, báo `BLOCKED`/`PARTIAL`, không nâng trạng thái bằng hash stdout hoặc unit fixture.

Trước khi code, load ForgeRust Coder skill và dùng workflow:

```text
code_search(include_related: true)
→ code_read(path, symbol, expected_sha256)
→ map caller/callee and contract
→ smallest edit
→ code_search lại
→ code_read với SHA mới
→ targeted validation
```

Các boundary cần truy vết: loopback/provider continuation, `code_search`, `code_read`, `file_read`, `ReadContract`, `FactBundle`/semantic verifier, observer/collector, native CLI binding, `EntryObservation`, `BoundMcpSession::close`, FileService snapshot và terminal cleanup. Search result chỉ là vị trí; source phải được đọc và checksum xác nhận. Fallback `file_read` chỉ dành cho docs/config/helper không indexed và phải ghi trong report.

## 2. A — canonical range và evidence wiring

### Canonical contract

- Chọn một định nghĩa range duy nhất và ghi rõ inclusive/exclusive, line numbering, zero/one-based, empty range và newline behavior.
- Cùng contract phải được dùng ở loopback response/fixture, tool schema validation, `ReadContract`, `FactBundle`, semantic grammar và negative tests.
- Không chấp nhận range tolerance, tự điều chỉnh start/end, bỏ checksum hoặc lấy range từ explanation để sửa expected. `RangeMismatch` phải tiếp tục fail.
- Giữ project/session/actor binding, invocation identity, checksum và stale/error flags. Result đúng nội dung nhưng sai project hoặc invocation vẫn fail.

### Wiring whole-flow

1. Seed fixture qua FileService và index qua production parser/repository path; ghi expected symbol/checksum/range bounded trong host memory.
2. Chạy native route với test-only Anthropic Messages transport đã có, nhưng chỉ dùng transport để phát valid `/v1/messages` SSE; không thay production orchestrator/dispatcher.
3. Khi `code_search`, `code_read`, `file_read` trả kết quả, tạo facts từ structured result đã kiểm tra project, checksum, range, stale flags và monotonic invocation correlation. Không dựng facts độc lập ngoài chain.
4. Feed text delta explanation one-pass vào verifier. Không lưu raw transcript/stdout/source/prompt/tool payload. Observer chỉ được trả bounded verdict/failure code.
5. Require terminal `end_turn`, session/pool cleanup, successful child exit và no overflow/truncation. `Pass` chỉ khi semantic verdict và lifecycle gates cùng đúng.
6. Giữ test negative cho fixture response sai range, sai checksum, wrong invocation/project, duplicate/ambiguous facts, missing terminal/cleanup và child failure. Các lỗi phải được phân biệt, không bị swallow thành generic PASS.

### Tiêu chí A

A offline whole-flow chỉ `PASS` khi verifier nhận facts được tạo từ các result thật của chain native, không phải `FactBundle` dựng sẵn hoặc wrapper semantic-only. A production/live chỉ được gọi `PASS` khi đúng binary production path và evidence redacted contract đã được chứng minh; loopback vẫn không phải provider live evidence.

Nếu `RangeMismatch` tiếp tục xảy ra sau khi canonical contract đã được map, dừng với `BLOCKED: range contract mismatch`, ghi producer nào sai và không nới verifier.

## 3. B — xác nhận post-close receipt

R7 đã có `EntryObservation`, nhưng R8 phải chứng minh boundary thực sự đi qua native lifecycle, không chỉ fixture unit:

1. Snapshot disk trước stage bằng FileService, chỉ giữ checksum/content assertion bounded.
2. Native route stage edit qua overlay; `file_read` đọc lại overlay và receipt trước close trả `StillPresent`/entry present đúng binding.
3. Gọi session close/discard thực tế và await owner, endpoint, session, pool cleanup theo lifecycle hiện hành.
4. Receipt sau close phải là `Absent`; `PermissionDenied`, `SessionGone`, `StorageError`, invalid handle hoặc timeout không được quy thành absent.
5. Snapshot disk sau close bằng FileService, checksum/content không đổi; không có `edit_commit`, publication hoặc model-visible commit tool.
6. Kiểm tra capability không giữ `EditContext`, owner lease, approval token, mutation handle hoặc storage handle khiến close chờ. Cleanup chỉ tài nguyên fixture do test sở hữu.

Nếu test chỉ exercise constructor hoặc storage fixture mà không chạy native lifecycle, báo B `PARTIAL`, không gọi production acceptance PASS.

## 4. C — giữ nguyên phạm vi

- C-SSE: delta thật → signal tới child do harness sở hữu → runtime cancel/revoke → drain/receipt nếu pending invocation → cleanup/reap; không có `end_turn`.
- C-RPC: offline admission → revoke trước drain → trusted termination receipt cùng invocation; không ép live DB lock.
- Receipt chỉ sau termination thực tế hoặc trusted prevention of admission. Wrong invocation, missing receipt, framing error, timeout hoặc uncertain termination giữ `Unconfirmed`.
- Không xem `session_closed`, pool close, TCP EOF, event count hoặc `bridge_call_authorized` là bằng chứng đủ. Cancellation không rollback.

## 5. Artifact, fixtures và live gate

- Build lại `target/debug/forgerust` sau mọi wiring change; ghi SHA-256 exact artifact, dirty/untracked source manifest và redacted config inventory. Không dùng hash R7 đại diện.
- Fixture project/actor/schema phải disposable, root `.forgerust/tmp`, actor active/Admin; profile read-only cho A/C, staged cho B. Không dùng project 10, schema ứng dụng, factory test hoặc dữ liệu thật.
- Preflight phải fail-closed khi thiếu key/config, route/protocol/binding/owner sai hoặc collector deadline/ownership không hợp lệ. Preflight PASS không phải live PASS.
- **Không tự chạy live.** Chỉ sau operator duyệt gateway/model, `/v1/messages`, fixture và request/tool data, artifact/checksum, max tokens, timeout, request cap gồm continuation, total timeout và budget mới được chạy; tối đa một lượt mỗi ca, không retry.
- Nếu provider/gateway chỉ hỗ trợ `/v1/responses`, dừng `BLOCKED: protocol mismatch` và lập workstream adapter riêng ngoài N6.

## 6. Validation hẹp và report

- Chạy test canonical range/whole-flow A và negative matrix; không bỏ test đang bắt `RangeMismatch` cho tới khi producer được sửa đúng contract.
- Chạy B native lifecycle receipt test nếu code hoặc binding B thay đổi.
- Chạy C-RPC/Unconfirmed chỉ khi cancellation/receipt boundary bị sửa; không lặp lại DB-lock matrix.
- Khi sửa Rust: `cargo check --bin forgerust`, `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check`; build binary để hash/preflight.
- Không chạy full suite, Remote CI, live provider, cài CLI, commit hoặc push mặc định.
- Report tách `offline`, `production preflight`, `live`, `Remote CI`; ghi pass/fail/ignored riêng và dùng đúng `PASS`, `FAIL`, `BLOCKED`, `PARTIAL`, `NOT RUN`, `Unconfirmed`. Không cộng harness scenario vào libtest.
