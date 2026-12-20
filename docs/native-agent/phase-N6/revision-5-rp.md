# Phase N6 — Revision 5 Report

Ngày: 2026-12-13.
Plan SHA-256: `48c584c9538aa88ed41253affd1415273eef259efbce38256ba5ae16e33875db`.

**Hai bổ sung offline R5: PASS. Production build/preflight không mạng: PASS. N6: PARTIAL; live A/B/C NOT RUN.**

## Tóm tắt trước khi ghi R5

Đã đọc toàn bộ `revision-4-rp.md`, kể cả hướng dẫn R5 được bổ sung. R4 PASS dedicated executable cfg(test) A/B/C, các lượt test 7/0/0, 4/0/0, 5/0/0, check/format/diff. R4 không phải nghiệm thu provider live; A explanation chỉ được đối chiếu output hash của fake, B thiếu probe entry sau close, C-SSE cancel sau khi RPC đã hoàn tất. R4 cũng ghi lỗi SHA prefix và synthetic signal race đã sửa. Không chuyển hoặc cộng số liệu R4 vào kết quả R5.

File `revision-5-rp.md` chưa tồn tại; đây là báo cáo mới. Giữ nguyên lịch sử R4.

## Thay đổi code

| File | Trách nhiệm R5 |
| --- | --- |
| `src/modules/tools/edit_overlay.rs` | DiscardProbe read-only, cfg(test), đọc trực tiếp storage của đúng project/workspace/entry |
| `src/modules/mcp/agent_edits.rs` | Host-only constructor tạo probe không giữ EditContext/HostEditControl |
| `src/cli/commands/agent_native.rs` | Task-local cfg(test) nhận probe từ đúng binding native sau create |
| `src/modules/agent/anthropic/tests/n5.rs` | Callback test quan sát continuation đến trước response |
| `src/modules/agent/anthropic/tests/n6r4.rs` | B kiểm tra entry trước/sau close; regression C-RPC riêng |
| `src/modules/mcp/native_operation.rs` | Barrier read cfg(test), release bằng oneshot rồi qua cancellation checkpoint thật |
| `src/modules/mcp/server.rs` | Chỉ build test: gắn barrier vào file_read sau admission thật |

Không thêm tool/catalog, flag hoặc env production. Không đổi auth/permission, ACP, Anthropic Messages contract, decoder, statement deadline N4 hoặc pool policy. Production vẫn POST /v1/messages, anthropic-version 2023-06-01 và auth hiện hành.

### B — discard probe độc lập

Probe chỉ giữ Arc tới map storage và identity đã bind, không giữ owner, EditContext, lease hoặc quyền mutation/approval/commit. Storage được giữ để có thể kiểm tra entry thật sau cleanup; không giữ resource khiến close chờ owner.

1. Khi continuation sau overlay readback tới fake provider, probe kiểm tra entry đã stage thực sự tồn tại.
2. Session file_read vẫn chứng minh nội dung được đọc từ overlay.
3. Sau khi CLI await owner close/discard/pool shutdown, probe đọc chính map đó và xác nhận entry không còn.
4. Snapshot host FileService trước stage và sau close giữ nguyên content và SHA. Catalog không có edit_commit; không gọi publication/commit.

Probe lock/project errors trả Err và làm test fail; không quy permission denied, handle lỗi hoặc session_closed thành discarded. Không đưa probe vào observer hoặc payload model.

### C-RPC — regression riêng, không thay C-SSE

`native_n6r5_rpc_inflight_cleanup` dùng NativeConnection/BoundMcpSession và dispatcher production trên schema/project fixture riêng. Đây là regression connector/MCP cấp thấp, không phải SIGINT whole-CLI hay provider live.

- Mở RPC file_read thật, chờ oneshot sau dispatcher_admitted; barrier nằm trước domain read.
- Cùng invocation chưa có receipt khi đang pending. Drop future chờ wire reply, gọi revoke và poll owner close; close phải pending, receipt vẫn None khi operation còn bị giữ.
- Chỉ sau release oneshot, dispatcher đi qua cancellation checkpoint thật, terminate rồi ghi CooperativelyStopped; await close thành công.
- Observer trusted xác nhận cùng invocation: dispatcher_admitted → invocation_revoked → invocation_drain → receipt_stopped; không có receipt_returned.
- Revoked connector không qua check; không có invocation tiếp theo. Regression gate riêng xác nhận cả admission/publication bị chặn sau cancel.
- Barrier không phát receipt, không tự báo Closed; không sleep điều phối, không KILL QUERY, không tăng DB privilege/deadline.

C-SSE vẫn là ca C trong dedicated executable: text delta thật → SIGINT child sở hữu → runtime cancel/cleanup, khi RPC trước đã xong. Không suy C-RPC chứng minh cancel mọi DB operation hoặc rollback.

Fixture/root nằm dưới `.forgerust/tmp`, schema disposable riêng; seed file bằng FileService, ca CLI index bằng parser/repository production. Không dùng project 10 hoặc ghi actor vào schema ứng dụng. Fixture cleanup await cả khi assertion panic qua catch_unwind, chỉ dọn tài nguyên owner.

## Validation mới, chỉ trong phạm vi thay đổi

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --lib native_n6r5_rpc_inflight_cleanup -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test native_cli_offline` | Exit 0; 3 scenario A/B/C-SSE thành công; harness=false, không có libtest count |
| `cargo test --lib native_n4r2_wrong_reply_keeps_unconfirmed -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n6_cancel_prevents_dispatch_admission -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test native_acceptance_harness native_n6_collector_workspace_cli -- --test-threads=1` | 1 passed / 0 failed / 0 ignored; production preflight |
| `cargo check --bin forgerust` | PASS |
| `cargo build --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check` | PASS |

Không cộng scenario với libtest hoặc số liệu R4. Collector/contract evidence không sửa nên chỉ chạy filter production preflight, không chạy lại toàn target collector. Không chạy full suite, DB-lock matrix hoặc Remote CI.

Lượt compile đầu trong quá trình sửa từng fail vì helper provider chưa được thêm do replacement không unique, macro poll không được enable và fixture module không visible từ module test ban đầu. Đã sửa helper, dùng poll bằng now_or_never trên Pin<&mut>, chuyển regression vào module có quyền truy cập fixture; các lệnh cuối trong bảng đều PASS. Không có test thất bại cuối lượt.

Hai dead-code warning production và 64 warning unused của dedicated cfg(test) executable vẫn hiện; không suppress/cargo fix ngoài phạm vi.

## Production preflight và kế hoạch binding

Đã build workspace binary mới và chạy chính binary đó qua filter preflight: parser chọn route native, loại key/config-file khỏi child environment, không inject TestProvider/fixture pool, preflight fail-closed trước HTTP/DB; collector không công nhận completion, deadline 10 giây, kill/reap chỉ child sở hữu nếu lỗi. Đây không phải admission/database/tool flow production thành công.

Binding khi được duyệt live phải dùng `FORGERUST_NATIVE_PROJECT_ID`/`FORGERUST_NATIVE_ACTOR_ID` của fixture/schema disposable được kiểm tra tồn tại, actor active/Admin; profile read_only cho A/C-SSE, staged cho B. Cấu hình native production giữ endpoint/model/protocol đã duyệt. Không trỏ project 10 hoặc schema ứng dụng; không dùng factory test. Lượt R5 chưa cấp binding live vì không chạy live.

Bảng phân biệt bằng chứng hiện có:

| Ca/điều kiện | Quan sát R5 offline | Binary production/live |
| --- | --- | --- |
| A search/read/range/SHA, correlation, terminal | Dedicated fake-provider flow PASS | Chưa chạy live; production observer có metadata admission/receipt/range, chưa có kiểm chứng result facts live |
| A explanation đúng facts | Fake output của R4, hash assertion giữ nguyên | BLOCKED: collector hiện chỉ hash stdout; chưa có verifier facts tổng hợp trong memory, không dùng hash thay semantic PASS |
| B overlay readback + disk unchanged | PASS qua MCP và host FileService | Chưa chạy; phải bind snapshot host độc lập đúng fixture |
| B entry trước/sau discard | PASS qua storage-only probe | BLOCKED: probe chỉ cfg(test); binary production chưa có kênh host read-only độc lập cho evidence này |
| C-SSE delta/signal/cancel/session/pool/reap | PASS dedicated child | Collector có ownership/deadline; chưa chạy live, không chuyển PASS |
| C-RPC admission/revoke/drain/termination receipt | PASS regression NativeConnection/dispatcher | Không ép live giữ RPC/DB lock; nếu live không pending RPC thì không giả lập drain |
| Mismatch/thiếu completion | Wrong-ID regression giữ Unconfirmed; C-RPC close pending khi thiếu receipt | Guard giữ nguyên; không suy Closed từ EOF/event count |

Không thêm đường truy cập production để lấy probe hoặc nới permission. B live và semantic A phải giữ BLOCKED cho tới khi có nguồn evidence an toàn; duyệt provider không tự giải quyết hai giới hạn quan sát này.

## Live gate và nghiệm thu

- Request tới provider live R5: **0**. Live A/B/C: **NOT RUN**. Usage và chi phí live: **NOT OBSERVED**, không gán 0.
- Mỗi lượt dedicated offline có 4/3/2 request loopback tương ứng A/B/C-SSE; C-RPC không gọi provider.
- Operator chưa duyệt riêng artifact, gateway/model, fixture/tool/request data, token/timeout, request cap gồm continuation cho từng ca/toàn lượt và budget. Plan mục 4 mặc định không chạy live.
- Khi đủ duyệt và evidence an toàn: tối đa một lượt mỗi ca, không retry; dừng khi hết cap hoặc preflight/protocol lỗi. Nếu chỉ /v1/responses thì BLOCKED: protocol mismatch, không chuyển adapter.
- Remote CI: NOT RUN; full-suite: NOT RUN theo yêu cầu. Không commit/push hoặc cài CLI.

**Nghiệm thu được phần offline R5 và production preflight. N6 chưa đủ nghiệm thu live, giữ PARTIAL.**

## Source/artifact

HEAD `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`; workspace dirty/untracked, không lấy HEAD làm source artifact.

- Production workspace binary: `target/debug/forgerust`.
  SHA-256: `3b817825ca20c6a42f5a2f7ce1401b674b30014fb45021a4ead05a86664ecc48`.
- Dedicated test executable: `target/debug/build/forgerust/ba01c10d52077775/out/native_cli_offline-ba01c10d52077775`.
  SHA-256: `a6e019ceb2945ac86c45953d4408e0bcd62768c8b3108604c74b8122045a1aa0`.
- `revision-5-source-manifest.json`: 49 modified/untracked source/test/Cargo files so với HEAD, gồm work tồn tại trước R5; checksum đọc qua FileService sau code/format, artifact đo lại bằng sha256sum. Không nhận tất cả là thay đổi R5.
- Dùng code_search(include_related=true) → code_read(expected_sha256) trước/sau cho fixture, bind, RPC regression và barrier; method probe/HostEditControl chưa có indexed symbol riêng dùng file_read hẹp, không suy từ search. Code mới có summary/function comments Anh–Việt.

## Hướng dẫn code cho Revision 6

Chi tiết: [Revision 6 — Hoàn thiện semantic evidence và production acceptance](revision-6.md). R5 giữ trạng thái `PARTIAL`; không biến production preflight thành live PASS và không lặp lại các regression đã PASS.

1. **A — semantic verifier bounded:** bổ sung verifier host-side đối chiếu explanation với facts tổng hợp được tạo trước từ fixture/index (`symbol`, checksum, range, tool/result correlation). Verifier chỉ nhận boolean/failure code bounded; không lưu stdout, prompt, source, raw tool input/result hoặc credential. Hash stdout không đủ thay semantic verification. Nếu binary production không cung cấp kênh evidence an toàn, giữ `BLOCKED`, không thêm env/flag/debug route để lộ dữ liệu.
2. **B — production observation boundary:** thiết kế bằng chứng host-side cho overlay entry sau close chỉ nếu có binding production được phê duyệt và read-only. Không đưa `DiscardProbe`/storage handle test vào production. Trước khi chạy, chứng minh probe không giữ owner/lease/mutation; sau close phải phân biệt entry absent thật với permission/session/handle error. Nếu không thể chứng minh an toàn, giữ `BLOCKED` và không nới permission.
3. **C — production cancellation evidence:** không ép gateway live tạo DB/RPC in-flight. Chuẩn bị collector kiểm tra delta → signal child sở hữu → runtime cancel → revoke → drain/receipt nếu có pending invocation → cleanup/reap. Receipt phải đúng invocation và chỉ sau trusted termination; thiếu evidence giữ `Unconfirmed`. C-RPC offline vẫn là regression riêng, không thay C-SSE live.
4. **Artifact và binding:** tạo manifest cho đúng binary production, source dirty/untracked và config redaction; kiểm tra fixture/schema/actor disposable, root `.forgerust/tmp`, profile A/C read-only và B staged. Không dùng factory test, project 10, schema ứng dụng hoặc dữ liệu dự án thật.
5. **Live gate:** mặc định chưa chạy. Chỉ chạy sau khi operator duyệt rõ gateway/model, `/v1/messages`, fixture và nội dung request/tool, token/timeout, request cap gồm continuation, artifact/checksum và budget. Tối đa một lượt mỗi ca, không retry; nếu gateway chỉ có `/v1/responses`, dừng `BLOCKED: protocol mismatch`.
6. **Validation:** chạy verifier và boundary tests mới, `cargo check --bin forgerust`, format/diff khi sửa Rust; không full suite, Remote CI, DB-lock matrix hoặc commit/push nếu chưa được yêu cầu. Báo cáo tách `offline`, `production preflight`, `live`, `Remote CI` với `PASS`/`FAIL`/`BLOCKED`/`NOT RUN` chính xác.