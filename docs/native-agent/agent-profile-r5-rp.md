# Agent profile R5 — Báo cáo triển khai
# Agent profile R5 — Implementation report

Ngày: 2026-12-15  
Tài liệu: [agent-profile-r5.md](agent-profile-r5.md)  
Báo cáo trước: [agent-profile-r4-rp.md](agent-profile-r4-rp.md)

**Kết quả / Result: PARTIAL/BLOCKED — đã kiểm tra và giữ fail-closed đúng boundary, nhưng chưa thể nối native tool loop vì AgentProfileRecord chưa mang project scope cần thiết để tạo NativeBridge an toàn.**

## 1. Tóm tắt R4 / R4 report summary

R4 khôi phục execution text-only qua TurnRunner::text_only và Anthropic transport. Compile, HTTP transport, native contract và packet tests PASS; integrated NativeBridge/MCP/FileService/overlay, lifecycle integration, R2 execution tests đầy đủ, rustfmt toàn workspace và live acceptance vẫn chưa được xác minh.

## 2. Phân tích R5 / R5 analysis

R5 yêu cầu execute chuyển sang TurnRunner::integrated(NativeBridge) và đi qua BoundMcpSession/FileService/overlay. Production API hiện tại có blocker thiết kế:

- AgentProfileRecord chỉ có profile/gateway/model/secret metadata, không có project_id.
- HTTP /invoke nhận profile ID và actor ID nhưng không có project binding được server xác định.
- NativeBridge::create bắt buộc actor + project + lifetime + staged; lấy project từ request/client hoặc đoán project sẽ phá project isolation.
- Vì vậy không thay text_only() bằng integrated mode một cách an toàn trong R5. Giữ text-only là fail-closed hơn việc mở tool vào sai project.

Không thêm tool loop thứ hai, không gọi trực tiếp filesystem, không thêm endpoint/provider protocol mới và không đưa client-controlled project vào execution.

## 3. Code/implementation status

- Không có mutation production mới trong R5; code R4 hiện vẫn compile và giữ text-only execution.
- Đã đọc và đối chiếu TurnRunner::run_inner: integrated path đã tồn tại và có correlation, continuation, dispatch, budget và cleanup semantics; blocker nằm ở wiring profile-to-project, không phải thiếu parser/tool loop.
- Đã xác nhận NativeBridge::create dùng NativeConnection::create, catalog validation, HostContext::authorized và actor/project authorization.
- Báo cáo được ghi qua ForgeRust FileService/MCP edit workspace; không chứa secret.

## 4. Validation / Kiểm tra

| Kiểm tra | Kết quả |
|---|---|
| CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo check --all-targets | PASS; còn warning dead-code hiện hữu |
| CARGO_TARGET_DIR=.forgerust/tmp/target-r5 cargo test --test native_acceptance_harness --no-fail-fast -- --test-threads=1 | PASS — 11 harness/semantic tests |
| cargo fmt --all --check | FAIL — handler.rs, packet.rs, service.rs và formatting liên quan vẫn chưa đạt rustfmt |
| git diff --check | PASS |
| modules::agent_profiles::tests | NOT RUN riêng trên target-r5; R4 packet test đã PASS trên target-r4 |
| modules::agent::anthropic::tests::http_ | NOT RUN riêng trên target-r5; R4 đã PASS trên target-r4 |
| modules::agent::tests | NOT RUN riêng trên target-r5; R4 đã PASS trên target-r4 |
| native_acceptance_harness MariaDB/router acceptance | NOT RUN; harness hiện là collector/semantic suite |
| Provider live/Remote CI | NOT RUN |

## 5. Acceptance status / Trạng thái nghiệm thu

**PASS:**

- all-target compile;
- native acceptance collector/semantic harness;
- project-boundary review xác nhận không mở tool bằng project không xác định;
- fail-closed transport/gateway/secret guards từ R4.

**BLOCKED/PARTIAL:**

- native /invoke tool continuation qua production MCP/FileService/overlay;
- R2 regression tests đầy đủ trong agent_profiles/tests.rs;
- client abort/dropped future/server shutdown integration evidence;
- acceptance route HTTP + auth + disposable MariaDB;
- rustfmt toàn bộ scope;
- live Anthropic, owner-approved A/B/C và Remote CI.

R5 không được đánh dấu PASS OFFLINE hoặc LIVE_PASS. Trạng thái hiện tại:

R2 offline: ACCEPTED
R4 text-only offline: VERIFIED
R5 native tool/overlay: BLOCKED — thiếu project binding server-owned
R5 lifecycle/integration: PARTIAL
Live provider acceptance: NOT RUN
N6: PARTIAL

## 6. Required next implementation

Cần bổ sung server-owned project binding trước khi nối integrated mode:

1. thêm project_id vào agent profile schema/record và kiểm tra quyền actor trên project;
2. hoặc truyền project binding từ authenticated server context đã được resolve từ route, không nhận tùy ý từ body;
3. sau đó tạo NativeBridge, chạy loopback tool continuation, rồi thêm router/MariaDB/lifecycle tests.

Không gọi provider thật, không dùng credential thật và không claim live acceptance trong R5.