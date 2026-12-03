# Giai đoạn 4 Revision 4 — Implementation Report

Ngày: 2026-12-02

## Commit boundary và remote CI

Đã kiểm tra diff R3/R4 chỉ gồm:

- `FileService` tạo parent directory qua filesystem boundary;
- live graph modify/delete fixture và bounded polling;
- checksum/publication assertions;
- worker watcher lifecycle.

Commit đã push trên branch `ci/phase3-search-validation`:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
message: test: verify live graph delete revision
```

Remote GitHub Actions run đúng SHA:

```text
run: 46853065730
URL: https://github.com/tienlavan77/rustforge/actions/runs/46853065730
job: https://github.com/tienlavan77/rustforge/actions/runs/46853065730/job/143362480857
head SHA: d1c0beaa147317b96a0731a12b4a7fa04eadc780
conclusion: success
MariaDB readiness: PASS
validation script: PASS
fmt/check/test: PASS
failure diagnostics artifacts: skipped because job succeeded
```

## Live graph status

- Modify target: **PASS** — regression giữ Case A.
- Delete target: **PASS** — Case B E2E qua FileService, worker, reconciliation và search.
- Rename graph publication: **DEFERRED** — watcher filesystem rename đã có regression, nhưng contract hiện tại phát ra old/new event riêng và chưa có atomic graph rename/publication semantics được xác minh. Không dùng filesystem rename để claim graph rename PASS.

## Tests relation

Giữ `DEFERRED`:

```text
Direction test_file_id -> source_file_id: PASS audit
Project scope: PASS audit
Resolution/publication/version/checksum semantics: DEFERRED
RelatedResult/API/CLI mapping: DEFERRED
```

Không thêm `tests` vào related mặc định và không tạo migration/row giả.

## Local validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 4 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
cargo test --all-targets --no-fail-fast: PASS
./scripts/validate-search-phase3.sh: PASS
```

Migration isolated test tiếp tục `ignored` theo contract, không có failure.

## Acceptance matrix

| Capability | R4 status | Evidence |
|---|---|---|
| Watcher filesystem/index | PASS | 4 worker watcher tests |
| Live graph modify | PASS | Case A E2E |
| Live graph delete | PASS | Case B E2E |
| Live graph rename | DEFERRED | Atomic graph rename semantics chưa verified |
| Tests relation direction/project scope | PASS audit | Migration/repository audit |
| Tests relation semantics | DEFERRED | Thiếu publication/checksum/response contract |
| CLI/HTTP parity | PASS | Existing parity regression |
| Candidate/publication/stale policy | PASS | Existing graph/search regression |
| Remote CI đúng Phase 4 SHA | PASS | Run 46853065730 success |

## Release decision

`Live graph modify/delete workstream`: **PASS**.

`Live graph rename publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Remote CI đúng commit`: **PASS**.

`Giai đoạn 4 Revision 4`: **PARTIAL theo verified scope**; modify/delete đã đóng, rename/tests relation còn deferred có lý do kỹ thuật rõ ràng.
