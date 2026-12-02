# Search Phase 2 R8 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Bổ sung `RelatedCandidate` vào response search với `path`, `symbol_key`, `sha256`, `reason`, `rank`.
- Search repository đọc candidate từ `code_index_edge_candidates` bằng đầy đủ `project_id`, `edge_type`, `edge_id`.
- Candidate được sắp xếp ổn định theo rank, path và symbol snapshot.
- Related result có thể giữ `path = null` khi edge chưa resolve; candidate không bị chọn làm target hiện hành.
- Exact resolved edge luôn trả `candidates: []`.
- Ambiguous/unresolved/stale edge giữ nguyên status và trả candidate evidence nếu có.
- Thêm production-path integration test cho ambiguous candidate, kiểm tra thứ tự deterministic và không nâng status thành `resolved`.
- Giữ publication/version guard và project scope hiện có.

## Validation

- `cargo fmt`
- `cargo check --all-targets`
- `cargo test --test search_code -- --nocapture`: 6 passed
- `cargo test --all-targets --no-fail-fast`: unit/integration suites đã chạy; các test search đều pass.

## Acceptance matrix

| Capability | R8 status | Evidence |
|---|---|---|
| Resolved imports | PASS | Existing production search tests |
| Publication/version guard | PASS | stale publication and mutation tests |
| Candidate status/reason | PASS | candidate query and ambiguous fixture |
| Candidate list/rank/snapshot | PASS | `ambiguous_related_edges_expose_deterministic_candidates` |
| Cross-project candidate isolation | PASS by scoped SQL boundary; dedicated negative fixture remains recommended | query binds project_id |
| Calls | PARTIAL | Existing graph/reconciliation coverage; no new R8 fixture |
| References | PARTIAL | Existing graph/reconciliation coverage; no new R8 fixture |
| Dependencies | PARTIAL | Existing reconciliation coverage; no new R8 fixture |
| Tests relation | DEFERRED | Outside verified schema direction |
| CLI JSON process smoke | DEFERRED | Requires live fixture process/database setup |
| Multi-edge deterministic fixture | PARTIAL | Stable ordering preserved; dedicated multi-edge fixture remains |
| Live watcher revision | DEFERRED | No live worker harness used in this R8 run |
| HTTP API / LLM / embedding | DEFERRED | Explicitly outside R8 scope |

R8 candidate evidence is implemented without changing the graph resolution policy: ambiguous, unresolved, and stale relations remain non-resolved.
