# Báo cáo R4 — Search Phase 2 Verified Graph Expansion

Ngày: 2026-12-01
Kết quả: FOUNDATION PASS / ACCEPTANCE PARTIAL

## Đã triển khai R4

- Publication/version guard cho related exact query.
- Exact related yêu cầu metadata `ready`, graph/index publication đồng bộ, edge version hiện hành, resolver version phù hợp và edge không broken.
- Deterministic related sort/dedup theo path, symbol và relation.
- Stale metadata không còn trả related exact.
- Integration fixture stale publication.

## Test thực tế

```text
search_is_project_scoped_and_evidence_backed: PASS
search_rejects_stale_mutations: PASS
search_related_uses_published_graph_evidence: PASS
search_related_rejects_stale_publication: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

## Policy verified graph

Related mặc định chỉ gồm:

```text
resolution_status = resolved
is_broken = false
metadata.status = ready
metadata.graph_index_version = metadata.index_version
edge.index_version = metadata.index_version
resolver version phù hợp
```

`include_non_resolved` chỉ dùng debug evidence và không biến edge thành resolved.

## Các gate còn thiếu

- Candidate debug chưa expose danh sách `RelatedCandidate` trong response.
- Chưa có fixture stale watcher revision đầy đủ qua worker live.
- Chưa có calls/references/dependencies fixture riêng cho mọi relation.
- Chưa có CLI JSON runtime integration test parse stdout thật.
- HTTP search API vẫn deferred.
- Tests relation chưa đưa vào default expansion do schema semantics khác.

## Validation

R4 regression/full suite pass. Không triển khai HTTP, LLM, embedding hoặc suy diễn relation.

## Release status

```text
Phase 1 foundation: PASS
Resolved import expansion: PASS
Publication/version guard: PASS
Stale exact filtering: PASS
Deterministic related output: PASS nền
Candidate debug: PENDING
Full Phase 2 acceptance: PARTIAL
HTTP API: DEFERRED
```
