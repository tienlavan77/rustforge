# Agent profile R7 — Báo cáo triển khai
# Agent profile R7 — Implementation report

Ngày: 2026-12-15  
Tài liệu: [agent-profile-r7.md](agent-profile-r7.md)  
Báo cáo trước: [agent-profile-r6-rp.md](agent-profile-r6-rp.md)

**Kết quả / Result: PARTIAL/BLOCKED — đã nối project selector vào request và thêm server-side project validation/binding trước provider admission; integrated NativeBridge/tool continuation và router integration chưa hoàn tất.**

## 1. Tóm tắt R6 / R6 report summary

R6 đã thêm ProjectBinding/BindingSnapshot checksum và rejection matrix nhưng chưa nối vào /invoke, chưa có migration/router binding production và chưa bật integrated execution.

## 2. Đã triển khai / Implemented

- Mở rộng `InvokeRequest` với `project_id` bắt buộc và reject project ID bằng 0.
- `InvokeRuntime::invoke` hiện load project bằng `ProjectRepository::find_by_id` qua pool server-side.
- Reject project không tồn tại hoặc inactive trước provider configuration/admission.
- Tạo `ProjectBinding` từ profile snapshot, authenticated actor, project record và binding version server-side.
- Tính checksum và chạy binding resolver để fail-closed trước provider.
- Giữ profile/global metadata; không thêm migration, runtime table hoặc project column vào agents.
- Export repository nội bộ ở mức `pub(crate)` để giữ project lookup trong server boundary.
- Giữ provider endpoint/model/secret/protocol ngoài request; không forward Admin Bearer.

## 3. Giới hạn hiện tại / Current limits

- Actor/project membership authorization cụ thể ngoài kiểm tra actor đã authenticated chưa có production repository path trong code hiện tại; chưa được giả lập bằng cách cho phép mọi actor.
- `execute` vẫn dùng `TurnRunner::text_only`; chưa tạo `NativeBridge` hay integrated MCP/FileService/overlay loop vì cần authorization path hoàn chỉnh.
- Chưa có router + MariaDB integration test cho `/invoke`; `project_id` contract mới được compile kiểm tra.
- Chưa có live provider, Remote CI hoặc provider credential usage.

## 4. Validation / Kiểm tra

| Kiểm tra | Kết quả |
|---|---|
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo check --bin forgerust-server` | PASS; còn warning dead-code hiện hữu |
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r7 cargo test --lib modules::agent_profiles::binding --no-fail-fast -- --test-threads=1` | PASS — 2 binding tests |
| `git diff --check` | PASS |
| `cargo fmt --all --check` | NOT RUN sau wiring R7; baseline còn các khác biệt formatting R3/R6 |
| native acceptance harness | NOT RUN lại sau R7 wiring |
| `/invoke` router/project integration | NOT RUN/BLOCKED — chưa có fixture production phù hợp |

## 5. Acceptance status / Trạng thái

**PASS:**

- request project selector bounded;
- server-side project existence/active checks;
- binding checksum/version validation trước provider;
- compile và binding unit matrix;
- không nhận endpoint, secret, protocol hoặc project authorization từ client ngoài selector.

**BLOCKED/PARTIAL:**

- authenticated actor/project membership authorization đầy đủ;
- NativeBridge + TurnRunner::integrated;
- MCP/FileService/overlay tool continuation;
- router/auth/MariaDB happy-path và isolation tests;
- retained cleanup client abort/shutdown evidence;
- full rustfmt, native harness rerun và live acceptance.

Trạng thái:

R2 offline: ACCEPTED
R6 binding contract: PASS OFFLINE
R7 native vertical slice: BLOCKED — integrated authorization/tool path chưa hoàn tất
Live provider acceptance: NOT RUN
N6: PARTIAL

Không đánh dấu R7 PASS OFFLINE hoặc LIVE_PASS. Báo cáo này giữ đúng giới hạn bằng chứng hiện có.