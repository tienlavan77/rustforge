# Phase 3 MVP — Implementation Report

Ngày: 2026-12-01

## Đã triển khai

- Thêm authenticated endpoint `GET /api/projects/{id}/search`.
- HTTP handler dùng chung `CodeSearchTool`, không chứa SQL hoặc graph logic riêng.
- Hỗ trợ query parameters: `q`, `language`, `path`, `kind`, `limit`, `include_related`, `relation`, `related_limit`, `include_non_resolved`.
- Route nằm trong project router hiện tại và dùng Authentication + Admin RBAC middleware hiện có; project ID chỉ lấy từ path.
- Thêm giới hạn query 512 ký tự, `limit` và `related_limit` tối đa 50, cùng whitelist relation.
- Thêm timeout 10 giây cho search HTTP.
- Response bổ sung `graph_version` và `resolver_version` để giữ publication evidence.
- Thêm structured log với project ID, query fingerprint, limit, result count, duration và revision metadata; không log raw query/token/source.
- Thêm HTTP contract test: unauthenticated trả 401, authenticated search trả JSON domain contract, limit không hợp lệ trả 400.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `cargo test --test search_api --test search_code --no-fail-fast`: **11 passed**

## Trạng thái Phase 3 MVP

| Capability | Status |
|---|---|
| Authenticated HTTP search | PASS |
| Shared CLI/HTTP CodeSearchTool | PASS |
| Project route scope and RBAC | PASS theo middleware hiện có |
| Query/limit/relation validation | PASS |
| Timeout policy | PASS |
| Checksum/index/graph evidence | PASS |
| HTTP contract test | PASS |
| CLI/HTTP parity full fixture | PARTIAL — domain tool dùng chung, dedicated byte-for-byte parity test chưa thêm |
| Metrics backend counters | DEFERRED — structured logs đã có |
| Cursor pagination | DEFERRED |
| Cache | DEFERRED |
| Benchmark/FULLTEXT decision | DEFERRED |
| Tests relation semantics | DEFERRED từ Phase 2 |
| Live graph revision sau watcher | DEFERRED từ Phase 2 |
| LLM/embedding | Không triển khai theo MVP |

Phase 3 MVP hiện ở mức **PARTIAL/PASS theo verified scope**: HTTP API authenticated và bounded đã hoạt động trên production search path; parity fixture đầy đủ, metrics counters, pagination, cache và benchmark là các bước tiếp theo.
