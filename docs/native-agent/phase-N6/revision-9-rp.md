# Phase N6 — Revision 9 Report

Ngày: 2026-12-13.
Plan SHA-256: `sha256:2ccf96d24dfb7bd2d05f13b5eec9267a219b332783136046a7c533799edb7d8f`.

**R9: PARTIAL. Production preflight negative matrix: PASS. A/B production host evidence: BLOCKED. Live A/B/C: NOT RUN. N6: PARTIAL.**

## Tóm tắt báo cáo trước khi viết

Đã đọc lại toàn bộ revision-8-rp.md trước khi tạo báo cáo này. R8 có A whole-flow offline qua verify_native PASS, B receipt qua native lifecycle offline PASS và dedicated A/B/C-SSE exit 0. R8 giữ strict range [2,2], fixture A hai dòng kết thúc tại EOF, checksum/current/correlation guards và receipt Absent sau close. Verifier chỉ so phát biểu synthetic đã pin, không đánh giá ngữ nghĩa tự do. Các test R8 là evidence lịch sử, không cộng thành lượt chạy R9.

Giới hạn R8: A được kích hoạt bởi host trong executable cfg(test); B đăng ký receipt qua TEST_ENTRY_RECEIPT cfg(test). Binary production mới có build/preflight thiếu key, chưa có host evidence A/B trên binary. Live, Remote CI và full-suite NOT RUN. File revision-9-rp.md chưa tồn tại; đây là báo cáo mới, không sửa lịch sử R8.

## Kết quả truy vết production boundary

Đường binary hiện có là main → CLI dispatcher → agent::execute/dispatch → agent_native::execute → execute_inner → NativeConfig::preflight → Binding::from_environment → create_project_cli_pool → execute_bound → bind/NativeBridge → TurnRunner/run_prepared → close_pool.

- **A — BLOCKED:** AgentCommand chỉ có Run với backend/prompt/timeout. Branch native gọi execute, không gọi verify_native. verify_native là API thư viện host có thật, nhưng caller whole-flow hiện tại nằm trong fixture cfg(test). Chưa có protocol host trên binary nhận contract đã pin độc lập model, bind actor/project/profile và chuyển verdict bounded sang collector. Chạy agent run thành công hoặc hash stdout không khắc phục khoảng trống này.
- **B — BLOCKED:** NativeBridge::create trả HostEditControl nhưng CLI bind bỏ handle sau setup. NativeConnection chỉ đăng ký observation cho test task-local dưới cfg(test). observe_entry/EntryReceipt và BoundMcpSession::close → EditContext::shutdown là API production thật, nhưng binary chưa có host callback thu receipt trước close. Chưa có evidence B production cho presence/readback/Absent/disk unchanged.
- **Collector:** evidence completion vẫn dựa end_turn_validated → session_closed → pool_closed và child exit; chưa có frame verdict A hoặc receipt B từ production host. Không thêm stdout hash thành semantic proof.
- **C:** không thay cancellation/admission/revoke/drain/termination boundary; không chạy lại C-RPC hoặc DB-lock matrix. R9 không bổ sung live cancellation claim.

Theo mục 1 và 3 của revision-9, giữ A/B BLOCKED khi chưa có host boundary an toàn. Không đưa TEST_PROVIDER/DiscardProbe/hook cfg(test) vào release; không thêm debug command, contract qua model args/env, endpoint override mới, MCP permission hoặc đường bypass CLI binding. Thay đổi thử giữ HostEditControl trong runner đã bỏ vì không tạo được boundary thu evidence và giữ capability thừa.

BLOCKED ở đây là thiếu triển khai host protocol/caller trên binary, không phải lỗi quyền Admin, thiếu API key hay lỗi provider. Không thể giải quyết bằng chạy provider smoke. Báo cáo không đánh dấu host integration production hoàn tất.

## Code bổ sung

File nghiệp vụ thay đổi của R9: tests/agent_native_cli.rs.

1. Thêm native_n9_production_preflight_no_connections, spawn binary production thật với environment được xóa rồi cấp config tổng hợp; không dùng TEST_PROVIDER hoặc endpoint seam cfg(test).
2. Dùng HTTPS Messages URL qua loader/policy host đã có, trỏ tới TCP listener loopback chỉ để phát hiện kết nối. Một listener riêng phát hiện DB connect. Không phục vụ HTTP/SSE, TLS hoặc MariaDB.
3. Matrix 13 biến thể: thiếu key/model, protocol Responses bị từ chối, allowlist rỗng; actor thiếu/zero/âm/không phải số; project thiếu/zero/overflow; profile commit; config file relative. Sau mỗi child được reap, cả hai listener phải WouldBlock, stdout rỗng và diagnostic đúng mã đã redacted.
4. Gia cố helper rejected: đọc đồng thời stdout/stderr với cap 8192 byte mỗi pipe, đọc thêm một byte để bắt overflow, deadline chung 20 giây. Khi I/O/overflow/timeout, kill và wait đúng child sở hữu trước assertion. Không giữ source/prompt/tool payload, không log sentinel credential.
5. Giữ summary và mô tả function/test song ngữ. Thêm manifest nguồn/config redacted tại revision-9-source-manifest.json.

Các ID tổng hợp trong preflight không được resolve và không có DB connection. Không tạo actor/project/schema/root cho lượt này, không đọc/ghi dữ liệu project 10 hoặc schema ứng dụng qua acceptance. Việc tìm source và ghi report dùng MCP FileService của workspace; đây không phải fixture/live request. Không có test filesystem runtime cần thư mục tạm hệ thống.

## Validation thực chạy

| Lệnh | Kết quả R9 |
| --- | --- |
| cargo test --test agent_native_cli -- --test-threads=1 | 6 passed / 0 failed / 0 ignored, gồm matrix mới |
| Chạy trực tiếp target/debug/build/forgerust/6cff96001215016d/out/agent_native_cli-6cff96001215016d --test-threads=1 sau pin artifact cuối | 6 passed / 0 failed / 0 ignored; đây là chạy lại, không cộng với dòng trên |
| cargo test --lib native_proof_ -- --test-threads=1 | 4 passed / 0 failed / 0 ignored / 217 filtered out; unit cfg(test) |
| cargo test --test native_acceptance_harness native_n6_collector_workspace_cli -- --test-threads=1 | 1 passed / 0 failed / 0 ignored / 10 filtered out; preflight, không phải live |
| cargo build --bin forgerust | PASS |
| cargo check --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Compile đầu của helper mới gặp E0716 do borrow temporary reader; đã bind reader vào biến có lifetime đủ dài và chạy lại PASS. Không tính lượt compile lỗi thành test fail/PASS. Hai warning dead-code cũ ProjectRepository::find_by_slug và CodeCacheEntry::inserted_at còn nguyên.

Không chạy native_cli_offline, B whole-flow, canonical/real-chain R8 hoặc C-RPC lại vì các boundary đó không thay đổi. Không lấy PASS lịch sử R8 làm số liệu R9. Không full all-targets, Remote CI, install CLI, commit/push hoặc live.

Negative preflight PASS chỉ xác minh điều kiện bị từ chối trong matrix; không chứng minh actor active/Admin, metadata đúng, catalog đúng hoặc pool/session cleanup trên positive production binding. Các nhánh overflow/I/O/timeout của helper có code cleanup nhưng chưa được fault-injection riêng ở R9.

## Artifact và nguồn

- HEAD: 303bdf1ff7fd5f18fccfe567e387b5e234fa5641; workspace dirty/untracked được giữ.
- Binary production cuối: target/debug/forgerust.
- SHA-256 đo lại trước/sau lượt preflight trực tiếp cuối: `dc80af0bbf7dcbd88f8a425c9a91c125128f793e24794d0ba8fd58dd69613130`.
- Hash cuối trùng R8 nhưng được đo mới; không lấy hash test artifact/HEAD thay cho binary. Một hash trung gian sau build khác hash cuối sau Cargo tiếp tục build; không dùng artifact trung gian để claim pin cho lượt chốt.
- Manifest gồm 52 path source/test/Cargo/config dirty hoặc untracked so với HEAD, gồm work có trước; không nhận toàn bộ inventory là thay đổi R9. SHA source lấy qua FileService; fixture .env tổng hợp không lưu nội dung hoặc digest cấu hình.
- Config inventory redacted: POST /v1/messages, anthropic-version 2023-06-01; preflight dùng model/key giả và loopback. Live gateway/model/key/binding NOT LOADED, không hash key hoặc dump env.

Đã dùng code_search(include_related=true) → code_read(expected_sha256) cho verifier/preflight và tìm lại test/helper sau sửa. code_read verify_native trả stale_index; fallback FileService file_read cho acceptance.rs với SHA thực sha256:1d7ae771266be7f9fd343045b7a296855556f9baf0d6b3572360dcff5ebebdaa. Index không trả method observe_entry/close; dùng file_read bounded tại agent_edits.rs [260,305] (sha256:aba36d9decff646f12eea41ae20d6bfb3bfd9995d3c870092e26b13e12283e1e) và agent_session.rs [310,350] (sha256:3ded2dceda70bda2a8dc1ae7dfd9ed87bbb7d621f8bb4579948324f0dccdba41). Có scoped shell read/rg fallback trong truy vết đầu lượt và method không indexed; không coi index stale là source hiện hành. Test/helper cuối được code_read xác nhận current với SHA sha256:414f0f538dfca4c607f281c8bfc05887198eff0ab686e6af9ebe6eaa4a3d0640. Edits/test/report cuối qua FileService; Cargo dùng cho format/build/test.

## Hồ sơ operator và điều kiện còn thiếu

Hồ sơ hiện **CHƯA SẴN SÀNG DUYỆT LIVE** vì A/B host boundary còn BLOCKED và chưa chọn gateway/model/budget cụ thể. Không hỏi operator duyệt một runner chưa có evidence.

Sau khi có production host protocol, runner cần tự provision đúng một schema/project/actor active/Admin disposable, root dưới .forgerust/tmp, seed FileService và index bằng parser/repository production, cleanup await tài nguyên sở hữu kể cả fail. Host pin contract trước provider request: synthetic_sum trong src/lib.rs, sample.md hai dòng cho A, đúng range [2,2] tại EOF, code/file SHA và statement synthetic như R8. B dùng staged profile, disk snapshot trước/sau, receipt presence → owner discard → Absent; catalog không có edit_commit. Không chèn symbol/graph trực tiếp.

Hồ sơ duyệt sau đó phải pin lại binary/source mới, exact HTTPS gateway/model hỗ trợ Messages, prompt/source synthetic + tool catalog + toàn bộ tool-result continuations gửi đi, max_tokens 4096/request, tối đa 8 request/ca gồm continuations, ba ca tối đa 24 request, timeout dự kiến 30 giây/ca và cleanup 10 giây, timeout request không vượt deadline lượt, budget tiền cụ thể, mỗi ca một lượt không retry. Đây là giới hạn đề xuất từ policy hiện hành, chưa là approval hoặc live run. Nếu chỉ Responses thì BLOCKED: protocol mismatch, không sửa ACP/fallback.

| Acceptance | Trạng thái |
| --- | --- |
| Negative preflight production, 13 biến thể không TCP/DB | PASS |
| Verifier unit offline R9 | PASS, 4/0/0 |
| A host verdict trên binary production | BLOCKED — chưa có trusted binary host protocol/caller |
| B native receipt trên binary production không test hook | BLOCKED — chưa có receipt registration/collector wiring |
| Positive disposable binding/fixture production | NOT VERIFIED / chưa provision |
| A live | NOT RUN |
| B live | NOT RUN |
| C-SSE live / C-RPC live | NOT RUN |
| Remote CI / full-suite | NOT RUN |

Có thể nghiệm thu phần bổ sung preflight và bounded subprocess capture. Chưa thể nghiệm thu toàn bộ R9 host integration hoặc N6; giữ PARTIAL.

## Hướng dẫn code cho Revision 10

Chi tiết: [Revision 10 — triển khai kênh evidence host production](revision-10.md). R10 xử lý blocker bằng một đường gọi host thực trên `forgerust`, không lặp lại negative preflight và không chỉ giữ thêm `HostEditControl` trong runner.

1. **Host protocol:** triển khai kênh local riêng giữa supervisor và binary do nó spawn, với schema/version cố định và I/O bounded. Contract được pin từ fixture, đối chiếu với binding đã resolve; không cấp quyền qua contract, config/env, prompt hoặc MCP. Không sửa hành vi `agent run` thường, không mở debug/network route.
2. **A:** nối host caller tới `verify_native`; chuyển `ReadVerdict`/mã lỗi bounded từ verifier thật sang collector. Giữ range `[2,2]` tại EOF, checksum, current/stale và correlation. Không coi exit 0 hoặc stdout hash là verdict.
3. **B:** đăng ký đúng entry bằng production API sau staged readback và trước close; chỉ giữ `EntryReceipt` sau đăng ký. Thu `Absent` sau owner discard, kiểm tra disk qua FileService; lỗi scope/session/storage hoặc thiếu receipt không phải `Absent`.
4. **Positive preflight:** chạy production binary với fixture disposable đã bind thật, xác minh catalog theo profile, contract/observation setup và owner cleanup. Nhánh preflight phải dừng trước provider, không tự sinh verdict A hoặc chứng nhận discard B. Giữ negative preflight R9 và kiểm tra collector từ chối frame sai/thiếu.
5. **Gate:** báo riêng production preflight, A/B offline và live; nếu kênh host chưa thể làm an toàn, giữ `BLOCKED` theo ca. Không gọi provider live hay xin duyệt khi host path chưa sẵn sàng; không thay ACP hoặc cancellation semantics. N6 vẫn `PARTIAL`.
