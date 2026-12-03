# Giai đoạn 4 Revision 3 — Implementation Report

Ngày: 2026-12-02

## Case A — Modify target

Giữ nguyên và regression lại live graph modify:

```text
FileService mutation
-> watcher event
-> durable job
-> worker claim/index/complete
-> reconciliation
-> graph publication
-> CodeSearchTool current related
```

`live_worker_publishes_new_graph_revision`: **PASS**.

Assertions:

- checksum target mới khác checksum cũ;
- graph publication version tăng;
- search related trả target checksum mới;
- search related trả graph version mới.

## Case B — Delete target

Đã thêm `live_worker_deletes_target_from_current_graph` với fixture production path:

```text
1. Tạo target/source/module qua FileService.
2. Chờ resolved current import và ghi old graph version.
3. Xóa target qua `FileService::delete_file` với checksum thật.
4. Chờ target projection biến mất, current edge biến mất và graph version tăng.
5. Gọi CodeSearchTool.
6. Xác nhận target deleted không còn được trả như resolved/current.
```

Case B: **PASS**.

Observed contract hiện tại là hard-delete file projection và loại current edge qua publication/current guard; test không áp đặt tombstone/stale status ngoài contract thật.

## Tests relation

Giữ `DEFERRED` theo schema audit:

- `test_file_id -> code_index_files.id`: verified;
- `source_file_id -> code_index_files.id`: verified;
- project scope: verified;
- resolution/publication/version/checksum semantics: chưa có;
- RelatedResult direction/API mapping: chưa có.

Không thêm tests relation vào default search/API, không tạo mock graph row và không ép resolved status.

## Remote CI

Môi trường hiện tại không có `gh` hoặc GitHub runtime access. Không có run ID/URL/SHA Phase 4 để xác minh. Remote CI giữ `BLOCKED/PENDING`; không dùng run Phase 3 thay thế.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 4 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
./scripts/validate-search-phase3.sh: PASS
cargo test --all-targets --no-fail-fast: PASS
```

Migration isolated test tiếp tục `ignored` theo contract; không có failure.

## Acceptance matrix

| Capability | R3 status | Evidence |
|---|---|---|
| Watcher filesystem/index flow | PASS | 4 worker watcher tests |
| Live graph — modify target | PASS | Case A E2E |
| Live graph — delete target | PASS | Case B E2E |
| Live graph — rename target | DEFERRED as graph publication case | Existing filesystem rename regression only |
| Tests relation direction | PASS audit | Migration/repository evidence |
| Tests relation semantics | DEFERRED | Missing authoritative publication/checksum/response contract |
| CLI/HTTP parity | PASS existing | Search/API regression |
| Candidate/publication/stale policy | PASS existing | Search/graph regression |
| Remote CI Phase 4 SHA | BLOCKED/PENDING | GitHub access unavailable |

## Release decision

`Live graph modify`: **PASS**.

`Live graph delete`: **PASS**.

`Tests relation semantics`: **DEFERRED**.

`Phase 4 Workstream A`: **PASS for modify/delete verified scope**.

`Phase 4 overall`: **PARTIAL** vì tests relation semantics, graph rename lifecycle và remote CI evidence chưa đóng.
