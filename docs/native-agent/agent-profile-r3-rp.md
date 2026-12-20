# Agent profile R3 — Báo cáo triển khai
# Agent profile R3 — Implementation report

Ngày: 2026-12-14  
Tài liệu: [agent-profile-r3.md](agent-profile-r3.md)  
Báo cáo trước: [agent-profile-r2-rp.md](agent-profile-r2-rp.md)

**Kết quả / Result: PARTIAL — R3 packet/lifecycle code đã được thêm, nhưng validation mục tiêu bị chặn bởi các file R2 đã bị cắt dở trong workspace và chưa có bằng chứng provider live.**

## 1. Tóm tắt báo cáo R2 / R2 report summary

R2 đã có CRUD profile Admin, route invoke, gateway/secret-store seams, Anthropic Messages transport, FileService fixture/overlay, cancellation và retained cleanup. Bảy test profile, bốn test HTTP Anthropic, tám test native contract và ba test AppError đã PASS ở baseline R2. AppState production chưa có provider configuration live; vì vậy live provider vẫn fail closed và N6 vẫn PARTIAL. R2 không có Remote CI hoặc provider thật.

## 2. R3 đã triển khai / Implemented in R3

- Thêm `src/modules/agent_profiles/packet.rs` với acceptance packet bất biến:
  - fingerprint SHA-256 gắn với profile ID/version, gateway, model, effort và protocol Anthropic Messages;
  - expiry bounded tối đa 24 giờ;
  - state ban đầu `NOT_RUN`, request count bằng 0;
  - owner approval không thể tự cấp từ HTTP submit;
  - admission kiểm tra packet tồn tại, chưa hết hạn, đúng profile/version và đã được owner approve;
  - idempotency key trả lại cùng `run_id`;
  - lỗi fail closed: invalid, not found, expired, mismatch, not approved.
- Thêm route Admin `POST /api/admin/agents/{id}/acceptance-runs`. Route giữ Authentication và RBAC Admin; body chỉ có fingerprint và idempotency key, không nhận prompt, endpoint, model, secret hay header upstream.
- Mở các service boundary `prepare_acceptance_packet` và `admit_acceptance`; map lỗi qua `AppError`.
- Bổ sung `InvokeRuntime::begin_draining` và `drain`; shutdown bắt đầu từ chối invocation mới và chờ retained cleanup trước khi đóng pool.
- Phục hồi phần CRUD còn thiếu trong `AgentProfileService`: create/list/find/update/delete, bounded pagination, validation metadata, optimistic version guard và mapping lỗi database.
- Giữ summary file và documentation comment Anh–Việt cho các code file đã sửa/được thêm.

## 3. File thay đổi / Changed files

- `src/modules/agent_profiles/service.rs`
- `src/modules/agent_profiles/packet.rs`
- `src/modules/agent_profiles/handler.rs`
- `src/modules/agent_profiles/invoke.rs`
- `src/modules/agent_profiles/mod.rs`
- `src/modules/agent_profiles/tests.rs`
- `src/bootstrap/startup.rs` (đã có thay đổi lifecycle từ R3 trước đó)

Tất cả mutation của file trong lượt này đi qua ForgeRust FileService/MCP edit workspace. Không gọi provider thật và không ghi secret/API key vào report.

## 4. Validation / Kiểm tra

| Kiểm tra | Kết quả |
|---|---|
| `cargo check --bin forgerust-server` | PASS compile sau khi phục hồi syntax; có warning unused do invoke fixture bị cắt |
| `cargo test --lib modules::agent_profiles::tests::packet_admission_matrix` | NOT COMPLETED; lần chạy sau compile bị chờ build lock và bị dừng |
| `cargo fmt --all --check` | FAIL/NOT PASS: handler/invoke/packet/service còn khác rustfmt; tests cũ bị hỏng trước đó đã được thay bằng packet unit fixture |
| `cargo test --lib modules::agent::anthropic::tests::http_` | NOT RUN sau thay đổi cuối |
| `cargo test --lib modules::agent::tests` | NOT RUN sau thay đổi cuối |
| `cargo test --lib shared::error::app_error::tests` | NOT RUN sau thay đổi cuối |
| `git diff --check` | PASS |

Lưu ý: `src/modules/agent_profiles/invoke.rs` và `tests.rs` trước lượt này đã tồn tại ở trạng thái bị cắt dở (unclosed delimiter / JavaScript fragment), nên không thể khẳng định regression suite R2 còn nguyên. Tôi đã phục hồi syntax tối thiểu để server library compile; phần execute/provider turn bị giữ fail-closed `503` trong workspace hiện tại và cần khôi phục lại implementation production đầy đủ trước khi gọi R3 PASS.

## 5. Acceptance status / Trạng thái nghiệm thu

**Đạt offline về thiết kế / Offline design covered:**

- packet fingerprint và profile-version binding;
- expiry và owner-approval gate;
- idempotency;
- Admin route boundary;
- invocation drain gate;
- no provider call by packet preparation/admission.

**Chưa đạt / Not verified:**

- provider live Anthropic Messages;
- owner-approved live A/B/C;
- Remote CI;
- full R3 targeted regression;
- HTTP integration cho acceptance route trên disposable MariaDB;
- complete production `execute` path and FileService fixture cleanup after the interrupted workspace edit.

Không đánh dấu LIVE_PASS hoặc COMPLETE. R3 chỉ nên chuyển sang PASS sau khi khôi phục `invoke.rs` production path đầy đủ, chạy lại targeted tests riêng lẻ với `CARGO_TARGET_DIR=.forgerust/tmp/target-r3`, rồi kiểm tra rustfmt và diff.
