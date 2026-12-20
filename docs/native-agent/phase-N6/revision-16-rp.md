# Phase N6 — Revision 16 report

Ngày: 2026-12-13.

**R16: COMPLETED cho provenance/report gate và retrospective correction; N6 vẫn PARTIAL.**

## Tóm tắt trước khi ghi

R15 report được yêu cầu nhưng không tồn tại. Revision-15.md có kế hoạch, không có live evidence. R14 report có preflight PASS và một live A NOT VERIFIED; B/C chưa chạy. Không dùng R14 hoặc kế hoạch R15 để tạo evidence R15 giả.

## Thay đổi code

- Thêm `src/modules/agent/provenance.rs` với ReportStatus: REPORT_MISSING, NOT_RUN, NOT_VERIFIED, BLOCKED, PASS.
- Thêm EvidencePacket redacted và `validate_packet`, yêu cầu binary/source SHA khớp thực tế, fingerprint/operator/budget hợp lệ, đúng Anthropic Messages và `/v1/messages`.
- PASS bắt buộc quota reference, request count và cleanup. NOT_RUN không được có request count > 0. Missing report trả REPORT_MISSING; mismatch trả PROVENANCE_MISMATCH; protocol sai trả PROTOCOL_MISMATCH; thiếu evidence trả EVIDENCE_INCOMPLETE.
- Không sửa runner để bypass auth/quota, không thêm Responses adapter, không gọi provider.

## Retrospective report

Đã tạo [revision-15-rp.md](revision-15-rp.md), ghi rõ R15 NOT RUN/NOT VERIFIED:

- A/B/C-SSE/C-RPC: NOT RUN, requests 0, provider NOT CONTACTED, cleanup N/A.
- Quota/billing/protocol: NOT VERIFIED.
- R14 evidence không được gắn sang R15.
- Owner blocker: khôi phục attestation/report R15 nếu có; nếu không giữ NOT RUN.

## Validation targeted

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib provenance::tests -- --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo check --bin forgerust | PASS (build/test compile đã hoàn tất) |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Không chạy full suite, Remote CI, provider live, install, commit hoặc push. Hai warning có sẵn: ProjectRepository::find_by_slug và CodeCacheEntry::inserted_at.

## Acceptance

R16 provenance/report correction: **COMPLETED**. N6 live acceptance: **PARTIAL** vì R14 A NOT VERIFIED, B/C NOT RUN, quota/billing chưa verified. Không nâng N6 từ targeted tests hoặc report correction.