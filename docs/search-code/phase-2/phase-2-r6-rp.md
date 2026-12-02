# Báo cáo R6 — Search Phase 2 CLI/Tool Acceptance

Ngày: 2026-12-01
Kết quả: PARTIAL

## Đã PASS

- Phase 1 search không regression.
- Resolved import production fixture.
- Publication/version guard.
- Stale exact policy.
- Related status/reason/evidence fields.
- Project-scoped graph query.
- Deterministic related sorting/dedup nền.
- CLI related options.

## Test production-path

```text
search_is_project_scoped_and_evidence_backed: PASS
search_rejects_stale_mutations: PASS
search_related_uses_published_graph_evidence: PASS
search_related_rejects_stale_publication: PASS
cargo test --test search_code: 4 passed
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

## R6 chưa đóng

- Candidate debug chưa expose `RelatedCandidate` list/rank trong response.
- Calls/references/dependencies chưa có fixture capability-specific đầy đủ.
- Tests relation chưa đưa vào default expansion.
- CLI JSON process-level smoke chưa có test riêng parse stdout thật.
- Cross-project candidate debug negative test riêng chưa có.
- Multi-edge fixture nhiều relation cùng target chưa đầy đủ.
- Live watcher revision test chưa chạy; repository stale mutation đã pass.
- HTTP search API ngoài scope.

## Capability matrix

| Capability | Trạng thái |
|---|---|
| Phase 1 search | PASS |
| Resolved imports | PASS |
| Publication guard | PASS |
| Stale exact policy | PASS |
| Candidate debug | PENDING |
| Calls | PARTIAL/DEFERRED |
| References | PARTIAL/DEFERRED |
| Dependencies | PARTIAL/DEFERRED |
| Tests relation | DEFERRED |
| CLI JSON runtime | PENDING |
| Cross-project debug | PENDING |
| Multi-edge deterministic | PARTIAL |
| Live watcher revision | DEFERRED |
| HTTP API | DEFERRED |

## Kết luận

R6 đã giữ vững verified import expansion và publication guard, nhưng chưa đạt Full Phase 2 CLI/tool acceptance vì candidate evidence, CLI process smoke và relation-specific coverage còn thiếu. Không triển khai HTTP, LLM hoặc embedding.
