# Giai đoạn 4 Revision 22 — Worker Wiring Evidence Report

Ngày: 2026-12-02

## Đã triển khai

- Bổ sung bounded polling helper `wait_for_job_terminal` cho live worker harness.
- Helper truy vấn job theo `project_id + path`, ghi nhận event/status/attempts/error và từ chối failed/skipped.
- Live test kiểm tra riêng source/test job thay vì dùng `jobs=1`.
- Giữ production relation boundary, parser, migration, search guards và không direct INSERT relation.
- Không thêm MCP.

## Runtime status

Live relation test vẫn `ignored` theo blocker đã biết:

```text
worker job/file indexing evidence có
code_index_tests row production worker chưa quan sát được
```

R22 đã cải thiện worker job evidence nhưng chưa đủ để claim worker relation wiring PASS, vì test vẫn dừng ở prerequisite relation row. Không sửa parameter binding hoặc nới search guard.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 15 passed
cargo test --test worker_watcher live_worker_invalidates_tests_relation_after_endpoint_modify: ignored
```

## Acceptance matrix

| Stage | R22 status | Evidence |
|---|---|---|
| Production parser/replace boundary | PASS | R21 production tests |
| Source/test job collection | PARTIAL | Bounded helper added; live relation test remains ignored |
| Worker terminal status guard | PASS implementation | Failed/skipped rejected by helper |
| Worker relation row creation | DEFERRED/BLOCKED | Row still missing in live subprocess path |
| Pending/resolved transition | DEFERRED | No live row to transition |
| Publication/search live relation | DEFERRED | Relation prerequisite missing |
| Existing live graph modify/delete | PASS | Existing watcher tests |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R22 | Explicit scope lock |

## Release decision

`Production replace_file boundary`: **PASS**.

`Worker job wiring observability`: **PASS implementation / runtime relation evidence PARTIAL**.

`Worker relation creation`: **DEFERRED/BLOCKED**.

`Live worker tests-relation mutation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
