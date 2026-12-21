# Fix session context — Phase 0–1

Ngày: 2026-12-20. Trạng thái: **PASS targeted offline cho bounded projection năm lượt**.

## Trạng thái trước triển khai

Chưa có report riêng cho kế hoạch này. Đã đọc `fix-session-limit.md` và báo cáo tổng hợp `status-review-rp.md`: history gửi provider trước đây lấy mọi completed exchange và có thể vượt guard 196.608 byte trước I/O. Auto-resume, SSE/isolation/cancel và full regression vẫn còn gate riêng; không dùng kết quả context để đóng các gate đó.

Owner chốt tối đa năm exchange chat cũ; giữ nguyên tool chain hiện tại, cho phép degraded suffix khi history cũ không vừa. Không thêm giới hạn request/turn/provider round/tool call. Message_file vẫn là nguồn nội dung; timeline giữ event/reference theo implementation hiện tại.

## Thay đổi

- Thêm `context.rs`: planner thuần reserve message hiện tại trước, chọn suffix tối đa năm exchange completed mới nhất; bỏ failed/pending, giữ cặp user/assistant và thứ tự. Gặp exchange quá lớn thì dừng, không nhảy sang lượt xa hơn.
- Nối `provider_history` vào planner, giữ `ChatRequest::validate` làm guard cuối. Log chỉ ghi policy/count/bytes/degraded; không ghi nội dung.
- Thêm `AppError::ContextBudgetExceeded`, HTTP 400 và mã `CONTEXT_BUDGET_EXCEEDED`; giữ `SESSION_BUSY`, `REQUEST_ID_REUSE`, `TIMELINE_CONFLICT` tách biệt.
- Chuỗi tool của lượt đang chạy không bị window theo số lượng. Guard serialize 8 MiB hiện có chuyển vào helper dùng chung, trả context error trước dispatch nếu vượt; không thay hard cap thành token budget.
- Không đổi storage cap, schema DB, protocol tool, provider round count hoặc nội dung transcript. Không summary/compaction, tokenizer hay provider continuation mới trong Phase 0–1.

## Evidence mới

Lệnh:

```bash
FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 CARGO_BUILD_JOBS=1 cargo test --lib modules::chat_sessions::service::tests::context_tests -- --include-ignored --test-threads=1
```

Kết quả cuối: **6 passed / 0 failed / 0 ignored**, 307 filtered out.

- Matrix 0/5/8/50/51/120 completed exchanges; transcript encode trước/sau không thay đổi.
- Reproduce legacy byte guard rồi projection năm lượt fit; recent exchange quá lớn chỉ gửi message mới và đánh dấu degraded. Test exact-fit/reject với budget nhỏ ở planner.
- Failed/pending, whitespace và error-category separation.
- Loopback HTTP thực qua cả Anthropic Messages và OpenAI Responses: request đầu 11 messages; round kế giữ nguyên call/result; budget reject trước I/O có zero dispatch.
- Disposable MariaDB schema `forgerust_mcp_test_context_<random>` với migrations, user/project/profile tổng hợp và FileService root trong `.forgerust/tmp`: seed 51 completed exchanges vượt legacy guard, gửi qua production `message`/MCP/provider, xác minh provider nhận năm cặp; history vẫn đủ 52 lượt. Retry không dispatch lại; reuse content khác, owner/project mismatch và session lock chặn trước provider. Tool đọc file không tồn tại ghi ToolResult lỗi và tiếp tục provider; timeline checksum hỏng vẫn `TIMELINE_CONFLICT`, zero dispatch.
- Fixture cleanup root/schema sau success hoặc panic trong phần scenario; không seed hoặc mutate database nghiệp vụ. Toàn bộ provider là loopback fixture, không gọi gateway thật.

Lần integration đầu FAIL tại retry sau `history()` do advisory reader lock close-on-drop chưa được MariaDB nhả ngay. Fixture hiện đợi `IS_FREE_LOCK` có giới hạn trước thao tác kế tiếp; không retry provider/message hoặc sửa lock production. Lỗi lifecycle reader lock tổng thể vẫn thuộc workstream riêng.

## Phạm vi và giới hạn

- Mandatory user message hiện đã có guard input 65.536 byte, thấp hơn legacy budget: ca message tự vượt budget kiểm tại planner thuần với budget truyền vào; không tuyên bố đã đi qua production HTTP cho ca không thể đạt với policy hiện tại.
- Test context không thay thế full lifecycle fault-injection, concurrent owner/revoke, cancellation/timeout, PTY, full regression hoặc Remote CI. Không claim N6 hoàn tất.
- Chưa tự tóm tắt quyết định nằm ngoài năm lượt; chúng vẫn lưu trong message_file nhưng không tự đưa vào context. Phase 2–4 còn lại: token budgeting, summary checkpoint và provider continuation; auto-resume server là hạng mục khác.

## Kiểm tra compile

- `cargo fmt --all --check`: PASS.
- `CARGO_BUILD_JOBS=1 cargo check --all-targets`: PASS; warnings hiện hữu, không chạy full test suite.
- `git diff --check` trên các source context/error đã sửa: PASS.
- Cập nhật test parse server enum cũ để all-target compile được; đây là sửa tương thích CLI lifecycle đã có, không thay context policy.
- `CARGO_BUILD_JOBS=1 cargo build --bin forgerust --bin forgerust-server`: PASS. `install-bin --force` cài cả hai binary mới vào `~/.local/bin`; không restart server production trong lượt này.

## Phase 2 — estimator và guard tại wire dispatch, 2026-12-20

### Tóm tắt trước cập nhật

Phase 0–1 đã có planner năm exchange, error context riêng, 6 targeted tests bao gồm disposable MariaDB và loopback hai provider. Chưa có token counter/model capability, summary hay provider continuation mới. Reader advisory lock race đã ghi riêng; không sửa lock production trong nhiệm vụ context.

### Đã triển khai

- Thêm `agent_profiles/context_budget.rs`, gọi từ body builder thực của Anthropic `chat_round` và OpenAI `round` ngay trước HTTP send của **mỗi round**.
- Ước lượng toàn JSON body (bao gồm schema tool, instructions nếu body có, arguments/results/history, effort/output parameters); reserve lấy đúng output cap. Counter source `serialized_utf8_byte_upper_estimate_v1`, protocol allowance 1.024. Không log nội dung/payload/credential.
- Capability host cấu hình qua `FORGERUST_CHAT_CONTEXT_CAPABILITIES`, match endpoint + model chính xác; không suy từ tên model. Trigger có capability: `min(400000, context_window - 8192)`. Thiếu capability: operational fallback 262.144 đơn vị ước lượng, không tuyên bố là window model thật. Hướng dẫn cấu hình chi tiết trong kế hoạch.
- Đúng ngưỡng bị reject bằng `CONTEXT_BUDGET_EXCEEDED` trước HTTP dispatch. Byte cap wire 8 MiB vẫn giữ riêng. Không mutate history, không cắt call/result, không replay effect hoặc thêm trần request/turn/round.

### Validation

`CARGO_BUILD_JOBS=1 cargo test --lib context_ -- --test-threads=1`: **12 passed / 0 failed / 1 ignored**, 302 filtered out. Test MariaDB mặc định ignore, không tính PASS trong run này.

- Boundary 399.999/400.000/400.001 với capability synthetic lớn hơn; model window synthetic nhỏ hơn, reserve, safety margin, Unicode và byte cap.
- Loopback cả Anthropic/OpenAI: tool catalog lớn → zero dispatch; sau round một, result lớn → không dispatch round hai, không replay tool một; context hợp lệ giữ nguyên protocol chain.
- Các test projection Phase 1 trong cùng filter vẫn PASS. Đây là kiểm thử local/offline, không phải provider live hoặc Remote CI.

### Giới hạn

Estimator từ byte là heuristic bảo thủ, **không phải tokenizer chính xác và không bảo đảm upper bound với mọi gateway**; có thể từ chối sớm. Fallback không chứng minh tương thích mọi model nhỏ; host phải cấu hình window đã xác minh theo endpoint/model nếu cần. Chưa usage calibration hoặc input-cap riêng từng model. Summary/recount sau compaction thuộc Phase 3; khi hiện tại vượt trigger, không tự compact hoặc retry. Phase 2 đạt local cho lát estimator/wire guard, không claim mọi capability/model hoặc toàn bộ fix-session đã hoàn tất.

## Phase 3 — deterministic checkpoint nền tảng, 2026-12-20

### Tóm tắt trước cập nhật

Phase 0–1 đã giới hạn projection provider ở năm exchange gần nhất mà không thay transcript; Phase 2 đã thêm estimator body trước dispatch cho Anthropic/OpenAI. Report trước vẫn ghi summary compaction, provider continuation và full lifecycle là phần chưa hoàn tất. Các giới hạn request/turn/tool-round vẫn không được thêm.

### Đã triển khai

- Thêm migration `20261220000100_chat_context_checkpoints` với scope khóa `(session_id, owner_user_id, project_id)`, policy/generation, watermark `covered_through_sequence`, prefix digest, summary checksum, bounded summary tối đa 65.536 bytes, byte estimate và counter source.
- Thêm `src/modules/chat_sessions/checkpoint.rs`: summary deterministic JSON schema `deterministic_prefix_v1`, chỉ lấy completed exchanges ngoài cửa sổ raw năm lượt; snippet user/assistant bị giới hạn 256 bytes và không gọi provider để tự tóm tắt.
- Checkpoint được publish sau khi message JSONL canonical và timeline đã persist. Nếu publish lỗi, transcript vẫn là nguồn đúng và checkpoint cũ không bị xóa.
- Khi session recover, checkpoint được đọc trong đúng owner/project/session scope và validate lại prefix digest + summary checksum; checkpoint stale/corrupt chỉ bị bỏ qua và ghi warning, không chặn đọc transcript.
- Không thay message file, không rewrite timeline, không đưa summary vào `ChatRequest` ở phase này vì DTO provider hiện là text-only; provider history vẫn dùng policy năm exchange đã kiểm thử.

### Validation

```text
cargo fmt --all --check: PASS
cargo test --lib modules::chat_sessions::checkpoint -- --test-threads=1: 1 passed / 0 failed / 0 ignored
```

Unit test chứng minh summary deterministic, watermark bounded và transcript sửa sau checkpoint bị từ chối bằng stale prefix checksum. Migration embedding test được cập nhật để yêu cầu binary chứa migration Phase 3.

### Trạng thái và giới hạn

Phase 3 hiện **PARTIAL**: checkpoint storage/validation đã có, nhưng summary chưa được đưa vào provider payload và chưa có MariaDB disposable evidence cho migration/upsert/recovery, crash fault-injection, hay full regression/Remote CI. Đây là chủ ý để giữ contract `ChatRequest` an toàn; không đánh dấu compaction hoàn tất và không tuyên bố session dài đã tự động nhớ toàn bộ prefix.

## Phase 3 — MariaDB checkpoint evidence, 2026-12-20

### Tóm tắt trước cập nhật

Checkpoint deterministic đã có migration, bounded summary, checksum validation và publish additive. Unit test đã PASS, nhưng report còn thiếu kiểm chứng MariaDB production cho upsert, scope owner/project và đọc checkpoint sau migration.

### Bổ sung

- Mở rộng disposable production flow `session_database_flow` để chạy `checkpoint::build/save/load/validate` trên schema MariaDB mới được migrate.
- Xác minh checkpoint được đọc lại đúng session/owner/project; owner khác không đọc được row.
- Transcript fixture không bị thay đổi bởi checkpoint; checkpoint chỉ lưu metadata và summary trong bảng riêng.
- Khi transcript synthetic không khớp prefix digest, recovery ghi `stale context checkpoint ignored` và tiếp tục dùng transcript canonical.

### Evidence

```text
FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib session_database_flow -- --ignored --test-threads=1 --nocapture
1 passed / 0 failed / 0 ignored
finished in 5.84s
```

Migration chạy thành công trong fixture (`Database migrations completed`), provider loopback và tool flow hiện có vẫn PASS trong cùng ca. Warning stale checkpoint là expected evidence cho nhánh reject checksum, không phải test failure.

### Trạng thái

Phase 3 vẫn **PARTIAL**: storage, deterministic build, MariaDB scope, stale validation và local provider projection đã có. Chưa có MariaDB/provider body evidence riêng cho summary sau khi nạp checkpoint, crash fault-injection giữa checkpoint publish, hay full regression/Remote CI. Provider continuation vẫn là Phase 4.

## Phase 3 — stale/fault/regression evidence, 2026-12-20

### Tóm tắt trước cập nhật

Phase 3 đã có checkpoint storage, checksum/watermark, MariaDB disposable flow và summary projection local. Các gate còn lại là chứng minh stale summary không đi vào request, transcript bất biến khi publish lỗi, và chạy targeted context regression.

### Bổ sung

- Thêm test stale checkpoint đổi `prefix_digest`; validation thất bại và `provider_history` không có marker summary.
- Thêm fault simulation trước publish và sau publish: cả hai nhánh đều giữ byte encode transcript nguyên vẹn; checkpoint là additive, không rewrite message file.
- Fixture advisory lock đã có helper acquire/release thật và retry mọi `set_status`/recovery boundary để loại `SESSION_BUSY` giả do test race.

### Validation

```text
cargo test --lib context_ -- --test-threads=1
15 passed / 0 failed / 1 ignored
```

Targeted suite bao gồm estimator, projection, stale checkpoint, fault simulation, fake provider, tool round guard và bounded tool tests. Warning compile hiện hữu không làm fail test. Disposable MariaDB flow trước đó đã PASS sau lock-helper sửa (`session_database_flow: 1 passed / 0 failed / 0 ignored`, 7.07s); lần chạy sau các fixture đã xác nhận lock boundary, không còn dùng `SESSION_BUSY` làm kết luận lỗi production.

### Trạng thái

Các phần stale rejection, transcript immutability, fault simulation và targeted regression đã **PASS local**. Phase 3 vẫn **PARTIAL** vì chưa có full regression/Remote CI và chưa có fault injection process-level crash giữa SQL publish với process termination; provider continuation vẫn thuộc Phase 4.

## Phase 3 — provider projection dùng checkpoint, 2026-12-20

### Tóm tắt trước cập nhật

Checkpoint đã được lưu và kiểm tra bằng MariaDB disposable. Khoảng trống tiếp theo là nối summary đã validate vào request provider mà không phá text-only contract.

### Đã triển khai

- `provider_history` nay nhận checkpoint đã validate trong đúng session scope.
- Summary được đặt trong current user message với marker `[Earlier conversation summary]` và `[Current user message]`, giữ `ChatRequest` text-only, thứ tự user/assistant và `ChatRequest::validate()`.
- Checkpoint stale/corrupt không được đưa vào provider; hệ thống tiếp tục dùng transcript raw bounded năm exchange.
- Không thêm giới hạn request, turn, tool call hoặc provider round; không sửa message file/timeline.

### Validation

```text
cargo test --lib modules::chat_sessions::service::tests::context_tests -- --test-threads=1
5 passed / 0 failed / 1 ignored
```

Thêm test `context_validated_summary_stays_in_current_user_message` chứng minh summary không phá protocol alternating và vẫn kết thúc bằng user message hiện tại.

### Trạng thái

Phase 3 vẫn **PARTIAL**: summary projection đã nối vào provider history ở local path, nhưng chưa có MariaDB/provider integration evidence cho request body sau khi nạp checkpoint, chưa có crash fault-injection và full regression/Remote CI. Provider continuation vẫn để Phase 4.

## Phase 4 — provider continuation và automatic resume, 2026-12-20

### Tóm tắt trước cập nhật

Provider continuation sidecar đã tồn tại với FileService, checksum/CAS anchor, tool call/result pair validation và startup recovery. Khoảng trống còn lại là khóa test matrix cho envelope thiếu history/intermediate state và ghi nhận rõ phạm vi auto-resume.

### Đã xác nhận

- Startup quét open session và recovery dưới advisory lock đúng session.
- Chỉ resume khi provider, request ID, profile version, checksum, state, workspace và tool call/result pair hợp lệ.
- Catalog schema fingerprint được kiểm tra trước khi dùng history; tool call cũ không dispatch lại.
- Sidecar dùng FileService project scope, SQL checksum anchor và CAS; envelope thiếu history hoặc state trung gian bị từ chối.

### Validation

```text
cargo test --lib continuation -- --test-threads=1: PASS
cargo test --lib context_ -- --test-threads=1: 15 passed / 0 failed / 1 ignored
FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib session_database_flow -- --ignored --test-threads=1: 1 passed / 0 failed / 0 ignored
```

Phase 4 production path và local/disposable evidence đã PASS trong phạm vi kiểm thử hiện có. Toàn bộ fix-session vẫn PARTIAL cho đến khi full regression, Remote CI và process-level crash/restart evidence hoàn tất.

## Full regression local — 2026-12-20

### Evidence

Command:

```text
CARGO_BUILD_JOBS=1 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

The main library target completed with:

```text
286 passed / 32 failed / 2 ignored
```

The failed unit groups were primarily pre-existing/native acceptance and environment-bound paths: native operator/preflight/permission fixtures, native N4-N6 runtime fixtures, one terminal layout assertion, and related host evidence tests.

Integration targets completed afterward. Ten targets reported failures:

- `agent_mcp` — read-only catalog incomplete fixture;
- `auth_cli` — PTY chat quit timeout;
- `chat_sessions_cli` — server/login refresh unavailable;
- `code_read_daemon_process` — daemon response mismatch;
- `edit_workspace` — committed status response mismatch;
- `mcp_cli_tools_local_mutation` — expected fresh catalog omitted `cargo`/`git` while runtime included them;
- `native_cli_offline` — native N6 evidence stopped at `pool_closed`;
- `projects_api` — graph API returned HTTP 500;
- `worker_watcher` — graph publication timeout;
- the library target itself due to the 32 failures above.

The context/continuation targeted tests remain green from their separate runs, and the disposable `session_database_flow` remains PASS after the fixture lock repair. These full-suite failures therefore remain separate acceptance evidence and were not reclassified as context-budget or continuation failures.

### Acceptance status

Full regression is **FAILED/PARTIAL** locally. Phase 3/4 cannot be marked globally completed from this run. Remote CI and process-level crash/restart evidence remain outstanding; the unrelated fixture/environment failures above need separate remediation or explicit quarantine before a clean gate can be claimed.

## Recovery validator và startup admission gate — 2026-12-21

### Tóm tắt chẩn đoán

Session có transcript pending sau disconnect được `recover()` chuyển thành `failed`. Khi
`sync_timeline()` gọi `reconcile()`, mã lỗi từ `AppError::UpstreamHttp(502)` là
`UPSTREAM_HTTP_502`. Validator `TimelinePayload::TurnStatus` trước đây chỉ nhận chữ hoa và
`_`, nên từ chối chữ số `502` và biến lỗi recovery thành `TIMELINE_CONFLICT`.

### Đã sửa

- `src/modules/chat_sessions/timeline.rs`: mã `error_code` vẫn bị giới hạn 64 byte và chỉ
  nhận ASCII uppercase, ASCII digit hoặc `_`; mã chữ thường vẫn bị từ chối. Thêm regression
  test với `UPSTREAM_HTTP_502` và ca chữ thường không hợp lệ.
- `src/modules/chat_sessions/service.rs`: thêm readiness gate một lần cho startup recovery.
  Request bình thường chờ scan/recovery kết thúc; recovery dùng `lock_raw()` để không tự
  chờ gate. Guard `Drop` luôn mở gate nếu task hoàn tất, bị hủy hoặc thoát sớm. Startup scan
  tiếp tục bao gồm `last_sequence`, `pending_sha256` và `timeline_pending_sha256`; advisory
  lock vẫn được giữ qua publish cuối của message/timeline.
- `src/bootstrap/startup.rs`: đặt gate trước khi spawn recovery, sau khi listener đã bind.

### Validation

```text
cargo test --lib turn_status_accepts_numeric_upstream_error_code -- --test-threads=1
1 passed / 0 failed

cargo test --lib startup_recovery_gate_blocks_until_finished -- --test-threads=1
1 passed / 0 failed

cargo test --lib modules::chat_sessions::service::tests::context_tests -- --test-threads=1
8 passed / 0 failed / 1 ignored

cargo fmt --all --check                 PASS
cargo check --all-targets               PASS (warnings hiện hữu)
cargo build --bins                      PASS (warnings hiện hữu)
git diff --check                        PASS
```

### Trạng thái và giới hạn

Lỗi validator gây `TIMELINE_CONFLICT` cho `UPSTREAM_HTTP_502` đã được khắc phục ở source và
đã có test hồi quy. Readiness gate loại race request đầu tiên với startup recovery trong cùng
process. Server đang chạy chưa được restart trong lượt này, vì vậy chưa có bằng chứng live sau
restart cho session `4a875a06e2b4`; cần rebuild/restart thủ công rồi gửi lại request để xác nhận
timeline cũ được đóng `failed` và request mới không còn nhận lỗi validator. Full regression,
Remote CI và process-level crash evidence vẫn giữ trạng thái PARTIAL theo các phần trước.

## Busy reconnect: read-only snapshot và bỏ reopen thừa — 2026-12-21

### Trạng thái trước cập nhật

Validator mã HTTP có số và startup gate đã có targeted evidence; toàn workstream vẫn PARTIAL.
Các bản build trước chưa được cài vào `~/.local/bin`. Log ghi nhận contention ở
`GET_LOCK(?,0)`; riêng log đó chưa định danh được mọi endpoint cạnh tranh nên không kết luận
tất cả 409 là lock rò rỉ hoặc do login.

### Thay đổi và evidence mới

- CLI `open_session` bỏ `POST /reopen` cho session vốn đang open. Lệnh reopen tường minh còn nguyên.
- `history` khi gặp SESSION_BUSY chuyển sang đọc snapshot qua FileService, xác minh owner/project,
  checksum committed hoặc pending và sequence. Không recover, publish SQL, nhả lock của lượt khác
  hay gọi provider. Khi dùng fallback, `timeline_available=false`: client hiển thị transcript,
  không đọc timeline có thể đang publish. Thao tác ghi vẫn giữ nguyên lock guard.
- Mở rộng fixture disposable hiện có: giữ advisory lock thật, gọi history từ connection khác,
  kiểm tra 51 lượt, từ chối owner/project sai, byte transcript không đổi, zero provider dispatch
  và `IS_USED_LOCK` vẫn khớp connection ban đầu. Các bước provider/tool tiếp theo vẫn chạy cùng flow.
- Sửa fixture SQL cast ID lock về UNSIGNED; cập nhật assertion/body matching đã cũ để nhận summary
  Phase 3 trước current user message. Lần đầu fail ở SQL type diagnostic, hai lần sau ở assertion
  và matching message cũ; không tính những lần đó là PASS.

```text
FORGERUST_CHAT_TEST_USE_CONTROL_PLANE=1 cargo test --lib context_disposable_production_flow -- --ignored --test-threads=1
1 passed / 0 failed / 0 ignored; 27.31s (sau compile)
cargo fmt --all --check: PASS
git diff --check: PASS
cargo build --bins: PASS
```

Schema/root disposable được fixture dọn sau khi chạy. Không dùng schema nghiệp vụ để seed test.
MCP code_search khả dụng nhưng code_read trả workspace_inactive; dùng source trực tiếp cho excerpt
đã định vị. Không tuyên bố code_read/checksum MCP đã thành công.

Đã cài CLI và server từ `target/debug` vào `~/.local/bin` bằng thay file atomic từng executable;
không thay `.env`, không restart/kill server. Test-only changes cuối không yêu cầu build production lại.

### Giới hạn

PASS cho busy-history fallback qua production service và MariaDB disposable. Chưa phải PTY/API
reconnect live hoặc tự attach SSE vào lượt đang chạy; fallback không hiển thị tool timeline của lượt đó.
Request mutation mới vẫn có thể nhận SESSION_BUSY khi lượt khác đang giữ lock. Không bỏ checksum
guard để che publication race. Cần server đang chạy nạp binary mới; chưa đóng toàn bộ recovery/N6.

## CLI restart: startup deadline — 2026-12-21

Report trước: busy-history có MariaDB disposable evidence; live reconnect/crash và toàn phase
vẫn PARTIAL. Bổ sung này chỉ sửa lifecycle CLI, không thay session hoặc DB schema.

CLI cũ chỉ chờ 50 lần x 100ms rồi kill child chưa bind listener. Log restart được báo dừng
ở `ForgeRust configuration loaded`, chưa ghi MariaDB connected/bind; vì vậy không kết luận
nguyên nhân chính xác khiến startup chậm. Read-only MariaDB TCP `SELECT 1` trong lúc kiểm tra PASS.

`server::start` dùng deadline monotonic 60 giây thay cửa sổ khoảng 5 giây; vẫn kiểm tra child
thoát sớm, PID sở hữu socket và TCP readiness. Khi quá hạn vẫn dọn child/PID và báo rõ thời gian,
đường dẫn log. Không bỏ ownership guard để nhận nhầm process khác.

Validation: `cargo test --test server_cli -- --test-threads=1`: **1 passed / 0 failed**,
7.39s; fixture restart cố ý bind trễ 6s, viewer log sống qua restart/rotation, PID sai và port
do process khác chiếm vẫn bị từ chối. `cargo fmt --all --check`, `git diff --check` và
`cargo build --bin forgerust --bin forgerust-server`: PASS. Cài executable mới atomic vào
`~/.local/bin`, không copy `.env`. Không chạy restart server thật trong lượt này.

Trạng thái: PASS offline cho startup chậm; cần thử startup deployment thật để xác nhận.
Nếu khởi tạo vẫn lỗi hoặc vượt 60s, phải điều tra log database/registry, không xem tăng deadline
là bằng chứng database/registry đã được sửa.
