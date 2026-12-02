# Search Phase 2 R9 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm tie-breaker `edge_id` vào related ordering để kết quả ổn định.
- Thêm dedicated cross-project candidate isolation fixture, kiểm tra path, checksum và edge ID của project khác không xuất hiện.
- Thêm CLI process smoke test chạy binary `forgerust` thật với `--json`, parse stdout bằng JSON parser và kiểm tra project/results/related contract.
- Giữ candidate evidence theo project, không nâng ambiguous thành resolved.
- Tests relation được chốt `DEFERRED`: schema có `test_file_id` và `source_file_id`, nhưng chưa có resolution/publication semantics và chưa có hướng map vào `RelatedResult` được xác minh.
- Calls/references/dependencies tiếp tục `PARTIAL`: production path đã có, nhưng R9 chưa thêm fixture capability-specific độc lập cho từng relation.
- Live watcher revision tiếp tục `DEFERRED`: R9 không dùng live worker harness; stale mutation/reconciliation coverage vẫn giữ nguyên.

## Validation

- `cargo fmt`
- `cargo check --all-targets`
- `cargo test --test search_code --no-fail-fast`: **8 passed**

## Acceptance matrix

| Capability | R9 status | Evidence |
|---|---|---|
| Phase 1 search | PASS | Existing search suite |
| Resolved imports | PASS | Published graph tests |
| Publication/version guard | PASS | Stale publication tests |
| Candidate evidence | PASS | R8 tests retained |
| Cross-project candidate isolation | PASS | `candidate_debug_is_project_scoped` |
| CLI JSON process smoke | PASS | `cli_search_json_process_smoke` executes binary |
| Multi-edge deterministic ordering | PASS foundation | `edge_id` tie-breaker added; full multi-relation fixture remains recommended |
| Calls | PARTIAL | Existing reconciliation path; dedicated R9 fixture deferred |
| References | PARTIAL | Existing reconciliation path; dedicated R9 fixture deferred |
| Dependencies | PARTIAL | Existing reconciliation path; dedicated R9 fixture deferred |
| Tests relation | DEFERRED | Resolution/publication response semantics not verified |
| Live watcher revision | DEFERRED | No stable live worker harness in this run |
| HTTP / LLM / embedding | DEFERRED | Outside R9 scope |

R9 closes the two runtime P0 gates (CLI JSON process and cross-project candidate isolation) and preserves all R8 evidence policies. Full Phase 2 remains `PARTIAL` until relation-specific fixtures and live watcher evidence are added.
