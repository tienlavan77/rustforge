# Phase N6 — Revision 7: Production evidence boundary và quyết định acceptance

## Trạng thái đầu vào

Theo [báo cáo R6](revision-6-rp.md), semantic verifier bounded đã PASS ở offline/test artifact, dedicated A/B/C và C-RPC regressions vẫn PASS, production preflight PASS. Tuy nhiên live A/B/C chưa chạy và N6 vẫn `PARTIAL`.

Hai production boundary chưa được chứng minh:

- **A — semantic evidence:** verifier chưa nhận được redacted facts channel từ binary production. Hash stdout hoặc metadata fake không thay cho việc kiểm tra explanation đúng facts từ tool chain.
- **B — overlay post-close evidence:** `DiscardProbe` chỉ là `cfg(test)`. Chưa có read-only production capability phân biệt entry absent thật với permission/session/handle error sau close.

R7 không được tạo một test seam mới rồi gọi đó là production acceptance. Mỗi boundary phải hoặc được nối qua production contract an toàn, hoặc được ghi `BLOCKED` với lý do cụ thể. Native Claude vẫn dùng Anthropic Messages `POST /v1/messages`, `anthropic-version: 2023-06-01`; không thêm Responses hoặc đổi ACP.

## 1. Khảo sát trước khi sửa

Load ForgeRust Coder skill trước khi code. Dùng workflow bắt buộc:

```text
code_search(include_related: true)
→ code_read(path, symbol, expected_sha256)
→ hiểu boundary và caller/callee
→ sửa nhỏ nhất
→ code_search lại
→ code_read lại bằng SHA mới
→ validation hẹp
```

Search các symbol liên quan tới native observer/collector, `BoundMcpSession`, owner close/discard, overlay storage, FileService snapshot, production `agent_native` binding, admission/revoke/receipt và existing semantic verifier. `code_search` là evidence vị trí; không dùng excerpt search thay source. Chỉ dùng `file_read` hẹp cho docs/config/helper không indexed và ghi fallback trong report.

Xác định trước acceptance contract và threat boundary: metadata nào được phép rời production process, ai sở hữu overlay, project/actor nào được bind, và lifecycle nào chứng minh cleanup. Nếu câu trả lời không rõ, không code workaround; ghi `BLOCKED`.

Fixture phải disposable: project/actor/schema riêng, root dưới `.forgerust/tmp`, seed qua FileService, index qua parser/repository production. Không dùng project 10, DB user/schema ứng dụng, wildcard delete, kill worker/query không sở hữu, hoặc dữ liệu dự án thật. Await cleanup cả khi assertion fail. Không log raw stdout/transcript, prompt, source, tool input/result, headers, HTTP body, credential hoặc path nhạy cảm.

## 2. A — redacted semantic facts channel

### Mục tiêu

Đối chiếu explanation với facts đã được xác nhận qua production tool chain mà không lưu transcript. Fact bundle tối thiểu có thể gồm:

- bounded symbol/label identity;
- checksum prefix hoặc digest đã được policy cho phép;
- requested line range;
- invocation identity/correlation status;
- terminal and cleanup booleans.

Không đưa source content, raw tool payload/result, prompt, credential hay toàn bộ explanation vào observer.

### Thiết kế được chấp nhận

1. Tạo `FactBundle` tại host/observer sau khi từng tool result đã qua checksum, project binding, range validation và invocation correlation. Fact bundle phải bounded và được gắn một invocation cụ thể.
2. Đưa explanation qua one-pass verifier hoặc callback redacted với cap cố định. Verifier chỉ giữ state/failure code, không giữ raw stdout/transcript. Normalization phải xác định rõ; không chấp nhận substring mơ hồ hoặc facts từ invocation khác.
3. Terminal `end_turn`, successful cleanup và child exit phải là điều kiện riêng. `Pass` chỉ khi facts, correlation và semantic explanation đều đúng. Overflow, truncation, malformed stream, missing terminal hoặc mismatch là `FAIL`/`Unconfirmed` theo contract.
4. Observer/collector chỉ xuất verdict bounded (`pass`, `failure_code`, invocation identity bounded). Không phát debug transcript, source, prompt, tool payload hoặc secret.
5. Nếu production CLI không có redacted facts channel hoặc channel không thể chứng minh integrity/binding, dừng `BLOCKED: semantic evidence boundary`. Không thêm `--dump-transcript`, raw stdout mode, debug env, endpoint override hoặc permission mới chỉ để verifier pass.

### Negative tests

Thêm filter hẹp cho:

- thiếu checksum/range/symbol;
- fact thuộc invocation khác;
- duplicate hoặc phrase ambiguous;
- explanation đúng facts nhưng thiếu `end_turn`/cleanup;
- malformed UTF-8, truncation, overflow;
- tool result sai project/checksum/range.

Các test phải chứng minh verdict không phụ thuộc raw payload retention. Không dùng output hash làm semantic proof.

## 3. B — production post-close observation

### Mục tiêu

Sau khi owner await close/discard, chứng minh đúng overlay entry đã stage bị discard, đồng thời disk snapshot không đổi. Phải phân biệt rõ:

- `Absent` — evidence discard;
- `StillPresent` — cleanup failure;
- `PermissionDenied` — observation không được phép;
- `SessionGone` — session boundary đã mất nhưng chưa chứng minh storage state;
- `StorageError` — chưa có bằng chứng.

### Điều kiện capability

Chỉ implement capability nếu production contract cho phép host-side read-only observation bind tới đúng project/workspace/session overlay. Capability:

- không giữ owner, lease, `EditContext`, `HostEditControl`, approval token hoặc mutation/commit handle;
- không expose overlay qua MCP catalog/model;
- không bypass FileService/root/project authorization;
- không đọc database nội bộ trực tiếp từ acceptance harness;
- không khiến close/discard chờ capability.

Trình tự test:

1. Snapshot disk qua FileService trước stage, giữ content/checksum bounded trong memory.
2. Stage edit qua native route; xác nhận overlay readback qua `file_read` và entry tồn tại qua capability.
3. Await owner/session/pool close/discard hoàn tất.
4. Qua cùng capability, nhận `Absent` thực tế; permission error, session closed, invalid handle hoặc timeout không được đổi thành `Absent`.
5. Snapshot disk lại qua FileService, content/checksum phải giữ nguyên; không gọi `edit_commit` hoặc publication.
6. Cleanup/close capability sau assertion và chỉ dọn fixture do test sở hữu.

Nếu không thể đáp ứng các điều kiện trên, giữ `BLOCKED: overlay post-close evidence`; không đưa `DiscardProbe` test-only vào release binary và không nới permission.

## 4. C — cancellation evidence không mở rộng claim

R7 không tạo live DB lock hoặc cố tình giữ query. Giữ hai phạm vi:

- **C-SSE production:** delta thật → signal tới child do harness sở hữu → runtime cancel/revoke → drain/receipt nếu có pending invocation → session/pool cleanup → reap; không có `end_turn` và child exit không thành công.
- **C-RPC offline:** admission → revoke → drain → trusted termination receipt cùng invocation; regression này không phải provider live evidence.

Receipt chỉ phát sau dispatcher thực sự terminate hoặc trusted proof ngăn admission. Revoke phải trước drain. Wrong invocation, framing mismatch, missing evidence, timeout hoặc uncertain termination giữ `Unconfirmed`; EOF/event count/`bridge_call_authorized` không đủ. Cancellation không phải rollback.

## 5. Artifact, binding và live decision

- Build đúng `target/debug/forgerust` từ workspace; ghi SHA-256 binary, source dirty/untracked manifest và redacted config. Không dùng HEAD hoặc artifact R6 làm đại diện.
- Binding phải là project/actor/schema disposable đã kiểm tra; actor active/Admin; root `.forgerust/tmp`; A/C read-only, B staged. Không dùng project 10, schema ứng dụng, factory test hoặc dữ liệu thật.
- Preflight fail-closed khi thiếu key/config, sai route, sai binding, sai protocol, sai owner hoặc deadline/collector. Preflight PASS không phải live PASS.
- **Mặc định không chạy live.** Operator phải duyệt riêng gateway/model, giữ `/v1/messages`, fixture và nội dung request/tool, artifact/checksum, token/timeout, request cap gồm continuation, timeout tổng và budget. Tối đa một lượt mỗi ca, không retry. Nếu gateway chỉ hỗ trợ `/v1/responses`, dừng `BLOCKED: protocol mismatch` và tách adapter ngoài N6.
- Nếu A hoặc B không có production evidence an toàn, báo `BLOCKED`, không dùng loopback/fake metadata/hash để nâng trạng thái. N6 chỉ PASS khi cả A/B/C live có evidence bắt buộc đầy đủ.

## 6. Validation hẹp và báo cáo

- Chạy verifier/negative tests mới và ca B observation nếu production boundary thực sự được sửa.
- Chạy regression C-RPC/Unconfirmed chỉ khi code boundary liên quan thay đổi; không lặp lại toàn bộ R4/R5 suite.
- Khi sửa Rust: `cargo check --bin forgerust`, `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check`; build binary để ghi artifact/preflight.
- Không chạy full suite, N4 DB-lock matrix, Remote CI, live provider, cài CLI, commit hoặc push mặc định.
- Report tách rõ `offline`, `production preflight`, `live`, `Remote CI`. Mỗi mục phải ghi `PASS`, `FAIL`, `BLOCKED`, `NOT RUN` hoặc `Unconfirmed`; báo pass/fail/ignored riêng. Không cộng target `harness=false` vào libtest.
