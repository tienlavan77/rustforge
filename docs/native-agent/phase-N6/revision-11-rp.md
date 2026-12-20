# Phase N6 — Revision 11 Report

Ngày: 2026-12-13.

**R11 PARTIAL. Principal issuer và disposable preflight nội bộ: PASS targeted. IPC producer/consumer trên binary production: NOT VERIFIED. Live A/B/C: NOT RUN. N6 PARTIAL.**

## Tóm tắt R10

R10 đã thêm wire validator/collector bounded với 9 test offline, verifier 4/4, CLI preflight 6/6 và build/check/format PASS. R10 vẫn thiếu issuer/principal xác thực cho supervisor; wire completion chỉ kiểm tra framing, không xác thực producer và không phải verdict A/receipt B. Positive production preflight, A/B production, live và Remote CI chưa chạy.

## Triển khai R11

Đã dùng chung xác thực JWT và truy vấn MariaDB user/roles của Authentication Middleware:

- JWT phải đúng issuer, audience, expiry và JTI.
- User phải active.
- Role Admin được đọc lại từ MariaDB; không tin role trong JWT hoặc boolean caller.
- Actor lấy server-side từ claims subject.
- Token không được lưu hoặc ghi log.

Đã thêm NativeIssuer và NativeRunScope. Issuer bind project fixture do host provision, tạo scope gắn issuer/run/session/actor/project/profile/deadline, chống replay và giới hạn lifetime. consume_preflight xác thực lại issuer, project, profile, deadline, actor và role hiện hành. Provider luôn bị chặn trong R11; đây chỉ là preflight.

Đã thêm native_n11_issuer_disposable_database:

1. Tạo schema/project/actor Admin disposable.
2. Ghi root, metadata và fixture qua FileService.
3. Tạo JWT synthetic theo AuthSettings.
4. Cấp scope server-side.
5. Chạy production binding/catalog/owner close trong pool riêng, không gọi provider.
6. Thu hồi role rồi xác nhận consume bị Forbidden.
7. Đặt user inactive rồi xác nhận cấp scope bị Unauthorized.
8. Cleanup root/schema đúng owner.

Không dùng project 10, schema ứng dụng hoặc wildcard cleanup.

## Files changed

- src/modules/auth/middleware.rs: tách VerifiedPrincipal và authenticate_principal dùng chung.
- src/modules/agent/host_authorization.rs: NativeIssuer, server-side actor mapping, scope/replay/expiry/profile guards và preflight.
- src/modules/agent/host_authorization_tests.rs: credential, scope/replay và disposable MariaDB tests.
- src/modules/agent/acceptance.rs: expose authorization module.
- docs/native-agent/phase-N6/revision-11-source-manifest.json: manifest redacted.

Không thay wire R10, ACP, agent run thường, provider transport hoặc cancellation.

## Validation

- cargo test --lib native_n11_issuer_ -- --test-threads=1: 3 passed, 0 failed, 0 ignored.
- cargo test --lib native_n10_wire_ -- --test-threads=1: 9 passed, 0 failed, 0 ignored.
- cargo check --bin forgerust: PASS.
- cargo build --bin forgerust: PASS.
- cargo fmt --all --check: PASS.
- git diff --check: PASS.

Không chạy full suite, Remote CI, DB-lock matrix, install CLI, commit/push hoặc provider live.

## Acceptance

| Phạm vi | Trạng thái |
| --- | --- |
| JWT + MariaDB principal resolution | PASS targeted |
| Server-side actor mapping/Admin recheck | PASS targeted |
| Replay/expiry/profile/mode guards | PASS targeted |
| Disposable schema/project/root preflight | PASS, 1 test |
| Wire validator/owned-child collector | PASS, 9 tests |
| Authenticated supervisor → inherited IPC handshake | NOT VERIFIED |
| Binary A caller → verify_native | NOT RUN |
| Binary B receipt → EntryReceipt | NOT RUN |
| A/B/C live | NOT RUN |
| Remote CI/full-suite | NOT RUN |

R11 chưa nối NativeIssuer vào supervisor process thật, chưa có request/handshake IPC versioned, inherited FD provenance hoặc producer A/B trên binary production. Vì vậy không đánh dấu host integration hay N6 hoàn tất.

## Artifact và phương pháp

- HEAD vẫn 303bdf1ff7fd5f18fccfe567e387b5e234fa5641.
- target/debug/forgerust SHA-256: 0dee6084b88e41bba45442f02654002eabc2d2dfecee6bffb79c6e49ee2f042e.
- Inventory gồm 57 dirty/untracked source/test/Cargo inputs tích lũy; không nhận toàn bộ là work R11.
- Live gateway/model/key/budget chưa load; policy vẫn POST /v1/messages, anthropic-version 2023-06-01.
- Dùng code_search → code_read; fallback FileService bounded khi index stale hoặc symbol chưa indexed.
- Code/report/manifest qua FileService; không dùng /tmp hệ thống.

**Kết luận: R11 hoàn tất principal issuer và disposable preflight targeted. Supervisor IPC, A/B production và live vẫn chưa nghiệm thu; N6 giữ PARTIAL.**


## Bổ sung ngày 2026-12-13 — Supervisor IPC thật và producer A/B

### Tóm tắt báo cáo trước khi bổ sung

Phần báo cáo trước ghi R11 PARTIAL: principal issuer/Admin recheck và disposable preflight đã có targeted PASS (issuer 3, wire 9); chưa nối supervisor vào child production, chưa kiểm chứng inherited IPC, chưa có producer A/B production. Live A/B/C, full-suite, Remote CI và install CLI chưa chạy. Các phần phía trên được giữ làm lịch sử; trạng thái triển khai mới bên dưới thay thế nhận định còn thiếu IPC/producer, không biến preflight hoặc offline tests thành live PASS.

### Triển khai bổ sung

- Thêm NativeSupervisor: consume scope xác thực hiện hành, spawn binary production với socketpair riêng, handshake versioned bằng challenge/PID đúng child sở hữu; stdin null, stdout/stderr bounded và không làm evidence.
- Child không có quyền chỉ vì có FD 3. Grant HS256 dùng authority JWT độc lập được cấu hình trên host, audience riêng, gắn run/session/actor/project/profile/schema/challenge/PID/plan SHA, expiry và provider policy SHA. Token/contract không nằm trong argv/env; không log secret hoặc hash credential.
- Request length-prefixed tối đa 32768 byte, strict Serde fields, bắt buộc EOF sau đúng một envelope; từ chối version/signature/scope/plan sai trước side effect tương ứng. Child xác thực lại JWT và role Admin từ MariaDB; grant được consume nguyên tử dùng một lần.
- Chỉ chấp nhận schema generated forgerust_mcp_test_<32 hex>; child chọn server DB từ Settings tin cậy, chỉ thay tên schema đã ký. Root canonical được FileService resolve và giới hạn dưới .forgerust/tmp; metadata phải đúng project. Không mở HTTP/debug/MCP endpoint mới.
- Producer A gọi cùng lõi verify_execution được verify_native sử dụng, giữ exact range/checksum/current/correlation và terminal cleanup. read_pass chỉ được tạo từ ReadVerdict::Pass.
- Producer B dùng staged_evidence production: bind đúng actor/project/native session, correlated edit rồi exact staged file_read, kiểm checksum/content/range; đăng ký EntryReceipt của đúng owner. Sau close chỉ chấp nhận Absent và snapshot disk trước/sau qua FileService phải giống nhau. Không dùng hook cfg(test) để tạo proof production, không expose edit_commit.
- execute_host dùng explicit binding/pool và transport Anthropic Messages hiện có. Live cần ProviderConsent gắn đúng plan và policy không chứa secret; child kiểm lại policy trước gọi provider. Preflight không load hoặc gọi transport provider.
- Supervisor giữ ownership task khi caller drop, signal cancel rồi kill/reap child process group; shutdown await mọi task kể cả khi task trước lỗi. Cleanup chỉ xóa grant row đúng run/project/actor. Test cancellation barrier chỉ phục vụ test, không tạo authority hoặc evidence.
- Migration mới: 20261213000100_native_host_grants.up.sql/down.sql. Test apply trong schema disposable và dọn đúng schema sở hữu; không chạy migrate chủ động trên schema ứng dụng.
- Expose API embedding NativeSupervisor/NativeIssuer/NativeRunScope/NativeHostPlan/NativeHostProfile/ProviderConsent/StageContract qua lib.rs. Hidden native-host-child chỉ là child transport, tự gọi không cấp quyền.

### Files bổ sung/thay đổi trong lượt này

- src/modules/agent/supervisor.rs và supervisor_tests.rs.
- src/modules/agent/staged_evidence.rs.
- src/modules/agent/acceptance.rs, host_authorization.rs, bridge.rs, bridge/tests.rs.
- src/modules/agent/anthropic/tests/n6r4.rs.
- src/cli/commands/agent_native.rs, src/cli/command.rs, src/cli/dispatcher.rs, src/lib.rs.
- migrations/20261213000100_native_host_grants.up.sql và .down.sql.
- Manifest/report R11.

Workspace có thay đổi tích lũy từ các revision trước; inventory không đồng nghĩa toàn bộ là thay đổi mới của R11.

### Validation thực chạy

| Lệnh | Kết quả | Phạm vi |
| --- | --- | --- |
| cargo test --lib native_supervisor_ -- --test-threads=1 | 6 passed, 0 failed, 0 ignored | Signed admission, framing bounds, atomic replay, hidden child thiếu authority, production preflight cả hai profile, canceled caller kill/reap |
| cargo test --lib native_n11_issuer_ -- --test-threads=1 | 3 passed, 0 failed, 0 ignored | Issuer/auth/scope với disposable MariaDB |
| cargo test --lib native_proof_ -- --test-threads=1 | 4 passed, 0 failed, 0 ignored | Proof A regression |
| cargo test --lib native_n8_range_mismatch_real_chain -- --test-threads=1 | 1 passed, 0 failed, 0 ignored | RangeMismatch vẫn bị từ chối đúng |
| cargo test --lib native_n6_whole_cli_flow -- --test-threads=1 | 1 passed, 0 failed, 0 ignored | Whole-flow offline A/B/C; B production proof được gọi trong flow |
| cargo test --lib native_staged_proof_fail_closed -- --test-threads=1 | 1 passed, 0 failed, 0 ignored | Production MCP edit/read/receipt; sai checksum, thiếu readback, foreign actor fail-closed |
| cargo test --lib native_n10_wire_ -- --test-threads=1 | 9 passed, 0 failed, 0 ignored | Wire/collector regression |
| cargo test --test agent_native_cli -- --test-threads=1 | 6 passed, 0 failed, 0 ignored | CLI/R9 preflight regression |
| cargo check --bin forgerust | PASS | Production compile |
| cargo build --bin forgerust | PASS | Production artifact |
| cargo fmt --all --check | PASS | Format sau thay đổi |
| git diff --check | PASS | Whitespace |

Các dòng là các lần chạy riêng, không cộng thành full-suite PASS. Hai warning cũ: ProjectRepository::find_by_slug và CodeCacheEntry::inserted_at.

Production IPC tests thực sự spawn target/debug/forgerust, không spawn binary stub. Preflight cả ReadOnly/Staged PASS qua binding/catalog/session/pool close với fixture được FileService tạo và production parser/repository index. Cancel test thực sự spawn child, hủy caller rồi await supervisor.shutdown, xác nhận child đã reap và grant của run đã dọn.

### Artifact và phương pháp bổ sung

- Binary SHA-256 trước và sau lần chạy supervisor cuối: e1314482943335a25c3357573571194843342fca9c348d322653b5c2ccd435e1.
- Manifest bổ sung snapshot hiện tại: 63 source/test/Cargo/migration inputs; 62 SHA qua FileService, một synthetic .env fixture không hash.
- Dùng code_search → code_read với checksum cho child_entry, execute_host, staged_evidence::verify; các phần thiếu/stale index dùng bounded FileService fallback. Code/report/manifest cuối được đọc/ghi qua FileService. Một số patch ban đầu trong lượt triển khai dùng shell/apply_patch fallback; không tuyên bố mọi mutation lịch sử đều qua FileService.
- Không chạy full-suite, Remote CI, DB-lock matrix, install CLI, commit/push hoặc live provider trong lượt này theo phạm vi R11.

### Acceptance cập nhật

| Phạm vi | Trạng thái hiện tại |
| --- | --- |
| Authenticated issuer → signed owned-child IPC → production preflight | PASS targeted trên binary production |
| Replay/strict framing/authority negative paths | PASS targeted |
| Caller cancellation → supervised child kill/reap/own-grant cleanup | PASS targeted |
| Producer A/B production wiring | IMPLEMENTED; build/check PASS |
| A/B verifier/readback/receipt offline regression | PASS targeted |
| A/B evidence thu từ binary production khi provider thực thi | NOT RUN |
| A/B/C live trên production artifact | NOT RUN |
| Full-suite/Remote CI/install CLI | NOT RUN theo phạm vi |

**Đã gỡ blocker triển khai supervisor IPC và nối producer A/B, không cần owner viết thêm adapter hoặc chỉ điểm boundary. N6 vẫn PARTIAL về nghiệm thu live: chưa có A/B/C provider evidence trên artifact production.** Mục 4 của revision-11.md tách live khỏi công việc gỡ blocker; không gán live PASS từ preflight/offline tests. Linux/Unix socketpair là nền tảng đã kiểm chứng; không tuyên bố portability sang Windows.


## Đính chính ngày 2026-12-13 — Phần còn thiếu để chạy live A/B/C

### Tóm tắt trạng thái trước cập nhật

Supervisor IPC/production preflight đã PASS targeted; producer A/B đã nối vào production và proof/readback/receipt có offline regression PASS. Chưa có bằng chứng A/B/C gọi provider thật; full-suite/Remote CI chưa chạy. Giữ nguyên các kết quả và lịch sử phía trên.

### Khoảng trống triển khai

Nhận định trước rằng “chỉ còn chưa chạy live” chưa đầy đủ. Hiện chưa có runner/lệnh CLI chạy trọn bộ nghiệm thu live A/B/C: provision fixture disposable, cấp scope qua issuer xác thực, gọi supervisor với plan từng ca, điều phối cancellation phù hợp và lưu kết quả có kiểm chứng.

API embedding và hidden native-host-child không thay thế runner này; không hướng dẫn operator gọi trực tiếp child để tự cấp quyền. Tests/native_acceptance_harness.rs hiện là collector regression offline, không phải lệnh chạy live.

### Cách nghiệm thu cần triển khai

1. Provision schema/project/actor disposable và source tổng hợp trong .forgerust/tmp; đọc/ghi fixture qua FileService, index qua production parser/repository. Không dùng project 10 hoặc dữ liệu ứng dụng.
2. Pin binary SHA và cấu hình provider đã redacted: gateway/model, giao thức POST /v1/messages, timeout/token/request cap; giữ credential trong runtime, không ghi vào report/log.
3. Cấp scope bằng issuer với principal xác thực, mapping actor server-side; live dùng gate riêng gắn đúng plan/provider policy.
4. Ca A: gọi provider thật, agent search/read fixture; verifier kiểm exact range [2,2], checksum/current/correlation và session/pool close trước ghi PASS.
5. Ca B: gọi provider thật, sửa staged rồi đọc lại; kiểm checksum/content/range, receipt đúng owner sau discard, snapshot disk không đổi; không commit/publish.
6. Ca C: nghiệm thu riêng cancellation khi provider đang stream (C-SSE) và khi tool đang chạy (C-RPC), xác nhận revoke/drain/receipt theo đúng invocation và cleanup. Không dùng test kill/reap child để thay bằng chứng cancellation live hoặc gọi cancellation là rollback.
7. Thu evidence từ kênh host tin cậy, ghi kết quả riêng từng ca; thiếu bằng chứng giữ NOT VERIFIED/Unconfirmed. Await cleanup đúng tài nguyên sở hữu kể cả khi fail.

### Acceptance sau đính chính

- Supervisor IPC và producer A/B: triển khai đã có, evidence targeted như bảng trước.
- Runner điều phối nghiệm thu live trọn bộ A/B/C: CHƯA HOÀN TẤT.
- A/B/C live trên production artifact: NOT RUN.
- N6: PARTIAL cả về runner nghiệm thu và bằng chứng live; chưa đủ điều kiện đánh dấu COMPLETED.
- Lượt cập nhật này chỉ bổ sung báo cáo theo yêu cầu, không sửa code hoặc chạy thêm test/provider.

## Hướng dẫn code cho Revision 12

Chi tiết: [Revision 12 — runner nghiệm thu live có kiểm soát](revision-12.md).

1. **Runner production còn thiếu:** triển khai một runner/CLI host được ủy quyền để provision fixture disposable, cấp `NativeRunScope`, chọn đúng `NativeHostPlan` cho A/B/C, spawn binary production qua `NativeSupervisor` và thu evidence từ IPC tin cậy. Không hướng dẫn operator gọi hidden child trực tiếp, tự cấp actor hoặc tự tạo scope.
2. **Owner cần hỗ trợ nếu vướng:** báo ngay owner nếu thiếu gateway/model đã phê duyệt, `ProviderConsent`, principal/issuer runtime, quyền provision schema/project disposable, hoặc môi trường Unix process-group/IPC. Nêu rõ `file:line`/symbol, lỗi thực tế, boundary cần owner quyết định hoặc triển khai, dữ liệu synthetic cần dùng, và test xác nhận. Không xin token/API key/DB credential qua chat, không ghi secret vào report. Nếu owner chưa cung cấp consent hoặc boundary, giữ `BLOCKED`/`NOT READY`, không gọi live.
3. **Tách rõ ba gate:** (a) runner/fixture/preflight offline; (b) provider consent và redacted configuration; (c) live evidence A/B/C. Preflight không được phát `read_pass`/`entry_absent` giả và không được gọi provider. Provider consent phải bind binary SHA, source/config manifest, gateway/model, `POST /v1/messages`, token/request/time budget, request cap và policy SHA; thiếu một trường thì dừng trước request.
4. **A/B/C live:** A kiểm tool correlation, exact range/checksum/current và cleanup trước verdict; B stage/readback/receipt đúng owner, close/discard rồi `Absent`, disk snapshot không đổi, không commit; C tách C-SSE và C-RPC, giữ revoke-before-drain, receipt đúng invocation và `Unconfirmed` khi thiếu termination evidence. Mỗi ca tối đa theo consent, không retry/fallback hoặc chuyển `/v1/responses`.
5. **An toàn và báo cáo:** collector bounded, không lưu prompt/source/tool payload/raw transcript/credential; cleanup/reap đúng tài nguyên owner kể cả assertion fail. Báo riêng runner, preflight, A, B, C-SSE, C-RPC, provider errors, cleanup và chi phí; local/live/Remote CI không gộp. Nếu chưa có runner hoặc consent, N6 vẫn `PARTIAL`.
