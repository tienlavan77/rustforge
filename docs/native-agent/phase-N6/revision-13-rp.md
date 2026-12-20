# Phase N6 — Revision 13 report

Ngày: 2026-12-13.

**Code consent/ownership gates và targeted offline validation: PASS trong phạm vi bên dưới. Live A/B/C-SSE/C-RPC: NOT RUN. R13/N6: PARTIAL theo tiêu chí revision-13.md.**

## Tóm tắt báo cáo trước khi ghi

revision-13-rp.md chưa tồn tại; đây là báo cáo đầu tiên, không ghi đè lịch sử R12. Báo cáo R12 ghi runner/CLI, production preflight, fixture worker/index/publication, signed IPC và bốn scenario offline đã có evidence. Live provider, request/cost live và Remote CI chưa xác minh. Source-manifest SHA lúc R12 là pin do host khai báo, chưa đọc lại file inventory. Bản kiểm tra R13 phát hiện embedding có thể tạo Approval bằng approved(manifest) mà không nhập chuỗi xác nhận; packet thiếu binary path và currency/unit. Không dùng các PASS R12 làm evidence mới cho R13.

## Thay đổi đã triển khai

- Manifest v2 thêm binary_path, source_manifest_path, policy_version=native-consent-r13-v1, operator_fingerprint, HTTP method POST, currency USD và budget_unit microUSD. Fingerprint serialize toàn packet; giữ model/allowlist/endpoint/protocol/version, fixture IDs/checksum, expiry, caps và upstream quota reference.
- Bỏ Approval::approved; dùng Approval::from_input(manifest,input), chỉ nhận chuỗi đúng Manifest::approval_prompt(): APPROVE <fingerprint> <max_cost_microusd>. Không Deserialize approval. CLI chỉ bỏ một kết thúc dòng LF/CRLF từ terminal, không trim whitespace tùy ý. Embedding đi cùng parser; callback vẫn là boundary host tin cậy, không phải API/tool cấp quyền cho model.
- CLI thêm --source-manifest <absolute-path>. Runner đọc/hash inventory thật qua FileService với cap 1 MiB, so SHA trước provision, trước từng production preflight, sau consent và trước từng live case. Binary phải absolute, đúng SHA; giữ rehash trước spawn. Inventory chỉ là pin file host đã review, chưa phải reproducible-build attestation hoặc tự kiểm mọi input trong inventory.
- Fixture có ownership UUID trong project name và .forgerust/acceptance-owner. Trước/sau ca, kiểm đúng schema connection/SELECT DATABASE(), project ID, root, ownership marker và source/sample bytes qua FileService. Root phải canonical, không được đổi sang project khác. Dữ liệu thay khác synthetic dừng trước provider. Không tắt checksum/project scope/publication guards.
- Await supervisor shutdown sau mỗi ca trước ca tiếp theo; giữ cleanup finally cho root, pool và đúng schema riêng.
- Bắt unwind của orchestration/callback để đi qua supervisor/fixture cleanup. JoinHandle luôn được gỡ sau await kể cả task lỗi, tránh poll lại handle đã hoàn tất khi shutdown.
- Không đổi adapter, ACP, production provider endpoint, request/token caps, collector/verifier hay test transport để giả live. A/B và C-SSE/C-RPC giữ verifier thật cùng receipt/session/pool/child lifecycle.

### Files thay đổi của R13

- src/modules/agent/live_runner.rs.
- src/modules/files/agent_workspace.rs.
- src/cli/command.rs, src/cli/commands/agent.rs, src/cli/commands/native_acceptance.rs.
- src/modules/agent/live_runner_tests.rs, src/modules/agent/anthropic/tests/n12.rs.
- tests/agent_native_cli.rs.
- Mới: src/modules/agent/live_runner_r13_tests.rs, tests/fixtures/native-acceptance-inventory.json.
- Mới: revision-13-source-manifest.json và báo cáo này.

Các file trên chứa code tích lũy từ revision trước; không nhận toàn bộ dirty diff là R13. Không sửa migration/index trong R13.

## Validation thực chạy trên bản sửa cuối

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_r13_ -- --test-threads=1 | 3 passed, 0 failed, 0 ignored; 143.11s |
| cargo test --lib native_r12_ -- --test-threads=1 | 8 passed, 0 failed, 0 ignored; 117.20s |
| cargo test --lib native_n10_wire_ -- --test-threads=1 | 9 passed, 0 failed, 0 ignored |
| cargo test --lib native_supervisor_ -- --test-threads=1 | 6 passed, 0 failed, 0 ignored |
| cargo test --test agent_native_cli -- --test-threads=1 | 7 passed, 0 failed, 0 ignored; lượt cuối 0.37s |
| cargo build --bin forgerust | PASS |
| cargo check --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |
| target/debug/forgerust agent native-acceptance --help | PASS; có --source-manifest |

Chỉ chạy checks/test liên quan. Không full all-targets, Remote CI, commit/push hoặc install CLI trong R13. Các số trên là từng suite riêng, không cộng thành full-suite PASS.

R13 packet matrix thay 37 trường/facts gồm binary/source paths/SHA, policy/operator, fixture, request scope, ngân sách/unit, method, endpoint/model/protocol, expiry và deadlines; approval cũ đều bị từ chối. Input thiếu/sai/lệch whitespace/hết hạn bị chặn.

R13 fixture test kiểm đổi disk, đổi root và mất ownership. Boundary test chạy 5 lượt độc lập: inventory/policy/root/snapshot thay sau approval và callback panic. Mỗi lượt dùng listener loopback để chứng minh zero provider connections, production binary signed preflight trước callback, rồi kiểm schema/root bị xóa sau lỗi. Không gửi dữ liệu này ra gateway thật.

R12 regression mới vẫn chạy production binary no-provider ReadOnly/Staged và test artifact bốn scenario A/B/C-SSE/C-RPC. Bốn scenario offline dùng cfg(test) loopback/hold seam, request count offline [4,3,1,1]; nhãn nội bộ PASS live trong test không phải provider live evidence. Collector/supervisor tests kiểm owned-child, framing/scope/replay/cancel/reap riêng.

### Lỗi trung gian và xử lý

1. Compile test đầu dùng unwrap_err trên Result<AcceptanceReport,...> nhưng report không Debug; sửa assertion test, không thêm Debug để lộ packet.
2. Lượt R13 đầu: 1 passed, 2 failed do mutation fixture ghi đè thiếu expected checksum. Giữ nguyên FileService guard, sửa test lấy SHA hiện hành. Callback panic còn gây JoinHandle polled after completion và bỏ finally cleanup; sửa production catch_unwind/gỡ handle như trên, thêm ca panic.
3. Một schema do lỗi panic đầu còn sót: forgerust_mcp_test_8142257cc6f2472cb371f2834ec68119. Đã xác minh project UUID/root trong .forgerust/tmp, acceptance-admin synthetic, source checksum và zero native_host_grants, rồi DROP chính xác schema đó có điều kiện ownership. Không xóa schema khác, không wildcard. Root scratch thuộc AgentWorkspace đã được destructor dọn. Các lượt cuối xác minh cleanup tự động.
4. Regression R12 chạy đồng thời lượt đầu: 7 passed, 1 failed tại offline scenario A, test provider accept timeout và verdict NOT VERIFIED. Không ghi PASS cho lượt đó; lượt chạy lại trên bản cuối 8/8 PASS. Không có provider retry live vì live chưa chạy. Test listener bắt đầu đếm timeout trước setup/hash nên còn nhạy với máy tải nặng; không nới deadline production.
5. Hai warning sẵn có: ProjectRepository::find_by_slug và CodeCacheEntry::inserted_at.

## Dry-run cấu hình thật và quyết định operator

Đã chạy target/debug/forgerust agent native-acceptance không --live, với binary/source pin bên dưới và --provider-config lấy đúng FORGERUST_NATIVE_CONFIG_FILE hiện tại. Dùng budget/reference đánh dấu preflight-only, không phải approval/quota provider.

Kết quả: exit 1, native_acceptance_operator_token_required. Chặn tại src/cli/commands/native_acceptance.rs:33–37, symbol execute (line có thể dịch khi format/code đổi): file chưa có FORGERUST_NATIVE_OPERATOR_TOKEN. Lỗi xảy ra trước tạo DB pool/fixture hoặc provider. Không đọc/echo secret ra report, không tự sinh JWT mạo danh actor, không gọi gateway để điều tra.

Sau khi nhận diagnostic, operator yêu cầu tạm dừng xác minh danh tính thật vì chưa nhớ tài khoản/password. Đã tuân theo: tiếp tục code/test bằng Admin fixture trong disposable schema, dừng dry-run cấu hình thật và live; không thêm auth bypass vào CLI. Không yêu cầu cung cấp credential qua chat.

Khi tiếp tục, owner/runtime cần đặt JWT đăng nhập Admin vào host config/secret store, xác nhận gateway HTTPS Messages/model và hard-quota reference/ngân sách, rồi chạy dry-run. Không cần gửi API key/JWT/password vào chat. Có runtime credential không tự có consent live; CLI vẫn phải hiển thị packet và nhận đúng approval. Nếu muốn thay principal CLI bằng OS-local control-plane thì cần thiết kế/auth policy riêng, không biến ACTOR_ID thành xác thực.

## Artifact

Production artifact: target/debug/forgerust.
SHA-256: sha256:2fe27b5564a9ff1870f7855733b32b73723cba92828e92f1606683444275aa52.

Source inventory: docs/native-agent/phase-N6/revision-13-source-manifest.json.
SHA-256: sha256:1837e7a46348d09f429807038a83f9c433b226e4202e201f31f4e19f02201a41.
28 input hashes lấy qua FileService; đã đối chiếu lại không đổi sau build. Không dùng pin R12 cũ. Rebuild/strip/install sẽ tạo artifact khác thì phải pin SHA của binary thực chạy.

Preflight template (thay host config, budget và quota reference bằng giá trị được xác nhận):

```bash
./target/debug/forgerust agent native-acceptance \
  --binary-sha256 sha256:2fe27b5564a9ff1870f7855733b32b73723cba92828e92f1606683444275aa52 \
  --source-manifest /home/data/sites/rust-programs/forgerust/docs/native-agent/phase-N6/revision-13-source-manifest.json \
  --source-manifest-sha256 sha256:1837e7a46348d09f429807038a83f9c433b226e4202e201f31f4e19f02201a41 \
  --provider-config /absolute/host/native.env \
  --max-cost-microusd <approved-positive-budget> \
  --provider-budget-reference <confirmed-upstream-hard-quota>
```

Đây là template, không phải lệnh live đã chạy. Mỗi invocation tạo packet mới/expiry mới; không reuse fingerprint dry-run cũ. Live cần --live, terminal và exact approval sau packet. Local caps không chứng minh hard monetary quota; billing/cost NOT VERIFIED.

## Acceptance còn lại

| Phạm vi | Trạng thái |
| --- | --- |
| Packet v2, strict input, inventory/binary/policy recheck | PASS targeted |
| Fixture ownership/synthetic guard, panic/failure cleanup | PASS targeted |
| Production preflight bằng synthetic operator fixture | PASS targeted |
| Signed child/collector/A/B/C orchestration | PASS OFFLINE |
| Dry-run với host credential thật | TẠM DỪNG theo operator; thử trước đó bị thiếu JWT |
| A live / B live / C-SSE live / C-RPC live | NOT RUN riêng từng ca |
| Provider/decoder error, exact request count, cleanup/reap live | NOT VERIFIED |
| Upstream hard quota, billing/cost | NOT VERIFIED |
| Remote CI/full regression | NOT RUN theo yêu cầu |

**Chưa đủ nghiệm thu live R13/N6.** Không claim COMPLETED từ targeted/offline PASS. C-RPC production có thể thua race; thiếu readiness/receipt là NOT VERIFIED, không bật test hold để ép PASS.

Giữ caps R12: một attempt/scenario, tối đa 4 HTTP requests gồm tool continuations mỗi scenario, tối đa 16 tổng, 4096 output tokens/request, 15s request/turn, 5s cleanup/owner và 30s child wall. R13 mục 5 có câu “một request/ca” không khớp chuỗi A cần search/read/range rồi end_turn và caps R12 được giữ; chưa tuyên bố đáp ứng giới hạn literal một HTTP request/ca. Packet hiển thị cap 4/16 rõ ràng, không tự gọi live trước owner chốt packet.

Đã áp dụng forgerust-coder/rust-best-practices. Dùng code_search→code_read và SHA cho runner/CLI/issuer/policy/supervisor/collector; method chưa index (run/verify/native_artifact_sha) có symbol_not_found nên đọc bounded file_read qua FileService, ghi fallback tại đây. Code/report/inventory qua FileService, cargo fmt là formatter. Temp chỉ .forgerust/tmp.

## Hướng dẫn code tiếp theo

R13 đã hoàn tất phần consent/ownership gates và targeted offline validation, nhưng **chưa hoàn tất live**. Blocker hiện tại là runtime credential/operator identity và provider consent/quota, không phải lý do để thêm auth bypass.

### Việc coder có thể tiếp tục

1. Giữ `native-acceptance` fail-closed khi thiếu `FORGERUST_NATIVE_OPERATOR_TOKEN`; không dùng `ACTOR_ID`, Admin fixture, JWT tự sinh, ambient caller hoặc test hook để thay operator credential.
2. Bổ sung targeted tests cho các boundary đã lộ ra nhưng không cần credential thật: missing/malformed/revoked operator token; provider config thiếu/sai protocol; hard-quota reference thiếu; approval fingerprint/expiry/policy/artifact mismatch; rehash trước từng case; cleanup khi operator re-auth hoặc callback panic thất bại.
3. Giữ caps hiện hành nhất quán giữa code, packet và report: tối đa 4 HTTP requests/scenario (bao gồm continuation), 16 toàn run, 4096 output tokens/request, 15 giây request/turn, 5 giây cleanup/owner và 30 giây child wall. Không diễn giải thành một HTTP request literal cho A.
4. Tạo report reducer/redaction test nếu cần, bảo đảm `NOT VERIFIED`, `Unconfirmed`, `request_count=null` và cost không xác nhận không bị chuyển thành PASS/zero; không lưu URL raw, header, key, JWT, prompt, source, transcript hoặc tool payload.
5. Trước khi mỗi case live được phép chạy, phải rehash binary/source manifest, reauthenticate operator, kiểm tra fixture ownership/project/schema/root, verify protocol `/v1/messages`, model allowlist, consent fingerprint và cleanup ownership. Mismatch thì dừng trước provider.

### Phần cần owner/runtime hỗ trợ

Báo owner/runtime, không tự sửa bypass, khi thiếu một trong các mục sau:

- JWT operator Admin được cấp qua secret store hoặc host config; owner chỉ cần đặt secret tại runtime, không gửi giá trị vào chat/report.
- Gateway HTTPS Anthropic Messages, model allowlist và xác nhận endpoint thật là `POST /v1/messages`; nếu chỉ có `/v1/responses`, ghi `BLOCKED: protocol mismatch` và mở workstream riêng ngoài N6.
- Provider hard-quota reference, budget/ngân sách và giới hạn request/token/timeout đã được operator duyệt.
- Quyền tạo schema/project/actor/root disposable, hoặc quyền process-group/private IPC nếu runtime khác môi trường test.
- Quyết định consent live: gateway/model, synthetic request contents, số request tối đa, token cap, timeout, cleanup deadline, budget, thời điểm hết hạn và binary/source SHA.

Khi báo blocker, ghi: `file:line`/symbol, lỗi thực tế đã redacted, bằng chứng đã xác minh, lựa chọn khuyến nghị, phần owner cần đặt/triển khai, và targeted test xác nhận sau khi gỡ. Không yêu cầu API key/JWT/password qua chat; không tự gọi live để chẩn đoán.

### Quy trình sau khi owner gỡ blocker

1. Owner đặt runtime secret/quota/consent ngoài chat; coder chỉ nhận trạng thái đã sẵn sàng, không nhận secret value.
2. Chạy preflight no-provider với artifact SHA `sha256:2fe27b5564a9ff1870f7855733b32b73723cba92828e92f1606683444275aa52` và source manifest SHA `sha256:1837e7a46348d09f429807038a83f9c433b226e4202e201f31f4e19f02201a41`; nếu rebuild thì cập nhật cả hai pin.
3. Operator xem manifest/fingerprint và nhập chính xác approval; mỗi A, B, C-SSE, C-RPC chạy độc lập một attempt, không retry/fallback.
4. Await supervisor/process/session/pool/fixture cleanup sau từng case; ghi live evidence riêng, không trộn với offline PASS. Nếu thiếu receipt, cleanup hoặc quota/cost evidence, giữ `NOT VERIFIED`/`Unconfirmed`.

**R13/N6 chỉ được nâng trạng thái khi provider thật cung cấp trusted evidence A/B/C-SSE/C-RPC trên production binary đúng SHA và consent. Hiện tại giữ `PARTIAL`; không cần sửa thêm auth để làm xanh báo cáo.**


## Bổ sung: dry-run sau khi operator cấp JWT — 2026-12-13

Tóm tắt trước cập nhật: báo cáo hiện có code/targeted offline PASS, dry-run credential thật từng bị thiếu JWT rồi tạm dừng; live và quota/cost vẫn NOT VERIFIED. Giữ nguyên lịch sử đó. Operator nay chỉ định docs/native-agent/phase-N6/.env.native và yêu cầu chạy lại.

- Đã dùng đúng file host trên qua CLI/FileService; không in/lưu API key hoặc JWT.
- Artifact hiện tại đã đổi: sha256:bf1307f9d559aad398510e2ccfe0e5cf47f5dcd76ce0ac63ee1da8aeccb7fd54. Lần dùng pin artifact cũ bị native_acceptance_plan trước provision; đã hash artifact thực chạy và dùng pin mới cho dry-run.
- Source inventory file vẫn pin sha256:1837e7a46348d09f429807038a83f9c433b226e4202e201f31f4e19f02201a41. Inventory lịch sử mô tả build cũ; lần này không tuyên bố build attestation hoặc xác minh lại toàn input của binary mới.
- Run: 93b3d823-05d5-41fe-b5e8-99c8b87d6a8c. Fingerprint packet: sha256:d3e5ef88342469270937d0587498402443c540751eddb0210d7fa77f34b772e0.
- CLI exit 0; operator Admin hiện hành ID 43; production ReadOnly/Staged preflight hoàn tất; report preflight=true, live=false, cleanup=true.
- Fixture riêng: forgerust_mcp_test_e5c954200f5a4c3b919504f5bbbd4b43. Runner xác nhận cleanup schema/root/pool và owned child trước trả kết quả.
- A/B/C-SSE/C-RPC: NOT RUN từng ca, requests=0. Không provider request, không consent live.
- Budget 1 microUSD và reference preflight-only-not-provider-quota chỉ dùng đánh dấu no-provider dry-run; không phải quota thật, không phải ngân sách live được duyệt.
- Gateway/model policy resolve và validation local thành công; chưa kiểm giao thức/khả năng provider bằng network. Không ghi raw URL, headers hoặc payload trong bổ sung này.

**Dry-run với credential operator thật: PASS. R13/N6 vẫn PARTIAL vì bốn ca live và upstream hard-quota/billing chưa có evidence.** Credential đã cấp không tự thành consent live; packet mới phải được duyệt với budget/quota thật trước bất kỳ request provider. Không chạy lại suite hoặc sửa code trong lượt bổ sung này.
