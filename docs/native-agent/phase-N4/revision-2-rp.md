# Phase N4 — Revision 2 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N4/revision-2.md`.
Plan SHA-256: `e839958ee86458689e480c05f1550d0e2612f578ce034152e502324e50c17cc7`.

**Kết quả: các lát R2 đã triển khai và PASS local trong phạm vi evidence bên dưới. Gate tổng “mọi domain operation đã dừng sau deadline” vẫn PARTIAL đối với query DB bị khóa quá hạn.**

## Tóm tắt báo cáo trước

Chưa có `revision-2-rp.md`; đây là báo cáo R2 đầu tiên. Đã đọc `revision-1-rp.md`: runtime nhiều request, correlation, quota tổng, output/cancel và staged approval đã có; 13 test N4 cùng hai regression N3 đã pass ở source R1. Gate còn thiếu là quiescence của operation đang chạy khi quá hạn drain.

R1 còn hai điểm phải sửa: decoder giữ prefix trong Vec cục bộ nên hủy giữa frame làm mất prefix; close chờ drain trước khi thu hồi authority. Số liệu R1 giữ nguyên lịch sử, không tính là nghiệm thu R2. Không viết lại orchestrator.

## Thay đổi mới

### 1. Reply framing có state

`NativeConnection` sở hữu `reply_buffer`; read từng byte với cap trước tích lũy. Future bị hủy không làm mất bytes đã đọc. RPC ID đang chờ được giữ từ trước lần ghi request; không resend request hoặc viết lại bytes khi không biết đã gửi bao nhiêu.

- Chỉ response đúng JSON-RPC ID mới hoàn tất pending wire reply.
- Receipt completion có thể xác nhận domain đã kết thúc dù mất reply; nó không giả định wire frame đã đọc xong. Pending wire ID không bị xóa chỉ vì có receipt.
- Reply sai ID, malformed frame hoặc vượt cap giữ lỗi uncertainty; close idempotent không xóa lỗi đã quan sát.
- Không coi TCP EOF, task abort hoặc việc drop future là completion receipt.

### 2. Host side channel và receipt

Thêm `mcp/native_operation.rs`, dùng Arc state chỉ host/endpoint sở hữu; không thêm model field, wire credential, tool argument hoặc dispatcher mới.

- Một endpoint có một invocation in-flight, đăng ký trước ghi request và tra bằng đúng RPC ID.
- Arc Operations riêng cho endpoint vốn đã bind project/session/connection; cùng ID ở endpoint khác không có quyền quan sát receipt.
- Native endpoint đăng ký admission trước khi gọi production `agent_reader_request`; context task-local chỉ bao quanh invocation đó.
- Receipt gồm `NotAdmitted`, `Returned`, `CooperativelyStopped`. Receipt phát sau khi future dispatcher đã trả hoặc khi admission bị chặn trước dispatcher; không phát khi đang chờ I/O hoặc future bị abort.
- `finished()` dùng Notify và state check không mất wakeup; không spawn waiter vô chủ.
- Các checkpoint không có task-local native context là no-op, giữ behavior caller ACP/thường.

`BoundMcpSession` có helper nhận optional Operations. Public ACP create/create_staged vẫn chọn None, giữ catalog, authentication và policy cũ. Native branch vẫn kiểm tra workspace hết hạn/revoked trước dispatcher. Không sửa `server.rs`, approval core hoặc ACP adapter/routing.

### 3. Thu hồi authority và publication

Cancel/host-drop khóa native connection và gọi cancel invocation/revoke EditContext **trước** khi await receipt/drain. Quyền stage/review/commit và staging bị thu hồi ngay; endpoint/task handle được giữ để nhận completion hoặc explicit join.

Cancellation và publication dùng cùng mutex đồng bộ ngắn:

- Publication kiểm tra stop rồi thực hiện publication dưới mutex và workspace lock hiện có.
- Revoke/cancel không thể lọt vào khoảng check-then-mutate; không giữ mutex mới qua await.
- Nếu publication đã bắt đầu trước cancel, cancel phải đi sau critical section; không claim rollback.
- Nếu cancel đến trước gate publication, candidate không được publish và receipt ghi CooperativelyStopped sau khi dispatcher đã quiescent.

`EditWorkspace::publish_checked` giữ nguyên quota, generation/project checks và workspace lock. Native test barrier nằm ngay trước gate publication của write_file, sau khi candidate/base I/O đã hoàn tất. Barrier chỉ có trong cfg(test), không thay dispatcher bằng fixture.

### 4. FileService checkpoint và giới hạn DB

`FileService::root` kiểm tra native stop trước và sau project-scoped SQL lookup. Khi query đã trả mà invocation đã cancel, checkpoint dừng trước I/O kế tiếp; receipt chỉ phát khi dispatcher trả xong.

Không có cơ chế cưỡng chế dừng SQL đang bị khóa. Không KILL theo processlist, không dừng MariaDB và không mở rộng quyền DB. Timeout drain vẫn 2 giây, không tăng để che thiếu sót.

Close cần cả receipt đúng invocation và owner cleanup. Nếu chưa có receipt khi hết budget, trả lỗi/Unconfirmed và giữ ownership để caller explicit cleanup sau khi query được nhả. Lỗi uncertainty cũ trong report/bridge vẫn được giữ, không sửa thành Closed khi receipt đến muộn.

## Test và bằng chứng

### Tests mới

| Test | Bằng chứng |
| --- | --- |
| `native_n4r2_partial_reply_drain` | Barrier sau prefix và trước suffix; hủy read future rồi đọc tiếp giữ đúng prefix; reply sai ID bị reject |
| `native_n4r2_receipt_identity_and_not_admitted` | Endpoint isolation, không thay unfinished invocation, không gọi domain khi đã cancel; NotAdmitted/Returned đúng operation |
| `native_n4r2_wrong_reply_keeps_unconfirmed` | Connector nhận sai ID; dù receipt Returned độc lập có sẵn, close lần đầu/lặp lại đều không xác nhận Closed |
| `native_n4r2_cancel_before_overlay_publish` | Fake Anthropic -> runtime -> MCP/overlay thật; cancel tại publication barrier, receipt CooperativelyStopped; không publish/không call sau/không continuation; review và approval host đã cấp đều bị thu hồi, disk giữ nguyên |

Hai test framing/receipt dùng loopback hoặc state host test, không phải production DB acceptance. Test publication đi qua production dispatcher/FileService/EditWorkspace.

### In-flight DB acceptance

Mở rộng `native_n4_cancel_inflight_mcp_cleanup` trên disposable schema:

1. LOCK TABLES projects WRITE bằng connection fixture.
2. Đọc processlist để xác nhận query FileService production thực sự đang chờ lock rồi mới cancel.
3. Nhả lock trong cleanup window: có receipt trước Closed; query trả hoặc dừng ở checkpoint sau lookup, không có mutation tiếp theo.
4. Giữ lock quá deadline: receipt vẫn None, report giữ Cancelled + Unconfirmed. Sau đó fixture nhả lock, join controller và explicit runner.close để dọn owner còn giữ.
5. Không sửa primary outcome thành success, không retry, không có request continuation và disk không đổi.

Processlist chỉ là barrier quan sát, không dùng để kill query. Trong nhánh quá hạn, không claim query đã dừng ở thời điểm report được trả.

### Lệnh targeted

| Lệnh | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| `cargo test --lib native_n4r2_ -- --test-threads=1` | 4 | 0 | 0 |
| `cargo test --lib native_n4_cancel_inflight_mcp_cleanup -- --test-threads=1` | 1 | 0 | 0 |
| `cargo test --lib agent_overlay_quota_matrix` | 1 | 0 | 0 |
| `cargo test --test agent_mcp agent_staged_edits_require_host_snapshot_approval -- --test-threads=1` | 1 | 0 | 0 |
| `cargo test --lib native_n4_multiround_staged_runtime -- --test-threads=1` | 1 | 0 | 0 |

- Sau bổ sung assertion approval cũ bị thu hồi, chạy lại riêng `native_n4r2_cancel_before_overlay_publish`: **1 passed / 0 failed / 0 ignored**. Đây là test đã nằm trong nhóm R2, không cộng thành test mới.
- Sau chốt bookkeeping pending wire/receipt, chạy lại đúng nhóm R2 và in-flight: **4/0/0** và **1/0/0**. Không lặp test ACP/overlay không bị thay đổi bởi bookkeeping native.
- Native multiround là regression đường thành công của endpoint receipt mới: vẫn ba request/hai batch, staged read đúng và host review còn hiệu lực khi success.
- Overlay quota và đúng một test ACP approval được chọn vì có chạm publication/context-free branch; không chạy cả suite ACP.
- `cargo fmt --all`, `cargo fmt --all --check`, `git diff --check`: PASS.
- `cargo check --lib --tests`: PASS; chốt production bookkeeping sau đó bằng `cargo check --lib`: PASS. Các lệnh check chỉ compile.
- Có một check trung gian lúc helper valid_reply chưa được thêm báo lỗi thiếu helper; đã bổ sung và các compile/test cuối đều pass. Không tính check trung gian đó vào test counts.
- Giữ Cargo incremental/cache/target directory. Không cargo clean, không CARGO_INCREMENTAL=0.
- **Full suite / cargo test --all-targets: NOT RUN theo yêu cầu.** Không gọi API thật, Remote CI, commit/push hoặc mở N5 CLI.

Logs:
- `.forgerust/tmp/native-n4r2-6a1cc2056fda45d9839d5c7f2bc444ab/`: R2, in-flight, overlay-legacy và ACP-approval.
- `.forgerust/tmp/native-n4r2-final-42368212a0924dd39b4aae68ab2e2c6e/`: check, R2/in-flight/ACP sau guard native; wire-state-check/r2/inflight sau bookkeeping cuối.
- Assertion approval bổ sung và native multiround có output terminal của lượt chạy riêng; không bịa log artifact cho hai lượt đó.

Warnings cũ còn có find_by_slug, inserted_at và unused variables/mut trong tests. Không vô hiệu lint hoặc bỏ test.

## Files và source snapshot

| File | Thay đổi |
| --- | --- |
| `src/modules/mcp/native_operation.rs` | Host cancellation, admission, task-local checkpoints và receipt |
| `src/modules/mcp/mod.rs` | Nối module nội bộ |
| `src/modules/mcp/agent_session.rs` | Optional native side channel quanh dispatcher hiện có |
| `src/modules/mcp/agent_session/native.rs` | Buffer bền qua cancel, registration/receipt, revoke trước drain, giữ owner khi chưa xác nhận |
| `src/modules/mcp/agent_session/native/tests.rs` | Framing, ID, receipt tests |
| `src/modules/files/service.rs` | Checkpoint quanh root lookup |
| `src/modules/tools/edit_overlay.rs` | Gate publication atomic với cancellation |
| `src/modules/agent/bridge.rs` | Test-only receipt probe/publication barrier |
| `src/modules/agent/anthropic/tests/n4.rs` | Receipt assertions và late explicit cleanup cho fixture DB |
| `src/modules/agent/anthropic/tests/n4/r2.rs` | Production publication cancellation test |

Không thêm migration/dependency, không đổi orchestrator loop, catalog edit_commit hoặc policy host approval. Code có summary/function docs Anh–Việt.

SHA-256:
- native_operation.rs: `66343879ae7116a95fcd5119fb9bd1660023e12cb5bdddc204ee3b0a96607477`.
- agent_session/native.rs: `da14e21de55af1f336b530127b296e15be175988850be9efc691f3cd6621046b`.
- agent_session/native/tests.rs: `37df16b8db250964f3c0c1616287bb6418ba8a803dbe47bf55216d164d311752`.
- agent_session.rs: `62075902aef5ce54087f93534d582348a702856dae48f0aad411464aedf5dff0`.
- files/service.rs: `48fe89329dc61d2508d4cd145a4ada84884257fdc7abe5c601650a93e9a5eda0`.
- tools/edit_overlay.rs: `b206536694794bf4c6bd1d9cad6bf8ad95a4d3dd5c3ed0139a8356693d157515`.
- agent/bridge.rs: `2a9811eb65be61167c9b0e1fe9bcaa9388fd1b72be5744f77550a34d60f84103`.
- anthropic/tests/n4.rs: `d158ee9589315ab7b7286c00e84ffe53049d2e8b5e4f03a446618b438d110dc9`.
- anthropic/tests/n4/r2.rs: `e29c09d9b755de8a8ac71e3a4199c90c3a4822e36c13ab4ef5796cd79d5dc596`.

HEAD nền vẫn `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`, branch `ci/phase3-search-validation`; tree dirty/untracked có sẵn được giữ nguyên. Báo cáo R1 không bị ghi đè.

Đã dùng code_search/include_related -> code_read(expected_sha256) trước/sau cho native connector, host session, receipt, FileService và tests. Impl methods không có result riêng được đọc bằng file_read trên đúng file/checksum; related arrays rỗng được giữ là giới hạn evidence, không suy caller/callee từ tên.

## Resource cleanup và nghiệm thu

Fixture dùng schema UUID riêng, migrations và project roots disposable. Project reads/writes/root cleanup qua FileService; tests nhả table lock và join controller/server. Chỉ drop schema do fixture sở hữu, không wildcard cleanup/database ứng dụng. Scratch/log đặt trong `.forgerust/tmp`. Kiểm tra sau lượt test cuối: `native_fixture_schemas_remaining: []`.

**Đạt local trong R2:** persistent partial decoder, host-bound invocation receipts, revoke trước drain, checkpoint FileService/project lookup, atomic cancel-vs-overlay publication và fallback context-free có regression.

**Vẫn PARTIAL:** query đã vào MariaDB và bị khóa quá deadline không có cooperative stop hoặc DB cancellation receipt. R2 không có cơ chế hủy query ở mức DB/connection đã được chứng minh; do đó report phải giữ Unconfirmed tại thời điểm đó. Receipt đến sau chỉ dùng cho explicit join/cleanup, không sửa kết luận lịch sử.

Để đóng gate tổng cần bổ sung cơ chế operation/connection-scoped DB cancellation có evidence query kết thúc và connection được đóng/hoàn trả an toàn, hoặc tiếp tục giới hạn nghiệm thu ở các checkpoint/returned operations đã chứng minh. Không dùng TCP EOF/task abort hay tăng timeout để coi là đã dừng; không claim rollback.
