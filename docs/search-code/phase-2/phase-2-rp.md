# Báo cáo triển khai Search Code Phase 2 — Verified Graph Expansion

Ngày: 2026-12-01
Kết quả: FOUNDATION IMPLEMENTED / ACCEPTANCE PARTIAL

## Đã triển khai

- Mở rộng `SearchRequest` với `include_related`, `relation`, `related_limit`, `include_non_resolved`.
- Thêm `RelatedResult` giữ relation, source/target path/symbol, status, reason, method, confidence, checksum và version.
- Thêm `SearchRepository::fetch_related()` trong `src/modules/code_index/search_repository.rs`.
- Graph expansion chỉ đọc edge thật từ `code_index_imports`, `code_index_dependencies`, `code_index_calls`, `code_index_references`.
- Mặc định chỉ trả edge `resolved` và `is_broken=false`.
- `include_non_resolved` cho phép debug status ambiguous/unresolved/stale.
- Related results giữ project scope và giới hạn result.
- CLI thêm `--include-related`, `--relation`, `--related-limit`, `--include-non-resolved`.

## CLI

```bash
forgerust project search \
  --project-id 10 \
  --query "đăng ký user" \
  --include-related \
  --relation calls \
  --related-limit 10
```

JSON search giữ related array và evidence graph.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code: PASS
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

Regression Phase 1 database scope/stale/ranking vẫn PASS.

## Chính sách verified graph

- Không suy luận relation từ tên file/symbol.
- Không biến ambiguous/unresolved/stale thành resolved.
- Không mở rộng graph ngoài project scope.
- Không enqueue hoặc mutate index từ search.
- Relation lấy trực tiếp từ graph row đã reconcile.

## Giới hạn còn lại

- Chưa có fixture production-path riêng chứng minh related resolved edge trên fixture Rust đầy đủ.
- Chưa có candidate debug API/CLI output chi tiết từ `code_index_edge_candidates`.
- Chưa có watcher revision integration test riêng cho related stale sau source change.
- HTTP search endpoint vẫn deferred.
- `tests/search_code.rs` chưa thêm assertion `include_related` do fixture hiện tại chưa tạo exact related edge ổn định.

## Trạng thái

```text
Phase 1 search foundation: PASS
Phase 2 verified graph expansion code: IMPLEMENTED
Phase 2 database/API acceptance: PARTIAL
HTTP search API: DEFERRED
Graph expansion suy diễn/LLM/embedding: không triển khai
```
