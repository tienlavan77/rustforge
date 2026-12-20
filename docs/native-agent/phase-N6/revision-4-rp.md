# Phase N6 — Revision 4 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N6/revision-4.md`.
Plan SHA-256: `04bf99fdb383cb0634da617f4c6417eaab3def5022ec91a366bd2b552402c272`.

**Whole-flow offline A/B/C và các test boundary dưới đây: PASS. N6: PARTIAL; live A/B/C NOT RUN.** Đây là báo cáo mới, không thay thế lịch sử R3.

## Tóm tắt báo cáo trước

Đã đọc `revision-3-rp.md`: R3 hoàn thành collector bounded, native loopback và owned-child SIGINT; ghi nhận 6 test mục tiêu pass, không gọi provider live. Thiếu đường whole-CLI, evidence tại dispatcher admission/revoke/receipt và snapshot overlay/range/SHA. Binary production chỉ được kiểm tra preflight; kết quả loopback không đủ nghiệm thu live. Các số liệu R3 giữ nguyên, không cộng vào kết quả R4.

## Phần triển khai R4

### CLI test-only factory và whole-flow

- `src/cli/commands/agent_native.rs`: tách `execute_bound` dùng chung cho route native production và fixture test. Factory `TestProvider`/task-local chỉ tồn tại dưới `#[cfg(test)]`, không có env production để bật loopback.
- `src/modules/agent/anthropic.rs`: constructor override test chỉ nhận địa chỉ loopback, sau validation config production; không sửa auth, decoder SSE, model policy hoặc endpoint production.
- `tests/native_cli_offline.rs` và Cargo test target `harness=false`: executable riêng compile cùng source, chạy parser CLI với argv thật rồi dispatch `agent run --backend native-anthropic`, shared handler, orchestrator, BoundMcpSession và dispatcher production. Artifact này **không phải** installed CLI hoặc binary production được bật endpoint test.
- `src/modules/agent/anthropic/tests/n6r4.rs`: ba child A/B/C dùng project/actor/schema disposable và FileService/parser/index production. Không seed symbol/graph bằng SQL trực tiếp; không dùng project 10.
- Fake HTTP server kiểm tra POST /v1/messages, API version 2023-06-01 và fake auth header bằng assertion boolean. Continuation phải có matching tool_use/tool_result ID, is_error=false và terminal hợp lệ.
- A: search → code_read với checksum hiện hành → file_read dòng 2 → explanation. Đối chiếu source/tool result trong memory, range không lẫn dòng 3; stdout explanation của dedicated executable được kiểm tra bằng SHA.
- B: edit_file stage → file_read cùng path qua overlay → explanation. Xác nhận STAGED trong overlay, không còn ORIGINAL trong range trả về; disk độc lập qua host FileService giữ nguyên cả content và SHA trước/sau. Catalog không có edit_commit; không gọi commit/publication.
- C: file_read thực hoàn thành, sau đó server giữ SSE pending sau text delta thật; collector gửi SIGINT vào child sở hữu, runtime nhận cancel, đóng session/pool, server nhận EOF, disk không đổi và fixture cleanup trước exit.

### Evidence trusted theo invocation

- `src/modules/agent/observer.rs`: observer được capture tường minh vào invocation native, event bounded; completion owner dùng oneshot và final drain, không chờ channel bị giữ bởi invocation đóng hết mới thoát.
- `src/modules/mcp/native_operation.rs`: metadata tại synchronous cancellation gate và receipt sau dispatcher termination; thêm check cancellation ở admission tool, trước domain execution. Giữ nguyên statement deadline N4.
- `src/modules/mcp/server.rs`: chỉ phát dispatcher_admitted sau admission registry production thành công và check native cancellation gate; ACP/caller thông thường không có native invocation context.
- `src/modules/mcp/agent_session/native.rs`: wire_reply_correlated chỉ sau reply ID hợp lệ và receipt đúng invocation; revoke trước khi bắt đầu drain pending reply. Framing/mismatch vẫn giữ Unconfirmed.
- `src/modules/tools/file_read.rs`: metadata SHA/range/staged chỉ từ response FileService/overlay thực tế trong invocation native; không phát path/source content.
- Identity observer là counter RPC cục bộ của endpoint, không raw provider tool ID; collector không dùng metadata để cấp quyền.

### Collector và regression

`tests/support/native_collector.rs` giữ cap 512 event/256 KiB/4096 byte mỗi dòng/deadline, đọc hai pipe đồng thời, không lưu transcript. Bổ sung strict schema invocation/snapshot, mapping theo invocation, receipt trước correlated reply, revoke trước drain, chặn admission sau revoke hoặc duplicate. Chỉ giữ hash stdout thay vì text.

`tests/native_acceptance_harness.rs` bổ sung negative matrix cho receipt khác invocation, admission sau revoke, duplicate admission và drain trước revoke. Synthetic Python child chặn SIGINT trong lúc flush readiness frame rồi mở mask để tránh reentrant stderr write; vẫn signal PID child sở hữu và await exit.

Test unit mới xác nhận cancel sau transport admission nhưng trước tool admission chặn cả dispatch lẫn publication; receipt là CooperativelyStopped. Test observer xác nhận sender invocation còn được giữ không làm treo owner completion.

## Validation mục tiêu

| Lệnh | Kết quả cuối |
| --- | --- |
| `cargo test --lib native_n6_ -- --test-threads=1` | 7 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n4r2_ -- --test-threads=1` | 4 passed / 0 failed / 0 ignored |
| `cargo test --test native_acceptance_harness -- --test-threads=1` | 5 passed / 0 failed / 0 ignored |
| `cargo test --test native_cli_offline` | Exit 0; 3 scenario A/B/C thành công; harness=false, không có libtest count |
| `cargo check --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

Không cộng 3 scenario vào số test libtest hoặc cộng các lần chạy lặp. Filter N4 chạy đúng bốn ca receipt identity/not-admitted, partial reply drain, wrong reply Unconfirmed và cancel-before-overlay-publish; không chạy DB-lock matrix.

Trong quá trình phát triển, lượt dedicated CLI từng lỗi vì SHA stdout không có tiền tố trong khi checksum FileService có `sha256:`; đã chuẩn hóa collector. Synthetic SIGINT test từng fail/timeout trước sửa signal mask; lượt toàn target collector sau sửa đạt 5/0/0. Không che các lượt lỗi này bằng kết quả lần chạy trước.

Warning còn hiện: hai dead-code warning ở ProjectRepository/CodeCacheEntry; dedicated test executable có 64 warning unused do include cùng source cfg(test) với harness=false. Không tự cargo fix/suppress hàng loạt ngoài phạm vi.

## Phạm vi nghiệm thu và giới hạn

- Có thể nghiệm thu **offline**: CLI parser/shared native handler → HTTP/SSE test-only → production orchestrator/MCP → FileService/overlay → collector/session/pool cleanup.
- A/B dùng terminal end_turn hợp lệ và exit thành công; C bắt buộc có delta → SIGINT thật → runtime cancel, exit không thành công, không có terminal end_turn và cleanup trusted.
- Ca C whole-flow hiện cancel lúc provider SSE pending, **không** lúc DB query đang chạy: tool file_read đã có receipt trước delta. Không claim receipt-after-cancel cho query in-flight từ ca này.
- No-new-admission/publication sau cancel có evidence test riêng tại invocation gate và existing cancellation-before-publication test; không diễn giải event count hay EOF như proof rollback.
- Revoke-before-drain và mismatch/Unconfirmed có regression riêng; ca C không có pending RPC nên không phát invocation_drain cho RPC giả.
- B xác minh disk unchanged và owner close/revoke/discard path; chưa có host-side probe độc lập giữ handle overlay để kiểm tra từng entry sau close. Không coi cancellation là rollback hay commit.
- Khác với binary production không có test seam, dedicated cfg(test) executable dùng factory cấp fixture pool/binding, không kiểm thử credential/environment DB discovery thật. Production preflight vẫn được kiểm tra bởi collector workspace CLI.
- Live gateway/first-party A/B/C, usage/billing, Remote CI: **NOT RUN / NOT VERIFIED**. Không chuyển smoke trước đây thành PASS cho artifact mới.
- Full suite không chạy theo yêu cầu. Không commit/push, không cài lại CLI, không đổi ACP/OpenAI Responses, permission policy hoặc deadline; không kill query/worker khác.

HTTP request tới provider live R4: **0**. Mỗi lượt dedicated test gửi 4/3/2 request loopback tương ứng A/B/C, không retry. Usage/chi phí live: NOT OBSERVED. Fixture được cleanup bằng owner trên schema riêng và root dưới `.forgerust/tmp`; không xóa database ứng dụng hoặc schema wildcard.

## Source và artifact

HEAD: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`; workspace dirty/untracked, HEAD không xác định toàn bộ source đã build.

- Workspace production CLI `target/debug/forgerust`, được build bởi integration target: SHA-256 `70cc97aa2af432679647bed877105ae2c7d52764a329ceafb0eb49bf058162cc`.
- Dedicated offline executable `target/debug/build/forgerust/ba01c10d52077775/out/native_cli_offline-ba01c10d52077775`: SHA-256 `10af8a5cee6f2bc2a2029797594e7203863bef9d97c968b384da19b69f812e24`.
- `revision-4-source-manifest.json`: checksum 48 modified/untracked source/test/Cargo files so với HEAD, bao gồm phần tồn tại trước R4; không nhận toàn bộ là thay đổi của R4. Checksum source đọc qua FileService; build artifact hash bằng sha256sum.
- Đã dùng code_search(include_related=true) → code_read kèm SHA, kiểm tra lại symbol sau sửa. Helper mới/chưa có symbol hoặc excerpt vượt giới hạn dùng file_read hẹp, không suy source từ kết quả search. File code/function mới có comment Anh–Việt.

Live chỉ mở sau duyệt riêng gateway/model, fixture/tool/request data và budget theo mục cuối plan R4. Trạng thái N6 tiếp tục PARTIAL cho tới khi có bằng chứng live bắt buộc; offline PASS không thay thế gate đó.

## Hướng dẫn code cho Revision 5

Chi tiết: [Revision 5 — Bổ sung bằng chứng cleanup và chuẩn bị live acceptance](revision-5.md). Giữ nguyên kết quả R4; không làm lại test transport hoặc thêm endpoint override vào binary production.

1. **B — probe sau close:** trên fixture R4, giữ host-only read-only probe tới đúng overlay của session. Xác nhận entry stage tồn tại trước close, biến mất sau khi await close/discard, và snapshot disk độc lập qua FileService vẫn không đổi. Không suy `discard` chỉ vì session đã đóng hoặc lần đọc trả permission error.
2. **C — tách hai ca cancel:** giữ C của R4 là hủy SSE pending. Thêm regression offline hủy khi một RPC thật còn in-flight: latch test-only sau dispatcher admission, chứng minh cùng invocation đã revoke trước drain, receipt chỉ có sau termination thực tế. Thiếu/sai evidence vẫn `Unconfirmed`; không khẳng định đã hủy DB query hoặc rollback.
3. **Live readiness:** xác minh binary production build từ workspace, checksum/source manifest, binding disposable trên đường production và collector fail-closed. Ghi rõ những gì quan sát được từ binary production; không lấy test-only event thay bằng chứng live và không nới permission để lấy evidence.
4. **Gate operator:** nếu chưa được duyệt đủ gateway/model, dữ liệu gửi, giới hạn request/token/timeout và budget thì chỉ làm offline, ghi `live A/B/C NOT RUN`. Khi đã duyệt, chạy tối đa một lượt mỗi ca đã duyệt, không retry, giữ `/v1/messages`; nếu gateway chỉ có `/v1/responses`, dừng `BLOCKED: protocol mismatch`.
5. **Validation:** chỉ chạy test mới và boundary bị ảnh hưởng. Báo cáo riêng offline, production preflight và live; N6 vẫn `PARTIAL` cho tới khi đủ bằng chứng live A/B/C.
