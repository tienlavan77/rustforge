# Phase N6 — Revision 12 Report

Ngày: 2026-12-13.

**Runner/preflight và targeted offline validation: PASS trong phạm vi đã kiểm chứng. Live A/B/C-SSE/C-RPC: NOT RUN. R12 và N6: PARTIAL theo tiêu chí nghiệm thu của revision-12.md.**

## Tóm tắt trước khi ghi báo cáo

revision-12-rp.md chưa tồn tại, nên đây là báo cáo đầu tiên của R12. Báo cáo R11 đã có authenticated issuer, signed owned-child IPC, production preflight và producer A/B với targeted evidence. R11 sau đính chính còn thiếu runner điều phối toàn bộ nghiệm thu live, consent theo manifest và orchestration riêng C-SSE/C-RPC. Live, full-suite, Remote CI chưa chạy. Không sửa/xóa lịch sử báo cáo R11.

## Triển khai

### Runner và CLI riêng

Thêm AcceptanceRunner, RunnerConfig, Manifest, Approval và AcceptanceReport; expose embedding API cho control-plane. Command mới:

```text
forgerust agent native-acceptance
```

Command này không biến agent run thường thành live harness, không đổi ACP, không thêm HTTP/MCP route hoặc adapter OpenAI/Responses.

Mặc định chỉ provision → worker/index/publication → preflight ReadOnly/Staged → xuất manifest → cleanup, không gọi provider. Có --live vẫn phải chạy terminal tương tác và nhập approval chính xác sau khi xem manifest; noninteractive live bị chặn trước đọc config/database.

### Authentication, plan và consent

- Operator JWT được lấy từ file host tuyệt đối qua FileService, xác thực bằng shared JWT/MariaDB principal resolver. Actor operator không lấy từ ID caller tự khai; active/Admin đọc hiện hành.
- Fixture actor/project do host provision server-side. Token fixture không phải token operator; token operator không chuyển tới child.
- Kiểm binary SHA thực tế qua FileService trước provision, sau consent và ngay trước từng live spawn. Source-manifest SHA là pin do host cung cấp, có trong approval; operator phải đối chiếu đúng inventory đã review.
- Manifest bind run, binary/source/config policy, operator, fixture actor/project/schema/root, checksum source/sample/staged, bốn ca, request cap, deadline, budget reference và expiry.
- Approval opaque, không deserialize, bind fingerprint đúng manifest và expiry; thiếu consent chỉ trả preflight/NOT RUN. Consent bị thay/expired bị từ chối trước provider.
- Reauthenticate operator sau approval và trước mỗi ca, rồi mới cấp scope fixture. Thu hồi user/role trong lúc chờ approval không cho phép live.
- Mỗi ca một attempt; tối đa 4 HTTP requests gồm continuations, tổng tối đa 16, max_tokens=4096/request, request/turn=15 giây, cleanup owner=5 giây, scope/worker wall=30 giây. Thời gian hoàn tất toàn bộ còn có bước setup/hash/fixture cleanup; không tuyên bố toàn bộ command chỉ mất 30 giây.
- Provider config được resolve từ file host tường minh, bỏ ambient provider env trong đường runner. Secret snapshot đi qua private authenticated IPC, không argv/env/log/report; signed policy không hash credential.
- Chỉ HTTPS Anthropic Messages /v1/messages, anthropic-version 2023-06-01; model phải thuộc allowlist. Không retry, redirect/proxy ngầm, fallback ACP hoặc tự đổi endpoint/model.

### Fixture và publication

- CREATE schema tên unique forgerust_mcp_test_<32 hex>; chỉ migrate/seed trong schema runner sở hữu.
- Root private do FileService tạo dưới .forgerust/tmp; source/sample/metadata ghi qua FileService.
- Enqueue src/lib.rs vào IndexJobQueue, chạy production index_worker::run_until_idle, qua parser/index transaction/graph reconciliation/publication. Không insert symbol/graph hoặc tự UPDATE metadata ready để thay worker.
- Preflight production đi qua đúng binary/issuer/signed IPC/catalog/profile/session/pool.
- Cleanup finally await supervisor shutdown rồi root/pool/exact schema. CREATE thất bại không đặt ownership flag và không DROP schema đã tồn tại của caller khác. Không wildcard cleanup hoặc ghi vào project 10/dữ liệu ứng dụng.
- Root close bỏ ownership path sau explicit cleanup để destructor không xóa lại một directory được tạo sau đó tại cùng path.
- Cleanup schema dùng lock_wait_timeout và deadline riêng; cleanup không xác nhận được là lỗi riêng, không báo PASS.

### A/B/C và evidence

- A dùng cùng proof verifier production cho search → code_read(expected SHA) → file_read exact [2,2] tại EOF → explanation pin, end_turn, close session/pool; read_pass không lấy từ stdout.
- B giữ checksum/path/request range/response range/staged content và exact owner EntryReceipt; sau discard chỉ Absent và disk bytes không đổi mới PASS. Không commit/publish.
- C-SSE chờ delta thật; C-RPC chờ dispatcher admission invocation thật. Child gửi readiness versioned/correlated trên private IPC; parent chỉ gửi SIGINT tới unreaped child do nó sở hữu.
- Reducer C phân biệt hai ca, không chấp nhận end_turn, thiếu signal/cleanup, receipt sai invocation hoặc receipt thắng race trước revoke. C-RPC cần revoke/drain/terminal receipt của target. Scenario không tạo readiness hoặc kết thúc quá nhanh không thành PASS.
- Cancellation không phải rollback. Parent kill/reap fallback không tạo cancellation verdict.
- Trusted event monitor bounded, không giữ transcript/source/tool payload. Nested monitor vẫn truyền metadata đúng owner để đếm request và receipt.
- done frame có request counter bounded; case report giữ run/session/plan SHA riêng để correlation. stdout/stderr được drain, không parse làm proof.
- Lỗi provider/scenario/framing/timeout không retry; case có NOT VERIFIED và request count=null nếu không có completion tin cậy. Không suy null thành zero hoặc cost bằng zero. Diagnostic upstream thô không được phản chiếu; nhóm lỗi này hiện có thông báo redacted chung, không có live error classification đã kiểm chứng.

## Files liên quan

- Mới: src/cli/commands/native_acceptance.rs.
- Mới: src/modules/agent/live_runner.rs, live_runner_tests.rs, provider_policy.rs, cancel_evidence.rs.
- Mới: src/modules/agent/anthropic/tests/n12.rs.
- Sửa: CLI command/dispatch/module exports, lib exports và agent_native explicit selected-provider execution.
- Sửa: supervisor/supervisor_tests, host_evidence/wire tests, observer, staged_evidence.
- Sửa: AnthropicTransport request deadline, FileService artifact hash/scratch close và native_operation test-only hold seam.
- Sửa: tests/agent_native_cli.rs.
- Cargo.toml: tối ưu sha2 cho debug/test để hash artifact lớn không làm scope hết hạn; không thêm dependency mới.
- docs/native-agent/phase-N6/revision-12-source-manifest.json: 25 input hashes, không chứa secret/prompt/transcript. Inventory gồm source tích lũy, không nhận toàn bộ nội dung các file là mới R12.

## Validation thực chạy

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_r12_ -- --test-threads=1 | 8 passed, 0 failed, 0 ignored |
| cargo test --lib native_n10_wire_ -- --test-threads=1 | 9 passed, 0 failed, 0 ignored |
| cargo test --lib native_supervisor_ -- --test-threads=1 | 6 passed, 0 failed, 0 ignored |
| cargo test --test agent_native_cli -- --test-threads=1 | 7 passed, 0 failed, 0 ignored |
| cargo test --lib native_staged_proof_fail_closed -- --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo test --lib native_n6_whole_cli_flow -- --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo build --bin forgerust | PASS |
| cargo check --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Không cộng các lần chạy thành full-suite PASS. Chỉ chạy test liên quan theo yêu cầu; không full-suite, Remote CI, DB-lock matrix, install CLI, commit/push.

R12 matrix gồm plan/consent expiry/substitution, protocol/model/cap/budget/artifact guards, schema isolation/idempotent cleanup, operator bị revoke trong approval, actual production binary no-consent preflight và full runner→issuer→signed IPC→child artifact→MCP→collector bốn ca.

Production preflight dùng target/debug/forgerust. Full A/B/C offline dùng executable cfg(test), cùng child_entry/orchestration/MCP nhưng transport loopback và C-RPC hold seam chỉ compile trong test, không có config/flag production để bật. Chín HTTP requests test: A=4, B=3, C-SSE=1, C-RPC=1. Những số này là test traffic, không phải provider billing. Test có assert nhãn nội bộ PASS live để kiểm cùng nhánh verdict; báo cáo này phân loại toàn bộ bằng chứng đó là OFFLINE, không phải live production.

### Lỗi phát hiện và đã sửa

1. Lượt R12 đầu: 5 passed, 1 failed. Hash binary debug lớn mất lâu, scope cấp trước hash hết hạn nên A không đến test provider. Đã cấp scope sau artifact/policy/auth recheck và tối ưu SHA; các lượt R12 sau PASS, lần cuối 8/8.
2. Whole-flow regression từng fail khi B bị yêu cầu truncated=false dù file còn dòng sau range được yêu cầu. Đã giữ exact content/path/checksum/range nhưng bỏ điều kiện này ở B; A tại EOF vẫn giữ truncated=false. Whole-flow chạy lại 1/1 PASS.
3. Lỗi compile trung gian (Serde case tag và lifetime callback) đã sửa; build/check cuối PASS.
4. Hai warning có sẵn: ProjectRepository::find_by_slug, CodeCacheEntry::inserted_at; không giấu warning.

## Artifact và cách chạy

Binary hiện build tại target/debug/forgerust, chưa install vào ~/.local/bin.

SHA-256 production artifact: 9eab88c527446bb7c6e0472250e140716ec5178da23c151093e910c29501ffff.

Source manifest: revision-12-source-manifest.json.
SHA-256 manifest: bbdff15906b15c7bb054497eb91a741f15d54265efa7306c4e28078ee21212f5.

File config host tuyệt đối phải có các key sau (giữ giá trị secret ngoài chat/report):

- ANTHROPIC_API_KEY.
- FORGERUST_NATIVE_OPERATOR_TOKEN: JWT operator Admin hợp lệ; không dùng ACTOR_ID thay credential.
- FORGERUST_CLAUDE_BASE_URL: HTTPS endpoint kết thúc /v1/messages.
- FORGERUST_CLAUDE_MODEL.
- FORGERUST_NATIVE_ALLOWED_MODELS.
- FORGERUST_NATIVE_PROTOCOL=anthropic-messages.

Preflight, không provider request:

```bash
./target/debug/forgerust agent native-acceptance \
  --binary-sha256 sha256:9eab88c527446bb7c6e0472250e140716ec5178da23c151093e910c29501ffff \
  --source-manifest-sha256 sha256:bbdff15906b15c7bb054497eb91a741f15d54265efa7306c4e28078ee21212f5 \
  --provider-config /absolute/path/native.env \
  --max-cost-microusd <approved-positive-budget> \
  --provider-budget-reference <actual-provider-hard-quota-reference>
```

Đây là template, phải thay path/budget/quota bằng cấu hình thực. Không paste nguyên placeholder vào shell. max-cost dùng micro-USD: 1 USD = 1,000,000 micro-USD. Không coi giá trị example là approval.

Chạy live bằng cùng command có --live trong terminal tương tác. Sau preflight, runner hiển thị manifest/gateway/model/caps/expiry/fingerprint và mô tả dữ liệu synthetic, yêu cầu nhập chính xác APPROVE <fingerprint> <max_cost_microusd>. Không có approval hợp lệ thì không gọi provider. Một lần gọi command tạo fixture/manifest mới; approval preflight cũ không dùng lại được. Binary bị rebuild phải cập nhật SHA.

Source/config pin và operator input không tự chứng minh gateway có hard quota: operator phải đặt và xác nhận quota phía provider. Request/token cap local không ép chính xác giới hạn tiền; cost report giữ NOT VERIFIED vì chưa tích hợp billing API.

## Acceptance và phần còn lại

| Phạm vi | Trạng thái |
| --- | --- |
| Runner/CLI riêng, strict plan/policy/consent gates | PASS targeted trong matrix đã chạy |
| Disposable fixture worker/index/publication và cleanup | PASS targeted |
| Auth operator và current Admin recheck | PASS targeted |
| Production binary no-provider preflight | PASS targeted |
| Runner→signed child→A/B/C-SSE/C-RPC→collector | PASS OFFLINE qua test artifact |
| A/B/C-SSE/C-RPC provider thật trên production artifact | NOT RUN |
| Actual request count/cost/error/cleanup evidence live | NOT VERIFIED |
| Remote CI/full-suite/install CLI | NOT RUN theo phạm vi |

Không thiếu hướng dẫn triển khai boundary từ owner để tiếp tục viết runner. Live chưa chạy vì chưa có operator consent riêng gắn gateway/model/ngân sách/quota/artifact/expiry cụ thể theo mục 5 của revision-12.md; chỉ có dữ liệu synthetic/test transport trong lượt này. Không tự load secret thật hoặc gọi gateway để biến targeted PASS thành live PASS.

**R12/N6 vẫn PARTIAL cho tới khi bốn ca live có đủ trusted evidence.** C-RPC thật có thể thua race nếu tool kết thúc trước signal; phải ghi scenario không đạt, không bật hold seam test trong production để ép PASS.

Đã dùng forgerust-coder/rust-best-practices, code_search→code_read với checksum nhiều lần cho runner/supervisor/observer/CLI/staged proof; dùng bounded FileService fallback khi tìm symbol mới chưa index. Thao tác đọc/ghi code/report/manifest qua MCP FileService; cargo fmt là formatter chuẩn. Temp fixture chỉ dưới .forgerust/tmp.

## Hướng dẫn code cho Revision 13

Chi tiết: [Revision 13 — consent và live execution gate](revision-13.md).

1. **Không sửa runner để lách gate:** R12 đã có runner, preflight và offline orchestration. R13 không được biến test transport, `cfg(test)`, nhãn nội bộ hoặc preflight thành live evidence; không gọi child trực tiếp, không fallback ACP và không thêm `/v1/responses`.
2. **Chuẩn bị consent packet bất biến:** tạo manifest redacted gồm binary/source/config SHA, gateway/model, `POST /v1/messages`, anthropic-version, synthetic request scope, max tokens, request/ca/total cap, timeout/cleanup deadline, hard-quota reference, budget và expiry. Fingerprint phải bind toàn bộ packet; approval sai fingerprint, hết hạn, thay policy, binary rebuild hoặc đổi endpoint/model đều bị từ chối trước request.
3. **Dry-run cuối trước live:** chạy `native-acceptance` không `--live`, xác minh fixture/project/schema/root owner, production worker/index/publication, operator Admin hiện hành, provider protocol, model allowlist, artifact SHA và cleanup. Chụp chỉ kết quả redacted; không lưu secret, prompt, source, raw headers/payload/transcript. Nếu dry-run fail hoặc cleanup chưa xác nhận, dừng.
4. **Owner cần hỗ trợ khi còn vướng:** báo owner nếu thiếu gateway/model approval, provider hard quota/budget reference, operator JWT/runtime secret store, quyền tạo disposable schema/project/root, hoặc policy yêu cầu thay đổi. Nêu `file:line`/symbol, lỗi/bằng chứng, lựa chọn khuyến nghị và test sau khi owner hỗ trợ. Owner hỗ trợ runtime/quota không đồng nghĩa đã có operator consent; không xin key/token/credential qua chat.
5. **Live execution theo ca riêng:** operator nhập approval chính xác cho fingerprint và budget. Chạy từng ca một attempt, không retry. A phải có verified tool correlation/range/checksum/current/cleanup; B phải có stage/readback/owner receipt/discard/Absent/disk unchanged; C-SSE và C-RPC chạy riêng với revoke-before-drain và receipt đúng invocation. Provider/network/decoder/timeout hoặc thiếu evidence ghi `NOT VERIFIED`/`Unconfirmed`, không suy PASS.
6. **Sau mỗi ca:** await session/pool/supervisor/process/fixture cleanup, kiểm tra request count và cost chỉ khi có trusted evidence; nếu quota/billing không xác nhận thì giữ `NOT VERIFIED`. Không chạy ca tiếp theo nếu cleanup hoặc policy gate thất bại. Báo riêng offline, live, Remote CI và ignored tests.

R13 chỉ được đánh dấu hoàn tất khi provider thật trả đủ evidence A/B/C-SSE/C-RPC trên binary production đúng SHA và consent; nếu chưa có approval hoặc runtime access, giữ `N6 PARTIAL`.
