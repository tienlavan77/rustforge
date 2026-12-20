# Phase N6 — Revision 10 Report

Ngày: 2026-12-13.
Plan SHA-256: `sha256:f5d06f8203401768745594de5a5522c263c779ee2cb49e876e5f6832ac13601a`.

**R10 PARTIAL. Wire protocol/collector offline PASS. Production host activation: BLOCKED: host authorization boundary. Positive production preflight NOT RUN. Live A/B/C NOT RUN. N6 PARTIAL.**

## Tóm tắt báo cáo trước

Đã đọc lại toàn bộ revision-9-rp.md (99 dòng, gồm hướng dẫn R10) trước khi ghi báo cáo này. R9 hoàn thành negative matrix production 13 biến thể và helper output bounded. CLI 6/0/0, proof unit 4/0/0 và collector preflight 1/0/0 PASS ở R9; không cộng số liệu lịch sử vào R10. R9 chưa có positive binding production, caller binary gọi verify_native hoặc đăng ký receipt B ngoài hook test. A/B BLOCKED; live/full-suite/Remote CI NOT RUN. Evidence whole-flow R8 là offline lịch sử. Báo cáo revision-10-rp.md chưa tồn tại; tạo mới, giữ nguyên lịch sử R9.

## Boundary đã kiểm tra và quyết định

Đã áp dụng forgerust-coder/rust-best-practices và truy vết CLI dispatch → native config/binding → NativeBridge::create/authorize, verify_native, HostEditControl::observe_entry, BoundMcpSession::close và collector.

NativeBridge::authorize xác minh **actor ID được đưa vào** đang active/Admin trong MariaDB. Nó không xác thực người điều khiển supervisor là actor đó. Binding CLI hiện lấy actor/project/profile từ trusted-shell environment. Auth middleware HTTP có kiểm tra credential, nhưng chưa có native supervisor được nối với principal đó, policy run/fixture/live hoặc việc cấp capability IPC. AgentRunner hiện có là runner ACP Codex namespace; capability này không phải quyền operator cho native acceptance và không được tái sử dụng để mở route native.

Điều khoản mục 1 của revision-10: “chỉ có FD, nonce, flag ẩn hay biến môi trường không đủ để xác thực operator hoặc cấp authority”; nếu chưa thiết lập trust an toàn, phải ghi “BLOCKED: host authorization boundary”.

Vì vậy R10 **không tạo hidden CLI/env/FD entrypoint tự nhận actor Admin là quyền operator**. Không đưa test seam vào release. Đây là thiếu tích hợp authentication/authorization của supervisor trong code, không phải thiếu API key, thiếu role của user hay lỗi provider. Protocol mới không đóng blocker này; không claim có đường host production đã chạy.

## Phần code đã triển khai

| File | Thay đổi R10 |
| --- | --- |
| src/modules/agent/host_evidence.rs | API thư viện kiểm tra evidence wire bounded và thu child sở hữu |
| src/modules/agent/host_evidence/tests.rs | 9 test mục tiêu cho framing, scope, cardinality, private channel, output và reap |
| src/modules/agent/acceptance.rs | Khai báo module host_evidence; không thay logic verifier |
| src/lib.rs | Re-export API wire để host tích hợp dùng; không thêm CLI/MCP route hoặc quyền |

Đây là **thành phần protocol có trong source production**, chưa có consumer CLI được ủy quyền. API trả WireCompletion chỉ về framing, không trả ReadVerdict/EntryReceipt và không cấp quyền thực thi. Kẻ bất kỳ có thể dựng frame đúng schema; do đó caller phải xác thực supervisor và provenance IPC riêng, không được dùng WireCompletion làm proof A/B.

### Wire schema v1

NDJSON UTF-8 trên reader IPC riêng. Mỗi frame chỉ có version=1, run UUID, session UUID, mode, sequence và event thuộc enum hữu hạn. Scope dự kiến do supervisor pin trước; UUID không phải credential. Không actor/project/profile/path/endpoint/contract/source/text/payload/config trong frame. Field lạ, key JSON trùng, version/type/scope sai bị từ chối.

Mode có thứ tự chính xác:

- preflight: bound → prepared → session_closed → pool_closed → done.
- read: bound → end_turn → session_closed → pool_closed → read_pass → done.
- staged: bound → staged_readback → entry_present → end_turn → session_closed → pool_closed → entry_absent → done.

Preflight không chứa read_pass/entry_absent. Sequence bắt đầu 1, tăng đúng một; không chấp nhận frame thiếu/trùng/dư, reorder hoặc EOF giữa frame. Sau done cần EOF, không công nhận done khi stream còn mở. Cap frame buffer 1024 byte, tối đa 8 frame, deadline tuyệt đối; không lưu lịch sử frame. Read_pass/entry_absent ở đây chỉ là vocabulary wire; chưa có producer production nối với verifier/receipt thật. Schema request/authorization/handshake nhận contract **chưa triển khai**.

Collector nhận Child bằng ownership và evidence reader riêng, drain stdout/stderr đồng thời vào sink, mỗi output cap 65536 byte và đọc thêm một byte để phát hiện vượt. Deadline tổng tối đa 60 giây; lifecycle wire và exit thành công phải cùng đạt. Framing/I/O/output limit/timeout/nonzero exit đều lỗi; kill/wait đúng child sở hữu, không nhận PID caller. Không parse model stdout/stderr thành evidence, không giữ transcript hoặc hash stdout. Test dùng UnixStream::pair/duplex; **chưa thực hiện kế thừa FD giữa supervisor và binary production**. Future collector phải được await; drop/cancel future và toàn bộ process-group descendants chưa được nghiệm thu bởi các test này.

Không sửa agent run, catalog, ACP, transport Messages, FileRead range/checksum, verifier semantic hoặc cancellation/RPC semantics. Không thay collector C cũ bằng wire collector này.

## Validation mục tiêu thực chạy

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_n10_wire_ -- --test-threads=1 | 9 passed / 0 failed / 0 ignored / 221 filtered out |
| cargo test --lib native_proof_ -- --test-threads=1 | 4 passed / 0 failed / 0 ignored / 224 filtered out ở lượt thực chạy |
| cargo test --test agent_native_cli -- --test-threads=1 | 6 passed / 0 failed / 0 ignored; chạy mới, gồm negative matrix R9 |
| cargo check --bin forgerust | PASS, lượt chốt sau re-export |
| cargo build --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Một lượt đầu compile test resolve nhầm agent/tests.rs do module có #[path]; đã chỉ định host_evidence/tests.rs tường minh và chạy lại. Lượt wire đầu 7 test PASS là trung gian; bảng dùng bản cuối 9 test, không cộng hai lượt. Lượt check trung gian có 12 warning unused của module chưa re-export; sau export API đúng cấp thư viện, lượt chốt chỉ còn hai warning cũ find_by_slug/inserted_at, không suppress warning.

Test mới kiểm tra ba mode hợp lệ về wire, 13 biến thể schema/scope sai, missing/duplicate từng frame, reorder, nil run, EOF sớm, bytes UTF-8 sai, frame quá cap, dữ liệu sau done, stream không EOF, fragmented reads, key JSON trùng và bốn observation khác Absent. Output giả ở cả stdout và stderr không thay evidence kênh riêng. Child timeout/overflow và exit 1 được kiểm tra; sau cleanup waitpid trả ECHILD cho đúng PID child đã reap.

Các frame fixture là synthetic, không phải receipt/semantic proof thật. Không chạy positive preflight, whole-flow A/B hoặc B lifecycle lại vì chưa đổi wiring A/B. Không chạy C-RPC/DB-lock matrix, harness=false, all-target/full-suite, Remote CI, live, install CLI, commit hoặc push.

## Phần chưa hoàn tất

1. **BLOCKED: host authorization boundary:** chưa có supervisor native nhận principal được xác thực và cấp một run scope cố định. Không coi FD/nonce/env/actor ID là credential.
2. Chưa có handshake/request envelope nhận contract, trusted binding/profile resolver hoặc pipe được kế thừa trên artifact production. Wire module mới chỉ kiểm tra chiều evidence.
3. A chưa có binary caller đi vào verify_native và phát verdict thật trên IPC; B chưa có production callback đăng ký receipt sau staged readback, bỏ quyền host và thu terminal receipt sau cleanup.
4. Positive fixture schema/project/active-Admin/root và parser/repository seed production chưa provision/chạy; không có bằng chứng catalog/binding/session/pool cleanup positive. Không dùng project 10/schema ứng dụng để thay thế.
5. Chưa có evidence A/B/C live, không chuẩn bị hồ sơ xin duyệt khi host path chưa sẵn sàng.

Để nối tiếp đúng kiến trúc, cần tích hợp supervisor vào đường đã xác thực principal, kiểm tra quyền hiện hành và scope run; chỉ sau đó cấp riêng IPC cho child do supervisor spawn, validate envelope trước side effect và đối chiếu binding production. Việc chọn chính sách authentication/issuer và scope phải được thiết kế rõ trong workstream host; không thêm HTTP debug endpoint hoặc cho caller tự chọn actor rồi suy ra được quyền. Sau đó nối producer A/B vào wire validator và chạy positive preflight disposable trước live.

Đây là phần code còn thiếu, **không phải việc chỉ cần người dùng cấp token hay chạy lại test**. Không khẳng định R10 đã hoàn tất.

## Artifact, nguồn và FileService

- HEAD giữ nguyên 303bdf1ff7fd5f18fccfe567e387b5e234fa5641; không commit/push.
- target/debug/forgerust SHA-256 sau build, đo trực tiếp: `3015f74e893f20c0e92c8f56bef6c628cebbc2aa14d7a81490070b397f8950a9`. Đây là artifact build, không phải claim artifact live đã chạy.
- revision-10-source-manifest.json ghi 54 inputs source/test/Cargo/config dirty/untracked tích lũy; không nhận mọi file là công việc R10. SHA source qua FileService; không lưu/hash key hoặc nội dung config.
- Live config/gateway/model/key/budget NOT LOADED. Giữ POST /v1/messages và anthropic-version 2023-06-01, không retry/fallback. Không có request live hoặc chi phí quan sát.
- Không tạo fixture database hay folder runtime trong lượt này; test dùng bộ nhớ, anonymous local socketpair và child tổng hợp. Không ghi fixture vào database thật, không dùng /tmp hệ thống.
- Dùng code_search(include_related=true) và code_read SHA cho authorize/authenticate, verifier/caller và collector; sau sửa đã đọc lại validate_stream/collect_owned_child và test receipt/cleanup với SHA hiện hành.
- verify_native còn stale_index; fallback file_read acceptance.rs trước sửa SHA sha256:1d7ae771266be7f9fd343045b7a296855556f9baf0d6b3572360dcff5ebebdaa. observe_entry/owner close thiếu method index nên đọc FileService bounded, SHA lần lượt sha256:aba36d9decff646f12eea41ae20d6bfb3bfd9995d3c870092e26b13e12283e1e và sha256:3ded2dceda70bda2a8dc1ae7dfd9ed87bbb7d621f8bb4579948324f0dccdba41.
- Code/report/manifest edits qua FileService. Cargo chạy format/build/check/test; shell chỉ lấy Git inventory, artifact hash và trạng thái process build.

**Có thể nghiệm thu module kiểm tra wire và subprocess collector trong phạm vi test offline trên. Chưa thể nghiệm thu host integration R10 hoặc N6.**

## Hướng dẫn code cho Revision 11

Chi tiết: [Revision 11 — nối supervisor với principal đã xác thực](revision-11.md).

1. Dùng lại wire validator/collector R10. Việc đầu tiên là xác định đường xác thực hiện có và điểm cấp quyền cho **native acceptance**, tách khỏi ACP. `NativeBridge::authorize` kiểm tra membership của actor đã chọn, không chứng minh người yêu cầu là actor đó; FD, nonce, actor ID và env không thay thế xác thực.
2. Nếu thiếu quyết định về nguồn principal, quyền cấp một lần chạy, hoặc thiếu quyền truy cập môi trường fixture để triển khai, **báo owner ngay** với boundary/file:symbol, bằng chứng, phương án đề xuất, việc cụ thể cần owner quyết định hoặc trực tiếp triển khai, và test dùng để xác nhận. Owner sẵn sàng giúp triển khai. Không chờ tới cuối revision, không chỉ báo `BLOCKED` chung chung, và không xin gửi token/key qua chat.
3. Khi có boundary được xác nhận, nối supervisor → scope do host cấp → child/IPC riêng → binding production. Làm positive preflight trên fixture disposable trước, không gọi provider; tách bằng chứng preflight khỏi verdict A và receipt B. Chỉ phát evidence A/B từ verifier/receipt thật, không dùng `WireCompletion` hay frame tổng hợp để thay.
4. Báo rõ phần coder tự làm, phần đang chờ owner, test đã chạy và phạm vi evidence. Nếu owner chưa xác nhận boundary, giữ `BLOCKED: host authorization boundary`; không mở debug route, dùng hook test trong release, nới quyền hay chạy live. N6 vẫn `PARTIAL`.
