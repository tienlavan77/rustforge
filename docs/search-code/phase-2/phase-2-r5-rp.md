# Báo cáo R5 — Search Phase 2

Ngày: 2026-12-01
Kết quả: PARTIAL

## Đã xác nhận

- Resolved import production fixture PASS.
- Publication/version guard PASS.
- Stale exact related filtering PASS.
- Deterministic related output nền PASS.
- Phase 1 regression PASS.
- CLI related options đã có và dùng chung SearchTool.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

## R5 còn thiếu

- Candidate debug contract/list chưa expose trong RelatedResult.
- Calls/references/dependencies chưa có fixture acceptance riêng đầy đủ.
- Tests relation chưa đưa vào default expansion.
- CLI JSON runtime process-level smoke chưa có test riêng parse stdout.
- Cross-project candidate debug negative test riêng chưa có.
- Multi-edge dedup/ranking fixture chưa đủ.
- Live watcher revision test chưa chạy; repository stale mutation đã có.
- HTTP/LLM/embedding không triển khai theo scope.

## Release status

```text
Resolved imports: PASS
Publication guard: PASS
Stale policy: PASS
Phase 1 regression: PASS
Candidate debug: PENDING
Other relations: PARTIAL/DEFERRED
CLI JSON runtime: PENDING
Full Phase 2 CLI/tool acceptance: NOT COMPLETE
```

Không gọi R5 PASS toàn bộ khi candidate evidence và relation-specific fixtures chưa có output production riêng.
