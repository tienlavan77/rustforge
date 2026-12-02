# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R15

Ngày: 2026-12-01
Kết quả: PARTIAL

## Acceptance đã chạy

```text
r14_candidate_lifecycle: PASS
r12_candidate_api_returns_scoped_candidates: PASS
r9_semantic_fixture_acceptance: PASS
graph_reconciliation: 2 passed, 1 ignored
```

Candidate lifecycle hiện đã chứng minh re-index cùng source không tăng candidate và cross-project edge ID không leak. Candidate API trả ambiguous candidates đúng.

## Candidate source/target lifecycle

Chưa có test production-path riêng hoàn chỉnh cho:

- source change bỏ candidate;
- source change thêm candidate;
- target delete giữ snapshot;
- target recreate checksum mới không auto-link;
- signature/export reverse invalidation.

Do đó các gate lifecycle sâu vẫn PENDING, dù idempotency và scope nền đã PASS.

## Dynamic dispatch reason API

Fixture trait object không false-positive resolve tới implementation tùy ý và R9 regression pass. Tuy nhiên chưa có API assertion riêng lấy đúng `resolution_reason=dynamic_dispatch` từ response dynamic edge.

Gate dynamic reason vẫn PARTIAL.

## Trace limits

Chưa tạo production graph chain/fan-out fixture đủ exact resolved edges để gọi Graph API và thu response thực tế cho:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- timeout.

Chưa có response evidence `truncated=true` đúng từng reason. Các gate trace vẫn PENDING.

## Regression

Acceptance suite hiện có pass; migration test trong suite graph reconciliation là ignored nhưng đã từng chạy isolated ở R14. R15 không thay production code nên không rebuild project 10.

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Candidate re-index same source | PASS |
| Candidate source change | PENDING |
| Candidate target delete/recreate | PENDING |
| Candidate cross-project | PASS |
| Dynamic DB/API reason | PARTIAL |
| Dynamic exact filter | PASS nền |
| Trace max_depth | PENDING |
| Trace max_nodes | PENDING |
| Trace max_edges | PENDING |
| Trace max_files | PENDING |
| Trace timeout | PENDING |
| R14 regression | PASS |
| Full validation subset | PASS |

## Kết luận

R15 xác nhận lại candidate API, idempotency, scope isolation và semantic regression. R15 chưa đóng được lifecycle source/target, dynamic reason API và trace-limit integration. Trạng thái trung thực là PARTIAL; không gọi PASS khi chưa có production Graph API response cho năm trace limits.
