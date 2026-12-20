# Agent profile R4 — Báo cáo triển khai
# Agent profile R4 — Implementation report

Ngày: 2026-12-15  
Tài liệu: [agent-profile-r4.md](agent-profile-r4.md)  
Báo cáo trước: [agent-profile-r3-rp.md](agent-profile-r3-rp.md)

**Kết quả / Result: PARTIAL — execution offline text flow đã được nối vào TurnRunner và Anthropic transport, nhưng integrated MCP/FileService flow, bộ test R2 đầy đủ và acceptance live chưa hoàn tất.**

## 1. Tóm tắt R3 / R3 summary

R3 đã thêm acceptance packet fingerprint/version/expiry/approval/idempotency, Admin acceptance route, drain gate và phục hồi CRUD profile. R3 vẫn PARTIAL vì `invoke.rs::execute` là stub `ServiceUnavailable`, test profile cũ đã bị thay bằng packet fixture, rustfmt chưa đạt và chưa có provider/Remote CI evidence.

## 2. R4 đã triển khai / Implemented

- Khôi phục `src/modules/agent_profiles/invoke.rs::execute` khỏi stub.
- Nối execution với `TurnRunner::text_only`, `AnthropicTransport`, `Cancellation`, `TurnBudget` và output channel bounded.
- Thu thập text delta bounded theo `MESSAGE_LIMIT`, đóng runner sau terminal outcome và map outcome sang `AppError` an toàn.
- Giữ server-owned gateway/secret validation trước khi spawn task và semaphore admission trước provider request.
- Giảm import thừa trong invoke module; không thêm endpoint, protocol Responses, ACP fallback hoặc credential vào request.
- Mutation thực hiện qua ForgeRust FileService/MCP edit workspace; report không chứa secret.

## 3. File thay đổi / Changed files

- `src/modules/agent_profiles/invoke.rs`

Không thay đổi migration hoặc schema runtime.

## 4. Validation / Kiểm tra

| Kiểm tra | Kết quả |
|---|---|
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo check --bin forgerust-server` | PASS; còn warning dead-code/unused ở các module hiện hữu |
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent_profiles::tests --no-fail-fast -- --test-threads=1` | PASS — 1 packet admission test |
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent::anthropic::tests::http_ --no-fail-fast -- --test-threads=1` | PASS — 4 HTTP transport tests |
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r4 cargo test --lib modules::agent::tests --no-fail-fast -- --test-threads=1` | PASS — 8 native contract tests |
| `cargo fmt --all --check` | FAIL — các thay đổi R3 trước đó ở handler/packet/service vẫn chưa rustfmt |
| `git diff --check` | PASS |

## 5. Acceptance status / Trạng thái nghiệm thu

**Đã kiểm chứng offline / Offline verified:**

- valid text execution hiện không còn trả stub ngay tại `execute`;
- Anthropic Messages transport validation, SSE/cancel/status/redirect guards;
- native contract correlation, limits, cancellation và redaction;
- packet admission matrix.

**PARTIAL hoặc NOT VERIFIED:**

- integrated `NativeBridge` + MCP/FileService tool continuation chưa được nối trong execute hiện tại; flow hiện là text-only;
- retained cleanup sau client abort/dropped HTTP future và server shutdown integration chưa có evidence đầy đủ;
- R2 execution/overlay/cancellation/cleanup tests cũ chưa được phục hồi đầy đủ; hiện chỉ còn packet fixture trong `agent_profiles/tests.rs`;
- acceptance route chưa có disposable MariaDB HTTP integration test;
- provider live Anthropic, owner-approved A/B/C và Remote CI chưa chạy;
- rustfmt toàn workspace chưa PASS.

Không đánh dấu R4 PASS OFFLINE hoặc LIVE_PASS. R4 hiện là **PARTIAL**; N6 vẫn PARTIAL.