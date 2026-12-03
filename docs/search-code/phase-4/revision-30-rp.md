# Revision 30 — CLI/HTTP Parity và Release Gap Report

Ngày thực hiện: 2026-12-03

## Phạm vi đã triển khai

R30 bổ sung parity riêng cho quan hệ `tests` và chốt rõ các gap retry/subprocess. Không thay đổi parser, snapshot semantics hoặc mutation contract đã PASS ở R29.

## Workstream A — CLI/HTTP parity

Đã thêm test `cli_and_http_tests_relation_parity` tại `tests/search_api.rs`.

Fixture dùng parser và `replace_file` production cho `src/auth.rs` và `tests/auth.rs`, sau đó gọi reconciliation. CLI chạy:

```text
forgerust project search --project-id <id> --query register --include-related --relation tests --json
```

HTTP gọi endpoint đã xác thực:

```text
GET /api/projects/{id}/search?q=register&include_related=true&relation=tests
```

Hai adapter đều đi qua `SearchRequest` và `code_search::search`; test so sánh JSON semantic đầy đủ, đồng thời xác nhận relation là `tests` và trạng thái `resolved`. Token được tạo từ user/role tables của fixture, không hardcode credential.

Kết quả: **PASS**.

Các test auth và project scope hiện có tiếp tục PASS, gồm unauthenticated `401`, non-admin `403`, và không trả dữ liệu project khác.

## Workstream B — retry/failure atomicity

Audit production path:

- `index_worker::process_once` claim job, gọi `index_repository::replace_file`, rồi chỉ complete job sau khi transaction index thành công.
- `replace_file` dùng transaction và retry lock contention.
- Reconciliation có lease/retry bounded riêng.

Codebase hiện chưa có failure-injection convention/test hook ở các boundary “sau relation mutation trước commit” hoặc “sau facts_changed trước commit”. Không thêm hook phức tạp chỉ để làm xanh checklist và không giả tạo lỗi bằng direct SQL mutation.

Kết quả:

```text
happy-path idempotency: PASS (R29)
lock-contention retry unit coverage: PASS
failure-injection rollback atomicity: PARTIAL/BLOCKED
```

Giới hạn này được ghi rõ, không claim full failure atomicity.

## Workstream C — subprocess watcher relation

Đã giữ một instrumented subprocess acceptance test tại `tests/worker_watcher.rs:357`. Test hiện vẫn `#[ignore]` vì sau watcher event và job processing, subprocess chưa tạo được row `code_index_tests` ổn định; đây là boundary thiếu evidence trong production subprocess path, không phải lỗi của in-process worker entrypoint.

Các bằng chứng in-process R29 không được dùng để claim subprocess PASS.

Quyết định release:

```text
subprocess watcher relation lifecycle: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Next fix nếu mở scope riêng: instrument `src/worker/index_worker.rs:20` và watcher subprocess để ghi receipt/job terminal cho cả source/test, rồi theo dõi relation insert sau khi hai projection đã tồn tại.

## Regression matrix

| Capability | Status |
|---|---|
| R29 in-process mutation matrix | PASS |
| Domain current/stale/delete guards | PASS |
| CLI/HTTP `relation=tests` parity | PASS |
| Auth/project scope parity | PASS |
| Happy-path idempotency | PASS |
| Lock-contention retry | PASS |
| Failure-injection atomicity | PARTIAL/BLOCKED — chưa có test hook convention |
| Subprocess watcher relation | BLOCKED — ngoài current release scope |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |

## Validation

Đã chạy thành công:

```text
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Kết quả targeted: worker watcher `7 passed, 1 ignored`; search code `16 passed`; search API `5 passed`. Một lần chạy all-targets song song gặp MariaDB deadlock 1213 ở test `multi_relation_edges_are_preserved_and_stable`; chạy lại riêng và full suite tuần tự (`--test-threads=1`) đều PASS. Đây là contention môi trường test, không phải assertion failure cố định.

## Kết luận Revision 30

**CLI/HTTP relation-specific parity: COMPLETE/PASS.**

**R30 release decision: PARTIAL hợp lệ** — in-process lifecycle và adapter parity đã PASS; failure-injection atomicity chưa có convention nên PARTIAL/BLOCKED; subprocess watcher relation được chốt BLOCKED ngoài release scope thay vì để DEFERRED vô thời hạn.

Phase 4 chưa được claim full PASS do hai giới hạn được nêu rõ ở trên.
