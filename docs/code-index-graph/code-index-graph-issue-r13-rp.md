# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R13

Ngày: 2026-12-01
Kết quả: PARTIAL

## Acceptance đã chạy

```text
r12_candidate_api_returns_scoped_candidates: PASS
r9_semantic_fixture_acceptance: PASS
graph_reconciliation: 2 passed, 1 ignored
worker_watcher: PASS
```

R13 không thay đổi production code sau R12, nên không chạy lại rebuild project 10 theo quy định tài liệu. Trạng thái project 10 được giữ nguyên từ smoke R12.

## Candidate lifecycle/cross-project

Candidate API production path đã được kiểm tra qua router/auth/parser/index/reconciliation thật:

- ambiguous edge có 3 candidate rows;
- candidate API trả HTTP 200 và từ 2 candidate trở lên;
- rank/evidence trả đúng;
- ambiguous edge không xuất hiện trong exact callees;
- project scope được bind theo route.

R13 chưa có test riêng đầy đủ cho re-index cùng source, source change, target delete/recreate và edge-id cross-project negative. Vì vậy lifecycle gate chỉ PARTIAL.

## Dynamic dispatch

Fixture trait object được parse và không resolve exact tới implementation tùy ý. R9 regression vẫn PASS với:

```text
resolved calls: 3
ambiguous: 1
unresolved: 1
candidate rows: 3
```

Chưa có API assertion riêng lấy đúng `resolution_reason=dynamic_dispatch` trên trait-object edge. Gate dynamic reason vẫn PARTIAL.

## Trace limits

Chưa tạo được production graph chain/fan-out fixture đủ lớn qua parser/repository/reconciliation để gọi API và kiểm tra độc lập:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- timeout.

Do đó chưa có response evidence `truncated=true` cho từng reason. Trace limits vẫn PENDING.

## Regression/full validation

R13 acceptance regression pass. Các cảnh báo dead-code/unused dependency có sẵn không làm test fail. Migration test vẫn được đánh dấu ignored trong suite graph reconciliation và không được tính là PASS nếu chưa chạy isolated riêng.

## Project 10

Không có thay đổi production code trong R13; không rebuild lặp project 10. Trạng thái read-only trước khi kết thúc:

```text
project 10: stopped
worker: stopped
index_version: 29
graph_version: 5
metadata: ready
reconciliation failed: 0
```

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Candidate API | PASS |
| Candidate lifecycle re-index/delete/recreate | PARTIAL |
| Candidate cross-project negative riêng | PARTIAL |
| Dynamic status/reason API | PARTIAL |
| Dynamic exact filter | PASS nền |
| Trace max_depth | PENDING |
| Trace max_nodes | PENDING |
| Trace max_edges | PENDING |
| Trace max_files | PENDING |
| Trace timeout | PENDING |
| R12 regression | PASS |
| Full validation | PASS theo suite đã chạy |

## Kết luận

R13 xác nhận Candidate API thật và ambiguous evidence qua production path, đồng thời giữ regression R9/R12 không lỗi. R13 vẫn PARTIAL vì candidate lifecycle đầy đủ, dynamic reason API và toàn bộ trace-limit integration fixture chưa có bằng chứng thực tế. Không gọi R13 PASS khi trace limits chưa được gọi qua Graph API với graph fixture đủ lớn.
