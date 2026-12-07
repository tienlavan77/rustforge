# Code Search Last Phase — Query Plan Report

Ngày: 2026-12-07

## Trạng thái

Bounded EXPLAIN capture is implemented in `tests/search_benchmark.rs`. EXPLAIN failures now fail the benchmark instead of producing empty summaries. The seed file query used index `idx_code_index_files_project_sha` with access type `ref` on the local MariaDB fixture. Revision 11 default capture covered imports, dependencies, calls, references and tests. The relation tables used project-bound joins; dependencies used `range`, and the other four used `ref`. Revision 12–13 carried forward this evidence without rerunning EXPLAIN.

```text
Query-plan evidence: PASS bounded — seed and five relation shapes
Relation fixture: PASS bounded — production parser/index/reconciliation; relation_rows=1, related=1
Exact production `fetch_related` SQL parity: PASS bounded — EXPLAIN uses the shared allowlisted builder in resolved-only mode
Configured concurrency: bounded/clamped; actual concurrent execution is measured by benchmark `actual_in_flight_max`
FULLTEXT/projection: DEFERRED
```

Decision gate vẫn yêu cầu workload đại diện và before/after correctness evidence trước khi thay đổi SQL/index.


## Revision 10

The benchmark no longer duplicates relation SQL. `fetch_related` and EXPLAIN use the same fixed relation allowlist and SQL builder, preserving project, publication, resolver, checksum and limit guards.

## Revision 14 limitation status

No query-plan or index change was made. The five relation shapes remain
bounded local evidence only; optimization stays deferred until a measured
bottleneck or accepted production SLO opens that gate.
