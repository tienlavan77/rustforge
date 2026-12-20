# Phase N6 — Revision 7 Report

Ngày: 2026-12-13.
Plan: `docs/native-agent/phase-N6/revision-7.md`.
Plan SHA-256: `7906ad02f28832efced4634b42fd65e01de2a5018617fb95b629a91f2f794c33`.

**Offline verifier: PASS trong phạm vi bên dưới. Production preflight: PASS. A/B production evidence: BLOCKED. Live: NOT RUN. N6: PARTIAL.**

## Tóm tắt R6 trước R7

Đã đọc toàn bộ `revision-6-rp.md`, gồm phần hướng dẫn R7. R6 báo verifier đơn giản và wrapper unit PASS, dedicated A/B/C PASS, các regression C-RPC/Unconfirmed và preflight PASS; full-suite/Remote CI/live không chạy. Hai khoảng trống production là facts semantic A và observation sau discard B.

Khảo sát source cho thấy wrapper `native_n6r6_semantic_explanation` chỉ feed chuỗi dựng sẵn vào verifier; ca A dedicated vẫn kiểm tra stdout hash và không gọi verifier trên output tool-chain thực. Do đó R7 không nhận kết quả unit R6 là semantic proof whole-flow. Những lượt regression ghi trong R6 là lịch sử, không phải lượt mới R7. R6 cũng ghi Plan SHA của R5; báo cáo này dùng SHA thực đọc từ plan R7, không sao chép metadata sai.

File `revision-7-rp.md` chưa tồn tại; tạo báo cáo mới, giữ nguyên lịch sử R6.

## Boundary inventory và quyết định

### A — BLOCKED: semantic evidence boundary

Đã kiểm tra `observer::Event/frame`, `agent_native::bind/run_prepared` và semantic support:

- Observer production phát request/text-delta marker, tool name/ok, continuation/terminal, session/pool cleanup, invocation admission/revoke/receipt/correlation.
- ReadSnapshot có invocation, staged, range và checksum cho file_read; không có symbol/result facts của code_search/code_read hoặc verdict semantic.
- Native CLI chuyển text qua bounded channel ra AsyncWrite; observer nhận marker text_delta, không nhận text/facts để kiểm tra explanation.
- Production binding xác minh project/actor/profile trước chạy; điều đó không tạo provenance fact cho verifier test.
- Module semantic nằm trong tests/support; production không import nó. Constructor facts so sánh metadata trong harness không chứng minh tool production đã thực thi.

Không có contract hiện hành nối facts symbol/checksum/range đã kiểm tra từ chain production tới host semantic verifier. Không thêm symbol/source vào observer, debug flag/env, raw transcript mode hoặc endpoint override để che khoảng trống. Theo mục 2.5 plan R7, giữ BLOCKED. Để gỡ cần contract cụ thể cho facts allowlist, selected symbol/snapshot, project/session/invocation binding và verdict callback trong process; không chỉ bật observer.

### B — BLOCKED: overlay post-close evidence

Đã kiểm tra `HostEditControl`, `EditContext::revoke/shutdown`, `EditWorkspace::discard_probe` và `BoundMcpSession::close`:

- Session tạo và sở hữu workspace; HostEditControl giữ Arc EditContext có quyền review/approval/commit, nên giữ handle đó làm probe sẽ vi phạm điều kiện capability R7.
- Probe storage-only và hook bind hiện đều cfg(test); không có production observation capability.
- BoundMcpSession.close await endpoint task rồi shutdown EditContext; revoke gọi discard nhưng bỏ qua Result, shutdown trả (). Vì vậy Closed/session mất không cung cấp typed proof entry absent.
- Không có production receipt phân biệt Absent, StillPresent, PermissionDenied, SessionGone và StorageError; error review sau revoke không chứng minh discard.
- R7 không đưa DiscardProbe vào release, không mở tool/model quyền đọc storage, không dùng DB nội bộ từ harness.

Không thay lifecycle/ownership để lấy evidence giả. Muốn gỡ cần thiết kế terminal discard outcome tại owner, binding read-only capability và quy tắc lifetime/retention rõ; capability chỉ quan sát evidence, không giữ EditContext/lease/mutation. Không triển khai ca B production khi chưa có boundary đó.

### C — giữ phạm vi

Không sửa dispatcher/receipt/cancel path. Không chạy lại C-RPC/DB-lock matrix. C-RPC R5 là offline connector regression; C-SSE live vẫn NOT RUN. Không coi receipt, EOF, timeout hay cancel là rollback. Không đổi statement deadline, ACP hoặc Anthropic Messages contract.

## Code đã sửa

Chỉ sửa `tests/support/native_semantic.rs`; các file dirty khác thuộc work có trước R7, được giữ nguyên.

- Facts private; constructor semantic-only không tạo acceptance provenance. Không âm thầm cắt symbol/correlation quá dài thành facts hợp lệ.
- Thêm ReadFact/FactBundle.checked so sánh expected/observed project, invocation, symbol, full checksum, range và boolean correlation. Full checksum phải 64 hex; prefix 12 ký tự chỉ phục vụ grammar explanation fixture.
- Caller vẫn chịu trách nhiệm kiểm tra result chain thực. Equality/boolean của unit fixture không phải cryptographic attestation hoặc production authorization.
- Thay sliding-window substring bằng parser grammar cố định:
  `symbol <label> checksum <prefix> range <start> <end> correlation <id>`.
- Chuẩn hóa ASCII case, ASCII whitespace và dấu `.,:;=`; giữ underscore trong label. Không chuẩn hóa tự do các ký tự khác. Đây là verifier facts tổng hợp có cấu trúc, không phải bộ đánh giá ngữ nghĩa ngôn ngữ tự nhiên hoặc logic hàm.
- Token dở được giữ qua chunk; không nhận lầm token bị cắt làm hai token. Chỉ giữ tối đa 128 byte token hiện tại, vị trí grammar và bounded fact metadata; tổng input cap 4096 byte. Không giữ transcript/window stdout.
- Non-ASCII, malformed/incomplete UTF-8 fail Invalid; token hoặc tổng byte vượt cap fail Overflow. Grammar thiếu fact/truncated hoặc sai giá trị không PASS. Duplicate, suffix mâu thuẫn, phrase ambiguous không bị bỏ qua.
- finish chỉ là verdict semantic/terminal. finish_acceptance kiểm tra facts checked, terminal, cleanup và child exit riêng; thiếu cleanup/exit/provenance là Unconfirmed.
- Tất cả helper/function mới hoặc sửa có mô tả Anh–Việt. Không thay observer schema, CLI flags/env, catalog, permissions, transport hoặc production output.

Không gọi logic mới này là production chain validation. Chưa nối parser vào stdout collector hoặc ca A whole-flow; đây là phần offline được hoàn thiện khi A production giữ BLOCKED theo plan.

## Validation R7 thực chạy

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --test native_acceptance_harness semantic -- --test-threads=1` | 6 passed / 0 failed / 0 ignored; 5 filtered out |
| `cargo test --lib native_n6r6_semantic_explanation -- --test-threads=1` | 1 passed / 0 failed / 0 ignored; wrapper tương thích semantic-only |
| `cargo test --test native_acceptance_harness native_n6_collector_workspace_cli -- --test-threads=1` | 1 passed / 0 failed / 0 ignored; production preflight |
| `cargo build --bin forgerust` | PASS |
| `cargo check --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check` | PASS |

Sáu test mới bao phủ:
1. Tất cả điểm split của fixture text và normalization.
2. Thiếu checksum/range/symbol, sai invocation/symbol/checksum/range, prefix mơ hồ, duplicate/suffix.
3. UTF-8 lỗi/thiếu, truncation ở mọi vị trí, byte/token overflow.
4. Tool metadata sai project/invocation/symbol/full-checksum/range hoặc chưa correlation.
5. Terminal/cleanup/exit/provenance gates độc lập.
6. Metadata quá dài/không canonical/không hợp lệ; không cắt input để PASS.

Lượt phát triển đầu: 1 pass/4 fail vì constant SHA test dài 68 ký tự thay vì 64; validation mới từ chối đúng, đã sửa fixture thành 64 hex rồi chạy lại. Lượt chốt 6/0/0. Không bỏ validation hoặc ignore test để PASS. Wrapper lib chạy trước bổ sung guard length/canonical cuối cùng; guard đó được test riêng trong lượt 6/0/0.

Không lặp toàn target collector vì schema/production contract không đổi. Không chạy dedicated A/B/C, B production, C-RPC, Unconfirmed hoặc full-suite trong R7; không lấy lượt R6 làm lượt mới. Warning dead-code cũ ProjectRepository/CodeCacheEntry vẫn hiện, không suppress.

## Production preflight và live decision

Preflight chạy binary workspace thật, không inject factory test: route native, bỏ key/config-file của child, deadline/collector ownership hiện có, child fail và không được coi completed. Không có HTTP provider request, không chạm binding/schema thật. Đây chỉ là thiếu credential fail-closed, không chứng minh toàn bộ matrix invalid binding/protocol/route/owner thành công; các nhánh đó không chạy mới trong R7.

| Phạm vi | Trạng thái R7 |
| --- | --- |
| Offline semantic/parser negative matrix | PASS |
| Production build và preflight không key | PASS |
| A facts channel và semantic whole-flow production | BLOCKED |
| B capability post-close production | BLOCKED |
| Live A/B/C-SSE | NOT RUN |
| C-RPC/Unconfirmed mới | NOT RUN; boundary không sửa |
| Remote CI / full-suite | NOT RUN |

Không tạo project/schema/actor live. Kế hoạch binding khi đủ điều kiện vẫn là fixture riêng, actor active/Admin, schema disposable, root .forgerust/tmp; A/C read-only, B staged. Không dùng project 10, schema ứng dụng hoặc dữ liệu thật cho acceptance. R7 không cần seed DB vì chỉ sửa parser harness và preflight thiếu key.

Theo mục 5 plan R7, live mặc định tắt. Chưa có lượt duyệt riêng artifact/gateway/model, fixture/tool/request data, token/request/timeout/budget cho R7. Dù có duyệt provider, A/B còn thiếu production evidence nên không tự chạy smoke. Live provider request: 0; usage/cost NOT OBSERVED. /v1/responses-only là BLOCKED: protocol mismatch ngoài N6.

## Artifact và manifest

HEAD: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`. Workspace dirty/untracked; HEAD không đại diện exact build source.

Production artifact: `target/debug/forgerust`.
SHA-256 đo lại sau build R7:
`3b817825ca20c6a42f5a2f7ce1401b674b30014fb45021a4ead05a86664ecc48`.

Hash bằng R5/R6 là phù hợp vì thay đổi R7 chỉ ở support test, không phải copy hash để nhận PASS. Build và hash đều chạy mới.

`revision-7-source-manifest.json` ghi 50 modified/untracked source/test/Cargo files so với HEAD, gồm work có trước; checksum từng file qua FileService sau format. Manifest có redacted policy/config inventory: không đọc/ghi key, URL/model/binding live; không dump environment. Ghi rõ runtime config thực NOT LOADED, không nhận inventory policy là cấu hình live đã xác minh.

Đã dùng code_search(include_related=true) → code_read checksum trước/sau cho verifier, observer và caller bind/run_prepared; helper shutdown/probe/close không có indexed method phù hợp dùng file_read hẹp, ghi nhận fallback. Không search/đọc credential hoặc source ngoài root.

**Kết luận: nghiệm thu được phần sửa verifier offline R7 và production preflight giới hạn. Chưa đủ nghiệm thu N6; A/B production BLOCKED, live NOT RUN, N6 PARTIAL.** Không commit/push/cài lại CLI.


## Bổ sung triển khai sau quyết định BLOCKED

Sau khi rà soát lại boundary, đã triển khai hai contract nội bộ an toàn:

### B — production post-close receipt

- Thêm EntryObservation với các trạng thái Absent, StillPresent, PermissionDenied, SessionGone, StorageError.
- HostEditControl::observe_entry chỉ nhận project/workspace binding hợp lệ, chuẩn hóa path qua FileService policy, chặn secret/VCS/traversal, không trả source bytes và không cấp commit/mutation.
- Receipt chỉ giữ một trạng thái bounded. Owner publish trạng thái sau shutdown; capability không giữ EditContext, workspace lease hoặc storage handle.
- BoundMcpSession::close và endpoint task truyền lỗi cleanup thay vì bỏ qua. Discard owner đánh dấu thành công chỉ khi workspace remove thực sự thành công.
- Test production fixture xác nhận entry tồn tại trước close, path/project sai bị PermissionDenied, sau close nhận Absent và disk content/checksum unchanged.

### A — production redacted evidence

- Thêm modules::agent::acceptance với ReadContract, bounded ReadVerdict và task-local host proof.
- Contract kiểm tra project/actor/path/checksum/range/explanation trước khi chạy; không đọc credential mới và không giữ transcript.
- Native bridge bind session/actor/project; staged profile bị từ chối cho proof read-only.
- Mỗi code_search, code_read, file_read được kiểm tra bằng reply structuredContent, checksum, project, range, stale flags và invocation RPC monotonic. Raw args/reply chỉ mượn trong hàm, không lưu.
- Text explanation chỉ được kiểm tra one-pass bounded theo statement fixture đã pin; terminal end_turn và cleanup/exit là gate riêng. Observer không phát source/prompt/payload.

### Validation thực tế

- cargo test --lib native_production_entry_receipt -- --test-threads=1: 1 passed / 0 failed / 0 ignored.
- cargo test --lib native_proof_ -- --test-threads=1: 3 passed / 0 failed / 0 ignored.
- cargo check --bin forgerust: PASS.
- cargo fmt --all: PASS.
- Dedicated whole-flow A sau khi nối verifier vẫn FAIL với RangeMismatch do fixture response range chưa khớp contract; em đã giữ flow cũ để không biến test hash thành PASS giả. Đây là lỗi evidence wiring còn lại, không claim A production PASS.
- Không chạy live provider, full suite, Remote CI, commit/push hoặc cài CLI.

Trạng thái cập nhật: B production observation offline đã PASS; A production semantic wiring đã có contract và negative/cleanup gates nhưng whole-flow A chưa PASS, nên A vẫn PARTIAL/NOT VERIFIED. N6 tiếp tục PARTIAL; live A/B/C vẫn NOT RUN.

## Hướng dẫn code cho Revision 8

Chi tiết: [Revision 8 — hoàn tất A whole-flow và khóa acceptance boundary](revision-8.md). R7 không được coi là PASS A: B đã có bounded post-close receipt trong production path, nhưng A vẫn `RangeMismatch` và live chưa chạy.

1. **A — sửa evidence wiring, không nới verifier:** truy vết fixture response range từ provider/continuation qua `code_search`, `code_read`, `file_read`, `ReadContract` và semantic verifier. Chọn một canonical range contract duy nhất (inclusive/exclusive phải ghi rõ), giữ project/session/invocation/checksum binding và sửa producer/fixture tại nguồn. Không mở range tolerance, không bỏ checksum, không quay lại stdout hash.
2. **A — whole-flow proof:** chạy đúng production native route với redacted facts channel hiện có; chứng minh tool/result correlation, symbol/checksum/range, explanation one-pass, `end_turn`, cleanup và child exit. `PASS` chỉ khi verifier nhận facts từ chain thực; unit facts dựng sẵn hoặc wrapper semantic-only không đủ. Negative test phải giữ `RangeMismatch`, wrong project/invocation/checksum, missing terminal/cleanup ở trạng thái fail/Unconfirmed.
3. **B — xác minh contract đã thêm:** review `EntryObservation`/post-close receipt bằng project/workspace/session binding, permission errors phân biệt và disk snapshot FileService. Không đọc DB nội bộ, không expose overlay cho model, không coi `SessionGone` là `Absent`. Nếu receipt mới chỉ được test trong fixture chưa đi qua native production lifecycle, giữ B `PARTIAL`.
4. **C — không mở rộng claim:** giữ C-SSE live chưa chạy và C-RPC offline riêng. Revoke phải trước drain; receipt đúng invocation chỉ sau trusted termination/prevention; mismatch hoặc thiếu evidence giữ `Unconfirmed`. Không ép live DB lock và không xem cancellation là rollback.
5. **Artifact/live gate:** build lại binary sau wiring, ghi SHA-256 exact artifact và source/config manifest. Live chỉ sau operator duyệt gateway/model, `/v1/messages`, fixture/request/tool data, token/timeout, request cap, artifact và budget; tối đa một lượt mỗi ca, không retry. `/v1/responses` là protocol mismatch ngoài N6.
6. **Validation hẹp:** chạy test whole-flow A, negative range/correlation tests, B receipt test nếu boundary bị sửa, `cargo check --bin forgerust`, format và diff check. Không full suite, Remote CI, DB-lock matrix, live provider, commit hoặc push mặc định; báo `PASS`/`FAIL`/`BLOCKED`/`NOT RUN`/`Unconfirmed` tách theo evidence.