# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R16

Ngày: 2026-12-01
Kết quả: PARTIAL

## Validation thực tế

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
35 unit tests: PASS
projects_api: 5 passed
r14_candidate_lifecycle: 1 passed
r9_semantic: 1 passed
graph_reconciliation: 2 passed, 1 ignored
worker_watcher: 1 passed
0 failed
```

Migration test bị ignored trong suite graph reconciliation đã được chạy isolated ở R14 trên MariaDB tạm và PASS. R16 không thay schema.

## Semantic correctness

Production fixture hiện chứng minh:

- exact Rust imports, calls và dependencies;
- ambiguous edge với nhiều candidate;
- candidate idempotency;
- candidate cross-project isolation;
- static/typed receiver regression không bị phá;
- resolution fields gồm status, reason, method, confidence, checksum và version.

Dynamic dispatch không false-positive tới implementation tùy ý. Tuy nhiên chưa có API acceptance riêng chứng minh `resolution_reason=dynamic_dispatch` hoặc `missing_type_evidence` trên trait-object response.

Candidate source-change, target delete/recreate, signature/export invalidation sâu chưa có fixture production-path đầy đủ.

## Graph trace

Graph API hiện có bounds và trả `truncated`/`truncation_reason` trong model response. Nhưng chưa có fixture exact chain/fan-out được index và reconcile qua production path để thu response thực tế cho:

- max_depth;
- max_nodes;
- max_edges;
- max_files;
- timeout.

Trace gate vẫn PENDING; code path không được tính thay integration evidence.

## Context Engine parity

R16 yêu cầu ContextPack, checksum stale guard, secret-path policy, token budget và API/CLI shared service. Hiện repository chưa có module Context Engine hoặc endpoint/CLI context tương ứng.

Trạng thái: DEFERRED/PENDING, chưa thể gọi PASS.

## Cross-language semantic

Parser registry có parser Rust, JavaScript/JSX, TypeScript/TSX, PHP và CSS. Tuy nhiên R16 yêu cầu semantic fixture production-path riêng cho từng ngôn ngữ; hiện chưa có bộ acceptance đó.

```text
Rust: PASS nền exact/ambiguous fixture
JavaScript: DEFERRED
TypeScript: DEFERRED
PHP: DEFERRED
CSS: PARTIAL — dependency extraction nền
```

## Project 10

R16 không thay đổi production resolver/indexer/worker/trace/schema nên không rebuild lại project 10.

Read-only status:

```text
project 10: stopped
worker: stopped
files indexed: 144
symbols indexed: 676
metadata: ready theo smoke gần nhất
```

## Bảng release gate

| Gate | Kết quả |
|---|---|
| Resolution contract | PASS nền |
| Dynamic dispatch reason API | PARTIAL |
| Candidate source lifecycle | PENDING |
| Candidate target lifecycle | PENDING |
| Trace max_depth/nodes/edges/files/timeout | PENDING |
| Context checksum/security/budget | DEFERRED/PENDING |
| Rust semantic | PASS nền |
| JS/TS semantic | DEFERRED |
| PHP semantic | DEFERRED |
| CSS semantic | PARTIAL |
| Full validation | PASS |
| Regression R14/R15 | PASS nền |
| Project 10 smoke | không cần chạy lại |

## Kết luận

R16 xác nhận baseline build/test và các foundation semantic không regression. R16 vẫn PARTIAL vì chưa có production evidence cho trace limits, candidate lifecycle sâu, dynamic reason API, Context Engine và cross-language semantic fixtures.

Không gọi R16 PASS chỉ vì parser registry hoặc trace bounds tồn tại; các gate này cần response/API/ContextPack thật trong acceptance test.
