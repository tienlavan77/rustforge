# Agent profile R6 — Báo cáo triển khai
# Agent profile R6 — Implementation report

Ngày: 2026-12-15  
Tài liệu: [agent-profile-r6.md](agent-profile-r6.md)  
Báo cáo trước: [agent-profile-r5-rp.md](agent-profile-r5-rp.md)

**Kết quả / Result: PARTIAL/BLOCKED — đã triển khai contract binding server-owned và decision record fail-closed; chưa tự chốt migration/router vì owner chưa xác định profile scope và project context.**

## 1. Tóm tắt R5 / R5 report summary

R5 giữ text-only execution và xác minh blocker kiến trúc: NativeBridge cần actor + project, nhưng AgentProfileRecord và /invoke chưa có project binding server-owned. Nối project từ client hoặc đoán project sẽ phá isolation.

## 2. Đã triển khai / Implemented

- Thêm `src/modules/agent_profiles/binding.rs`.
- Thêm `ProjectBinding` bất biến với profile ID/version, actor ID, project ID, binding version, enabled và checksum.
- Thêm `BindingSnapshot` chỉ chứa identity/reference và protocol cố định `anthropic-messages`; không chứa secret, prompt hoặc transcript.
- Thêm `BindingError` và resolver fail-closed cho missing, disabled, invalid, actor mismatch, project mismatch, profile/version mismatch và checksum mismatch.
- Thêm unit matrix cho binding hợp lệ và các rejection trước provider admission.
- Export module binding trong `src/modules/agent_profiles/mod.rs`.
- Thêm decision record [agent-profile-r6-decision.md](agent-profile-r6-decision.md), ghi rõ profile vẫn global static metadata và chưa mở tool execution.

## 3. Chưa tự chốt / Not chosen

- Chưa thêm migration hoặc cột `project_id` vào `agents`.
- Chưa nối binding vào database/router vì owner chưa quyết định profile global/project-scoped, cardinality, binding owner và route project context.
- Chưa thay `TurnRunner::text_only()` bằng integrated NativeBridge; điều này chỉ được phép sau khi binding production và authorization path tồn tại.
- Chưa có router + auth + MariaDB integration cho `/invoke` hoặc acceptance route.

## 4. Validation / Kiểm tra

| Kiểm tra | Kết quả |
|---|---|
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo check --all-targets` | PASS; còn warning dead-code hiện hữu |
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r6 cargo test --lib modules::agent_profiles::binding --no-fail-fast -- --test-threads=1` | PASS — 2 binding tests |
| `cargo fmt --all --check` | FAIL trước đó do formatting binding; đã chỉnh binding, nhưng các file R3 cũ vẫn cần kiểm tra lại toàn scope |
| `git diff --check` | PASS |
| native acceptance harness | PASS ở R5 baseline; chưa chạy lại sau R6 |
| MariaDB/router project-binding integration | NOT RUN/BLOCKED — chưa có schema/router binding production |
| Provider live/Remote CI | NOT RUN |

## 5. Acceptance status / Trạng thái

**PASS:**

- server-owned binding contract và checksum/version rejection matrix;
- immutable snapshot không chứa secret/raw payload;
- compile all-targets và binding unit tests;
- giữ fail-closed, không nhận project tùy ý từ client.

**BLOCKED/PARTIAL:**

- production database binding và actor/project authorization;
- integrated NativeBridge + MCP/FileService/overlay continuation;
- acceptance route dùng cùng binding path;
- client abort/dropped future/server shutdown evidence;
- full rustfmt scope và full R6 targeted regression;
- live provider và Remote CI.

Trạng thái:

R2 offline: ACCEPTED
R5: PARTIAL/BLOCKED
R6 project binding: PARTIAL — contract implemented, production source not selected
R6 integrated native flow: NOT RUN
Live provider acceptance: NOT RUN
N6: PARTIAL

R6 chỉ có thể chuyển PASS sau khi owner xác nhận tám quyết định trong tài liệu R6 và có router/database integration thực tế. Không claim LIVE_PASS.