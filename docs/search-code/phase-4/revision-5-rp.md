# Giai đoạn 4 Revision 5 — Workstream A Closure Report

Ngày: 2026-12-02

## Quyết định phạm vi

Không có product requirement hoặc production repro yêu cầu atomic rename graph publication trong Revision 5. Không có requirement cho tests relation semantics. Vì vậy không thêm code speculative và chốt Workstream A theo verified scope:

```text
Live graph modify: PASS
Live graph delete: PASS
Remote CI đúng Phase 4 SHA: PASS (R4 evidence)
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
```

## Regression evidence

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 4 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
./scripts/validate-search-phase3.sh: PASS
```

Worker watcher regression gồm:

```text
live modify graph publication: PASS
live delete target: PASS
filesystem checksum race/rename: PASS
create/modify/delete indexing: PASS
```

Full validation không có failure; migration isolated test tiếp tục `ignored` theo contract.

## Deferred matrix

| Capability | Status | Chỉ mở lại khi |
|---|---|---|
| Rename graph publication | DEFERRED | Product requirement/repro + plan atomic/eventual rename |
| Tests relation semantics | DEFERRED | Authoritative publication/version/checksum/RelatedResult contract |
| Per-user membership | DEFERRED | Product requirement/schema |
| Metrics backend | DEFERRED | Application telemetry convention |
| Production SLO/FULLTEXT | DEFERRED | SLO + load/query-plan bottleneck evidence |
| Cursor/cache | DEFERRED | Requirement hoặc bounded degradation |
| Live graph rename | DEFERRED | Old/new path publication semantics được xác minh |
| LLM/embedding | Not implemented | Semantic phase riêng được duyệt |

Filesystem rename regression vẫn PASS, nhưng không được gọi là graph rename publication PASS.

## Remote infrastructure

Remote CI đúng commit R4 đã PASS:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
```

Revision 5 chỉ là documentation/closure, không có code/workflow commit mới nên không tạo claim remote run mới.

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope** nếu tính các capability deferred; không có lỗi regression trong modify/delete.
