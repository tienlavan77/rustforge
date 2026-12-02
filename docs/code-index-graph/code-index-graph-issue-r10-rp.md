# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R10

Ngày: 2026-12-01
Project vận hành: 10 — ForgeRust
Kết quả: PARTIAL

## Validation đã chạy

Đã chạy lại các acceptance suite production:

```text
cargo test --test r9_semantic --test graph_reconciliation --test projects_api --test worker_watcher -- --test-threads=1: PASS
graph_reconciliation: 2 passed, 1 ignored
projects_api: 4 passed
r9_semantic: 1 passed
worker_watcher: 1 passed
0 failed
```

Full validation từ sau thay đổi R9 vẫn PASS:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
```

## File-worker retry

Production implementation trong `index_repository.rs` có bounded retry tại boundary transaction:

- chỉ retry mã MariaDB 1205 và 1213;
- backoff 100ms, 250ms, 500ms kèm jitter;
- transaction rollback trước khi sleep;
- connection được trả pool trước retry;
- lỗi permanent không retry.

R10 chưa có injected test seam riêng cho từng mã 1205/1213, retry exhaustion và receipt attempt. Vì vậy gate file retry chỉ đạt PARTIAL dù implementation đã được dùng trong smoke và không phát sinh failed job mới ở lần rebuild gần nhất.

## Ambiguous candidate

Fixture R9 đã tạo hai implementation `FirstRepository` và `SecondRepository`, nhưng resolver hiện tại trả edge unresolved thay vì tạo candidate rows >= 2. Query thực tế:

```text
resolved calls: 3
unresolved edges: 1
candidate rows: 0
```

Không có target symbol được chọn bừa. Tuy nhiên candidate persistence/API chưa đạt tiêu chí R10 vì chưa có candidate count >= 2, rank và evidence để kiểm tra.

## Dynamic dispatch

Chưa có fixture acceptance riêng cho trait object/dynamic dispatch. Chưa đủ bằng chứng để gọi status/reason dynamic dispatch đạt R10.

## Trace limits

Chưa có graph chain/fan-out fixture được tạo qua production graph builder để chạm độc lập:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- timeout.

Trace API production vẫn có logic giới hạn, nhưng R10 yêu cầu output `truncated` với từng reason và hiện chưa có integration evidence cho các trường hợp này.

## Project 10 operational state

Không có production code mới sau lần R9 rebuild ngoài dependency projection đã được smoke trước đó; R10 không chạy lại rebuild để tránh lặp mutation/index workload không cần thiết.

Trạng thái read-only hiện tại:

```text
project 10: is_active=0, status=stopped
worker: stopped, process_id=NULL
server: vẫn chạy
index_version: 25
graph_version: 3
metadata: ready
index jobs: completed=4366, failed=3, skipped=32639
reconciliation: completed=3, superseded=22, failed=0
files: 144
symbols: 670
```

Ba failed jobs là lịch sử cũ đã được ghi từ R7/R8; không xóa hoặc đổi trạng thái để làm đẹp kết quả.

## Kết luận theo release gate

| Gate | Kết quả |
|---|---|
| File retry 1205 | PARTIAL — implementation có, injected test thiếu |
| File retry 1213 | PARTIAL — implementation có, injected test thiếu |
| Retry exhaustion/permanent errors | PENDING |
| Ambiguous candidate/API | PENDING |
| Dynamic dispatch | PENDING |
| Trace depth/nodes/edges/files/timeout | PENDING |
| R9 semantic fixture regression | PASS |
| Worker/reconciliation regression | PASS |
| Full validation | PASS |

R10 chưa thể gọi PASS. Hệ thống vẫn ở PARTIAL: operational pipeline và exact semantic cơ bản được bảo toàn, nhưng các gate mới yêu cầu bằng chứng deterministic cho retry seam, ambiguous candidates, dynamic dispatch và trace limits chưa hoàn tất.
