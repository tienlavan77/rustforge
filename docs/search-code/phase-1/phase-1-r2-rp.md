# Báo cáo R2 — Search Phase 1

Ngày: 2026-12-01
Kết quả: FOUNDATION PASS / PRODUCTION RELEASE PARTIAL

## Đã triển khai trong R2

- Tách SQL search khỏi tool sang `src/modules/code_index/search_repository.rs`.
- `CodeSearchTool` giữ validation, normalization, orchestration và ranking.
- Thêm phrase normalization longest-match cho alias tiếng Việt.
- Sửa `matched_fields` để chỉ đúng field đóng góp score.
- Thêm stale metadata mutation integration test.
- Giữ project scope và evidence checksum/index version.

## Test production-path

```text
search_is_project_scoped_and_evidence_backed: PASS
search_rejects_stale_mutations: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

Fixture search đi qua parser registry, index repository, MariaDB thật và SearchTool. Đã kiểm tra project isolation, language/path/kind filter, ranking, checksum, current và stale status.

## CLI smoke

Binary build hiện nhận command:

```text
forgerust project search --help: PASS
--project-id, --query, --language, --path, --kind, --limit, --json: PASS
```

CLI JSON dùng cùng SearchTool và không có SQL riêng trong handler.

## Còn pending

- Chưa có HTTP search endpoint; HTTP vẫn deferred.
- Chưa có CLI integration test chạy command với database fixture và parse toàn bộ stdout JSON.
- `Unsupported` status chưa có production path rõ ràng.
- `code_index_metadata` publication semantics cần tài liệu hóa sâu hơn.
- Stale checksum mutation đã có metadata status test; symbol/file checksum mismatch riêng còn có thể mở rộng.

## Release decision

```text
Search code foundation: PASS
Database integration: PASS
Stale metadata behavior: PASS
Repository boundary: PASS
CLI implementation: PASS
HTTP adapter: DEFERRED
Production release: PARTIAL
```

Không mở graph expansion, embedding hoặc LLM trong R2.
