# Code Search Last Phase — Benchmark Report

Ngày: 2026-12-07

## Baseline

Benchmark hiện dùng fixture bounded và hỗ trợ:

```text
SEARCH_BENCHMARK_FILES (default 20, max 500)
SEARCH_BENCHMARK_REPETITIONS (default 10, max 100)
SEARCH_BENCHMARK_SYMBOLS_PER_FILE (default 2, max 20)
SEARCH_BENCHMARK_CONCURRENCY (default 1, max 16)
```

Workload giữ các case exact, Vietnamese alias, path, language, empty và related. Fixture được seed theo project scope; cleanup bind project ID.

## Kết quả local được giữ lại từ Revision 10–11

Command:

```text
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Mỗi run dưới đây: **1 passed, 0 failed, 0 ignored**. MariaDB 11.8.9, build debug.

| Revision / run | Files / symbols per file | Samples mỗi case | Configured / peak in flight | Related case |
|---|---|---|---|---|
| 11 / default | 20 / 2 | 10 | 1 / 1 | `relation_rows=1`, `related=1`, p95 10,189 µs |
| 10 / smoke | 30 / 3 | 12 | 2 / 2 | `relation_rows=1`, `related=1`, p95 13,926 µs |

Các case trong hai run có `errors=0`, `timeouts=0`, `join_errors=0`.
Cấu hình upper clamp (500 files, 20 symbols/file, 100 repetitions, concurrency 16)
đã có PASS trước Revision 10, chưa xác minh lại với relation fixture mới.
Revision 12–13 chỉ đối chiếu tài liệu; Revision 1 line-number đã chạy lại
benchmark và ghi evidence bên dưới.

## Giới hạn

Đây là local baseline bounded, chưa phải production SLO: chưa có controlled cold database hoặc remote CI evidence. Actual bounded concurrency chạy qua Tokio tasks/semaphore, đo `actual_in_flight_max` và đếm errors/timeouts bằng result accounting/Drop guard. Relation fixture được tạo qua parser/index/reconciliation production path; các run local trên ghi `relation_rows=1` và related case `related=1`. Không có cơ sở mở FULLTEXT/projection, cursor hoặc cache.

## Decision

```text
Benchmark baseline: PASS bounded
Scale optimization: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
```


## Revision 10 fresh evidence

```text
relation_fixture=production_path relation=imports relation_rows=1
related: samples=10 errors=0 timeouts=0 join_errors=0 actual_in_flight_max=1 results=1 related=1
```

Benchmark task accounting now distinguishes success, request error, timeout and join error; failed tasks do not enter latency samples.

## Revision 14 limitation status

Revision 14 made no benchmark or production-code change. The bounded results
above remain the current local evidence. Cold-database, scale/SLO and remote
CI evidence remain unavailable; no production-capacity claim is made.

## Line-number Revision 1 fresh evidence

Command:

```text
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Result: **1 passed, 0 failed, 0 ignored** on MariaDB 11.8.9, debug build.
The run used the default bounded fixture (20 files, 2 symbols per file, 10
samples, configured/actual concurrency 1) and reported:

```text
relation_fixture=production_path relation=imports relation_rows=1
related: samples=10 errors=0 timeouts=0 join_errors=0 actual_in_flight_max=1
results=1 related=1 p95_us=7064
```

This is fresh bounded local evidence only; it does not establish cold-database,
remote-CI, scale, or production-SLO behavior.
