# Phase N6 — Revision 18 report

Ngày: 2026-12-13.

**R18: READY_FOR_OPERATOR. Readiness gate đã được nối vào production runner; no-provider evidence PASS. N6 vẫn PARTIAL.**

## Tóm tắt trước khi ghi

R17 có readiness reducer và provenance validator nhưng module gate chưa được gọi từ runner. R14 live A NOT VERIFIED, B/C NOT RUN; R15 retrospective NOT RUN; quota/billing và live contract chưa đủ. Không dùng readiness/preflight như approval hoặc live evidence.

## Thay đổi code

- Nối EvidencePacket + readiness::validate_ready vào live_runner::job ngay sau khi tạo manifest/fixture binding và trước production preflight/approval callback.
- Gate kiểm binary/source SHA đã pin, fingerprint, operator, protocol `/v1/messages`, quota reference, max cost, status NOT_RUN, request count 0 và cleanup plan.
- Gate fail-closed trả diagnostic typed từ `REPORT_MISSING`, `PROVENANCE_MISMATCH`, `PROTOCOL_MISMATCH`, `EVIDENCE_INCOMPLETE` hoặc `PREFLIGHT_STATE_INVALID`; không tạo provider request khi gate fail.
- Giữ Anthropic Messages contract, không thêm Responses/ACP fallback, retry, redirect hoặc test transport production.

## Validation targeted

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_r17_readiness_matrix -- --exact --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo test --lib provenance::tests -- --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo test --lib native_r12_runner_production_preflight -- --nocapture --test-threads=1 | 1 passed, 0 failed, 0 ignored |
| cargo check --bin forgerust | PASS |
| cargo fmt --all --check | PASS |
| git diff --check | PASS |

Production preflight test xác nhận runner đi qua fixture, worker/index/publication, signed child ReadOnly/Staged và cleanup mà không provider request. Readiness gate đã chạy trong cùng production path; không dùng fixture injection để giả live.

Không chạy full suite, Remote CI, provider live, install, commit hoặc push. Warning dead-code của readiness module là vì gate hiện mới được gọi từ live runner test/preflight path và API chưa public; không coi warning là PASS.

## Trạng thái acceptance

- R15: NOT RUN/NOT VERIFIED retrospective.
- R16 provenance correction: COMPLETED.
- R17 reducer: COMPLETED targeted.
- R18 production readiness gate: COMPLETED targeted; READY_FOR_OPERATOR.
- Provider protocol/quota/billing: NOT VERIFIED.
- R14 A: NOT VERIFIED; B/C-SSE/C-RPC: NOT RUN.

R18 kết thúc ở READY_FOR_OPERATOR: owner còn phải xác nhận gateway/model `/v1/messages`, hard-quota reference có scope/đơn vị/expiry và exact consent packet mới. N6 vẫn PARTIAL; chỉ nâng sau trusted live evidence độc lập cho A/B/C-SSE/C-RPC, request/cost evidence và cleanup/receipt đầy đủ.