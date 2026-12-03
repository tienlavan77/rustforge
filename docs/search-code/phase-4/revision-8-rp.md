# Giai đoạn 4 Revision 8 — Closure/Handoff Report

Ngày: 2026-12-02

## Scope lock

R8 không bao gồm MCP. Không tạo/sửa `src/mcp`, không thêm MCP dependency, transport, schema, auth hoặc test. MCP chỉ được ghi một dòng: `OUT OF SCOPE R8 — kế hoạch riêng của người dùng`.

Không có trigger product/repro mới cho rename, tests relation, scale/FULLTEXT, cursor hoặc cache. R8 là closure/handoff documentation, không thêm Rust code.

## Regression evidence

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 4 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
./scripts/validate-search-phase3.sh: PASS
```

Migration isolated test tiếp tục `ignored` theo contract; không có test failure.

## Acceptance matrix

| Capability | R8 status | Reason/reopen condition |
|---|---|---|
| Live graph modify | PASS | 4 worker watcher regression tests |
| Live graph delete | PASS | Current graph loại target deleted |
| Rename graph publication | DEFERRED | Requirement/repro + plan riêng |
| Tests relation direction/project scope | PASS audit | Migration/repository evidence |
| Tests relation semantics | DEFERRED | Thiếu publication/version/checksum/RelatedResult contract |
| Scale/FULLTEXT | DEFERRED | SLO/query-plan/load evidence |
| Cursor/cache | DEFERRED | Requirement/degradation evidence |
| CLI/HTTP parity | PASS | Existing parity regression |
| Remote CI R4 SHA | PASS historical | Run 46853065730, SHA d1c0bea |
| MCP | OUT OF SCOPE R8 | Kế hoạch riêng của người dùng |

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R8**.

`Phase 4 overall`: **PARTIAL theo verified scope**; không có code mới hoặc remote run mới trong R8.
