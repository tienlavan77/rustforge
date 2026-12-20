# Native Agent Phase N6 — Revision 19 Report

Ngày: 2026-12-13.

**R19: COMPLETED targeted readiness implementation. N6 vẫn PARTIAL vì chưa chạy provider live và chưa có trusted A/B/C-SSE/C-RPC evidence.**

## Tóm tắt report trước khi ghi

R18 đã nối `EvidencePacket` và `readiness::validate_ready` vào production runner, chứng minh no-provider production preflight fail-closed và đạt `READY_FOR_OPERATOR` ở mức code gate. Provider protocol/gateway/model, hard quota/billing, exact live consent và trusted live evidence vẫn chưa được xác minh. R14 A còn `NOT_VERIFIED`; B/C-SSE/C-RPC chưa chạy. Không dùng readiness/preflight PASS làm live approval hoặc provider evidence.

## Thay đổi R19

- Sửa cấu trúc test trong `src/modules/agent/readiness.rs`: đưa consent matrix vào test module hợp lệ, khôi phục compile và giữ bilingual documentation.
- Bổ sung `ConsentRecord` bất biến với fingerprint, operator, protocol, endpoint, quota reference, budget, request/token caps và expiry.
- `validate_consent` kiểm tra provenance packet, exact fingerprint/operator/protocol/endpoint/quota/budget/caps/expiry và từ chối quota rỗng hoặc placeholder/unverified reference bằng `QUOTA_REFERENCE_UNVERIFIED`.
- Nối consent validation vào `src/modules/agent/live_runner.rs` sau approval exact validation và trước vòng provider admission. Consent không hợp lệ dừng runner trước khi tạo provider request.
- Giữ nguyên contract Anthropic Messages `POST /v1/messages`; không thêm Responses, retry, redirect, ACP fallback, bypass environment hoặc provider probe.

## Validation mục tiêu

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --lib modules::agent::readiness::tests::native_r19_consent_matrix -- --exact --test-threads=1` | PASS — 1 passed, 0 failed, 0 ignored |
| `cargo test --lib modules::agent::readiness::tests::native_r17_readiness_matrix -- --exact --test-threads=1` | PASS — 1 passed, 0 failed, 0 ignored |
| `cargo test --lib provenance::tests -- --test-threads=1` | PASS — 1 passed, 0 failed, 0 ignored |
| `cargo test --lib native_r12_runner_production_preflight -- --exact --nocapture --test-threads=1` | PASS build; 0 tests matched this short filter |
| `cargo fmt --all --check` | PASS |
| `cargo check --bin forgerust` | PASS |
| `git diff --check` | PASS |

Các warning hiện có chỉ là dead-code/unused items; không che giấu lỗi test và không được coi là acceptance live evidence. Không chạy full suite, Remote CI hay provider live theo phạm vi R19.

## Trạng thái acceptance

- Consent packet/reducer và no-provider boundary: **COMPLETED targeted**.
- Production runner consent gate trước provider admission: **COMPLETED targeted**.
- Provider protocol/gateway/model và hard-quota/billing: **NOT VERIFIED**.
- Exact operator live approval: **NOT VERIFIED**.
- A/B/C-SSE/C-RPC trusted provider evidence, request/cost receipts, cancellation/cleanup evidence: **NOT RUN / NOT VERIFIED**.
- N6: **PARTIAL**.

R19 chỉ chứng minh readiness/consent code gate. Việc nâng N6 khỏi PARTIAL cần owner-approved provider execution với quota/billing evidence và evidence độc lập cho cả bốn scenario.
