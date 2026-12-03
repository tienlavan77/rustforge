# Giai đoạn 4 Revision 7 — Workstream A Closure/Handoff Report

Ngày: 2026-12-02

## Scope lock

R7 không triển khai MCP theo phạm vi tài liệu. Không tạo `src/mcp`, không thêm dependency/test MCP và không dùng MCP để mở tests relation.

R7 cũng không có trigger product/repro cho rename graph, tests relation, scale, cursor hoặc cache. Vì vậy không sửa Rust code và chốt closure/handoff trên evidence hiện có.

## Regression evidence

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test worker_watcher -- --nocapture: 4 passed
cargo test --test search_code -- --nocapture: 10 passed
cargo test --test search_api -- --nocapture: 4 passed
./scripts/validate-search-phase3.sh: PASS
```

Worker watcher giữ:

```text
live graph modify: PASS
live graph delete: PASS
filesystem create/modify/delete: PASS
checksum race/rename filesystem flow: PASS
```

Full regression không có failure; migration isolated test tiếp tục `ignored` theo contract.

## Acceptance matrix

| Capability | R7 status | Reason/reopen condition |
|---|---|---|
| Live graph modify | PASS | Regression bắt buộc |
| Live graph delete | PASS | Regression bắt buộc |
| Rename graph publication | DEFERRED | Chỉ mở với requirement/repro + plan riêng |
| Tests relation direction | PASS audit | Migration/repository FK evidence |
| Tests relation semantics | DEFERRED | Thiếu publication/version/checksum/RelatedResult contract |
| Scale/FULLTEXT | DEFERRED | Cần SLO/query-plan/load evidence |
| Cursor/cache | DEFERRED | Cần requirement/degradation evidence |
| CLI/HTTP parity | PASS | Existing domain parity regression |
| Remote CI R4 SHA | PASS historical | Run 46853065730, SHA d1c0bea |
| MCP | OUT OF SCOPE R7 | Kế hoạch riêng, không review/claim trong R7 |

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R7**.

`Phase 4 overall`: **PARTIAL theo verified scope** nếu bao gồm các capability deferred; không có regression trong Workstream A.
