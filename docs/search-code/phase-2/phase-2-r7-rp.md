# Báo cáo R7 — Search Phase 2 CLI/Tool Acceptance

Ngày: 2026-12-01
Kết quả: PARTIAL

## Đã triển khai

- Related result giữ edge_id để audit/debug deterministic.
- Related query tiếp tục bind project scope và publication guard.
- Related limit được kiểm tra production fixture.
- Resolved import production fixture giữ nguyên.
- Stale/publication mutation không trả exact related.
- Related output ordering và dedup nền được giữ ổn định.

## Tests

\`\`\`text
search_related_uses_published_graph_evidence: PASS
search_related_rejects_stale_publication: PASS
related_edges_keep_stable_ids_and_limit: PASS
search_is_project_scoped_and_evidence_backed: PASS
search_rejects_stale_mutations: PASS
cargo fmt/check: PASS
cargo test --test search_code: 5 passed
cargo test --all-targets --no-fail-fast: PASS
0 failed
\`\`\`

## Capability matrix

| Capability | Trạng thái |
|---|---|
| Phase 1 search | PASS |
| Resolved imports | PASS |
| Publication guard | PASS |
| Candidate debug status/reason | PARTIAL |
| Candidate list/rank/snapshot | DEFERRED |
| Calls | PARTIAL/DEFERRED |
| References | PARTIAL/DEFERRED |
| Dependencies | PARTIAL/DEFERRED |
| Tests relation | DEFERRED |
| CLI JSON process smoke | PENDING riêng |
| Cross-project candidate debug | PENDING riêng |
| Multi-edge deterministic | PASS nền |
| Live watcher revision | DEFERRED |
| HTTP API | DEFERRED |

## Giới hạn R7

Candidate list chưa được query từ \`code_index_edge_candidates\`; edge ID hiện có nhưng RelatedResult chưa chứa RelatedCandidate[]. Calls/references/dependencies chưa có fixture capability-specific đầy đủ. CLI JSON process-level smoke chưa có test riêng chạy binary và parse stdout. Live watcher revision chưa chạy.

## Kết luận

R7 giữ vững verified imports, publication guard, stale filtering và deterministic related output. R7 vẫn chưa đạt Full Phase 2 CLI/tool acceptance vì candidate evidence chi tiết, process JSON smoke và relation-specific fixtures còn thiếu. HTTP, LLM và embedding tiếp tục ngoài scope.

