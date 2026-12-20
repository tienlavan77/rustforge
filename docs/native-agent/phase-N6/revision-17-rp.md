# Phase N6 — Revision 17 report

Ngày: 2026-12-13.

**R17: READY_FOR_OPERATOR cho readiness gate; N6 vẫn PARTIAL.**

## Tóm tắt trước khi ghi

R16 đã tạo provenance validator và retrospective R15 report với trạng thái NOT RUN/NOT VERIFIED. R14 có preflight PASS nhưng live A NOT VERIFIED, B/C NOT RUN và quota/billing chưa verified. Không dùng report correction hoặc preflight làm approval/live evidence.

## Thay đổi code

- Thêm readiness reducer tại src/modules/agent/readiness.rs.
- Trạng thái tách biệt: REPORT_CORRECTED, Preparing, ReadyForOperator, Approved, LivePass, Blocked, NotVerified, Unconfirmed.
- Chỉ cho phép thứ tự REPORT_CORRECTED → PREPARING → READY_FOR_OPERATOR → APPROVED → LIVE_PASS.
- Chặn report correction/preflight tự nâng thành APPROVED hoặc LIVE_PASS.
- Giữ trạng thái Blocked/NotVerified/Unconfirmed khi evidence lỗi hoặc thiếu.
- validate_ready yêu cầu EvidencePacket provenance hợp lệ, status NOT_RUN, request count 0, cleanup true và quota reference không rỗng trước khi trả READY.
- Không thêm Responses adapter, không bypass auth/quota, không gọi provider và không thay runner live.

## Validation targeted

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_r17_readiness_matrix -- --test-threads=1 | 1 passed, 0 failed, 0 ignored; 253 filtered out |
| cargo test --lib provenance::tests -- --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo check --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Build có các warning dead-code do module gate hiện chưa được nối vào runner production; hai warning cũ là ProjectRepository::find_by_slug và CodeCacheEntry::inserted_at. Không chạy full suite, Remote CI, provider live, install, commit hoặc push.

## Trạng thái R15/R16/R17

- R15 report: đã khôi phục retrospective correction, chính thức NOT RUN/NOT VERIFIED; không có provider request.
- R16 provenance correction: COMPLETED.
- R17 readiness reducer: COMPLETED targeted.
- Packet live mới: chưa được tạo trong R17; không reuse fingerprint R14/R16.
- Provider protocol/quota/billing: NOT VERIFIED.
- R14 A: NOT VERIFIED; B/C-SSE/C-RPC: NOT RUN.

R17 đạt trạng thái **READY_FOR_OPERATOR** ở mức code gate: cần owner xác nhận gateway/model /v1/messages, hard-quota reference có scope/expiry/đơn vị, artifact/source pin và exact consent packet mới. Đây không phải approval live.

**N6 vẫn PARTIAL.** Chỉ nâng sau khi A/B/C-SSE/C-RPC có trusted provider evidence độc lập, cleanup/receipt đầy đủ và quota/billing evidence đủ scope.