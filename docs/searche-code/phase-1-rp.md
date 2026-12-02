# Báo cáo triển khai Search Code Phase 1

Ngày: 2026-12-01
Kết quả: foundation implemented

## Đã triển khai

- `src/modules/tools/code_search.rs` — SearchRequest, SearchResponse, ranking và deterministic normalizer.
- `src/modules/tools/mod.rs` — export tool dùng chung.
- `src/modules/mod.rs` — export tools module.
- `project search` CLI dùng chung CodeSearchTool.
- Project scope bắt buộc ở mọi SQL search.
- Filter language/path/kind và limit 1..50.
- Kết quả trả path, symbol, kind, score, matched_fields, checksum, index_version, status.
- Không dùng LLM, embedding, filesystem scan hoặc graph expansion.

## CLI

```bash
forgerust project search --project-id 10 --query "đăng ký user" --limit 10
forgerust project search --project-id 10 --query "AuthService::register" --json
```

CLI hỗ trợ `--language`, `--path`, `--kind`, `--limit`, `--json`.

## Test

```text
query normalization Vietnamese aliases: PASS
qualified Rust symbol normalization: PASS
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
37 unit tests: PASS
0 failed
```

## Giới hạn Phase 1

- Chưa thêm HTTP search endpoint; HTTP được deferred sau khi CLI/service ổn định.
- Chưa có repository integration fixture riêng cho ranking trên project database.
- Chưa có stale checksum mutation fixture riêng.
- Chưa mở graph expansion, cross-language semantic, LLM hoặc embedding.

## Trạng thái

Phase 1 search foundation đã triển khai và compile/test pass. Cần bổ sung integration fixture database và HTTP adapter trước khi gọi Phase 1 hoàn tất tuyệt đối.
