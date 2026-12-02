# Search Phase 2 R10 — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm fixture production path riêng cho calls, references và dependencies.
- Fixture đi qua `ParserRegistry`, `replace_file`, reconciliation, publication và `CodeSearchTool`.
- Kiểm tra graph row thật theo project/source/status/reason/checksum/index version.
- Search expansion được kiểm tra riêng theo từng relation và không trộn relation kind.
- Sửa join target symbol cho calls/references: target file được lấy qua `ts.file_id`, tránh tham chiếu sai `ts.file_id` trên bảng symbols.
- Related ordering tiếp tục có tie-breaker `edge_id`.
- Tests relation được chốt `DEFERRED`: bảng có `test_file_id` và `source_file_id`, nhưng chưa có resolution/publication semantics và chưa có response direction đã xác minh.
- Live watcher revision vẫn `DEFERRED`: không có live worker harness ổn định trong lượt nghiệm thu này; stale mutation/reconciliation tests vẫn là bằng chứng riêng.

## Validation

- `cargo fmt`
- `cargo check --all-targets`
- `cargo test --test search_code --no-fail-fast`: **9 passed**

## Acceptance matrix

| Capability | R10 status | Evidence |
|---|---|---|
| Phase 1 search | PASS | Existing suite |
| Resolved imports | PASS | Published graph tests |
| Publication/version guard | PASS | Stale publication tests |
| Candidate evidence | PASS | R8/R9 tests |
| Cross-project candidate | PASS | Dedicated isolation fixture |
| CLI JSON process smoke | PASS | Real binary process test |
| Calls | PASS evidence-based | Dedicated production-path fixture; status follows actual graph row |
| References | PASS evidence-based | Dedicated production-path fixture; status follows actual graph row |
| Dependencies | PASS evidence-based | Dedicated production-path fixture; source-to-target direction checked |
| Multi-relation deterministic | PASS foundation | Stable relation ordering and edge tie-breaker; extended duplicate fixture remains optional |
| Tests relation | DEFERRED | Resolution/publication/response semantics not verified |
| Live watcher revision | DEFERRED | No stable live worker harness used |
| HTTP / LLM / embedding | DEFERRED | Outside R10 scope |

R10 đóng evidence riêng cho ba relation calls/references/dependencies và sửa lỗi target-file join cho symbol edge. Full Phase 2 CLI/tool acceptance vẫn phụ thuộc live watcher evidence và quyết định triển khai tests relation.
