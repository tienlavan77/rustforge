# Báo cáo R3 — Verified Graph Expansion cho Search Phase 2

Ngày: 2026-12-01
Kết quả: FOUNDATION PASS / ACCEPTANCE PARTIAL

## Đã triển khai R3

- Production-path related search fixture trong `tests/search_code.rs`.
- Fixture đi qua parser registry, transactional index repository, graph reconciliation và SearchTool.
- `include_related=false` giữ related rỗng.
- `include_related=true` với relation `imports` trả target file thật từ graph row resolved.
- Related response giữ relation, source/target path/symbol, status, reason, method, confidence, checksum và version.
- Query graph được tách trong `search_repository.rs` và bind project scope.
- Fix relation direction cho calls/references bằng target symbol file.

## Evidence production-path

Test `search_related_uses_published_graph_evidence` PASS:

```text
src/lib.rs/functions/service fixture
parser/index/reconciliation: PASS
include_related=false -> related empty
include_related=true + relation=imports -> target src/functions.rs
related status = resolved
project scope: PASS
```

## CLI

CLI options đã có:

```text
--include-related
--relation
--related-limit
--include-non-resolved
--json
```

Ví dụ:

```bash
forgerust project search --project-id 10 --query "đăng ký user" --include-related --relation calls --related-limit 10
```

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code: PASS (3 tests)
cargo test --all-targets --no-fail-fast: PASS
0 failed
```

## Các gate còn thiếu

- Candidate debug expansion chưa trả danh sách candidates trong RelatedResult.
- Chưa có stale related watcher revision fixture riêng.
- Chưa có deterministic dedup/ranking fixture với nhiều edge cùng target.
- HTTP search API vẫn deferred.
- Chưa có fixture đầy đủ cho calls/references exact trên mọi relation.

## Release status

```text
Phase 1 search foundation: PASS
Phase 2 verified graph expansion implementation: PASS foundation
Production related-file acceptance: PASS cho resolved import fixture
Ambiguous/stale/candidate acceptance: PARTIAL
HTTP search API: DEFERRED
LLM/embedding/semantic expansion: không triển khai
```

Phase 2 không tự tạo relation, không đoán target và không mutate index.
