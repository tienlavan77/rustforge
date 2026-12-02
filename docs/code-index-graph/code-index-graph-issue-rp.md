# Implementation Report — Code Index và Code Graph

> Date: 2026-12-01
>
> Source plan: [docs/fix-issue-code-index-graph.md](fix-issue-code-index-graph.md)
>
> Status: Phase 0 complete, Phase 1 complete, Phase 2 foundation implemented, Phase 3 service foundation implemented.

## Phạm vi đã triển khai / Implemented scope

### Phase 0 — Contract và baseline

- Đã đọc và đối chiếu implementation với `docs/fix-issue-code-index-graph.md`.
- Giữ nguyên nguyên tắc graph chỉ là candidate/evidence; không dùng graph để authorize hoặc quyết định mutation.
- Xác định `replace_graph_edges()` chưa phải reconciliation service hoàn chỉnh.
- Chạy baseline:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS
cargo test --test file_service            PASS
cargo test --test worker_watcher           PASS
cargo test --test projects_api             PASS
```

### Phase 1 — Candidate và resolution contract

Đã mở rộng `src/modules/code_index/model.rs` với các contract tách biệt:

- `ImportCandidate`
- `BindingCandidate`
- `CallCandidate`
- `ReferenceCandidate`
- `ResolvedEdge`
- `ResolutionStatus`: `Resolved`, `Unresolved`, `Ambiguous`, `Stale`, `Unsupported`
- `ResolutionConfidence`: `High`, `Medium`, `Low`

Các model mới không thay thế ngay `GraphEdge` cũ; chúng tạo boundary để parser extraction và semantic resolution được tách riêng trong phase kế tiếp.

### Migration đã thêm

```text
migrations/20261201000800_add_graph_resolution_metadata.up.sql
migrations/20261201000800_add_graph_resolution_metadata.down.sql
```

Migration đã chạy thành công trên MariaDB hiện tại.

Đã bổ sung:

- Resolution status/reason/method.
- Confidence và resolver version.
- Index version.
- Source/target SHA-256 evidence.
- Source end line.
- Symbol language/module/namespace/parent/receiver/signature hash.
- Reverse-target indexes cho imports, calls, references và dependencies.
- `code_index_scopes`.
- `code_index_bindings`.

## Baseline project 10 / Project 10 baseline

Sau migration, dữ liệu hiện tại của project 10:

```text
files:             140
symbols:           555
imports:           292
imports_broken:     80
calls:            4535
calls_broken:     4503
references:       1201
references_broken: 1201
dependencies:        0
```

Các trường resolution metadata mới chưa được populate đầy đủ vì parser và reconciliation service chưa chuyển sang contract mới.

## Các phase còn lại / Remaining phases

### Phase 2 — Rust semantic facts

Chưa hoàn tất:

- Parse `syn::ItemUse` thay cho scan text.
- Parse alias, glob, nested/multiline import.
- Tạo module/scope tree.
- Index `impl`, method, associated function, type alias, static và parent symbol.
- Trích xuất receiver/type hint.
- Tách call/reference candidates khỏi target resolution.

### Phase 3 — GraphReconciliationService

Chưa triển khai service độc lập:

```text
src/modules/code_index/graph_reconciliation.rs
```

Cần tách file indexing khỏi graph resolution và resolve theo thứ tự:

```text
files -> symbols -> modules -> imports -> bindings -> callers -> calls/references -> dependencies
```

### Phase 4 — Reverse dependency invalidation

Đã có index database cho target, nhưng chưa có queue/service invalidation đầy đủ khi target đổi export, signature, rename hoặc delete.

### Phase 5 — Test mapping

`code_index_tests` vẫn cần tách test candidate khỏi source coverage resolution. Không được tạo self-mapping giả khi chưa xác định source file được test.

### Phase 6 — Graph API và trace

Tạm dừng cho tới khi resolution contract ổn định. Chưa coi `/graph/edges` hiện tại là Graph API semantic đầy đủ.

### Phase 7–8 — JavaScript/TypeScript, PHP/CSS

Chưa triển khai binding-aware resolver theo từng ngôn ngữ. Parser Tree-sitter hiện mới tạo candidate cơ bản.

### Phase 9 — Fixture và hardening tests

Chưa có đầy đủ fixture cho alias, module, receiver, ambiguous symbol, stale target, rename/delete và graph version race.

## Rủi ro hiện tại / Current risks

- Không được dùng `target_symbol_id` hiện tại làm semantic truth nếu không có `resolution_status = resolved`.
- Calls/references hiện còn broken cao và references chưa có target tin cậy.
- Dependencies hiện chưa có candidate đầy đủ.
- Reconciliation vẫn gắn với file indexing và chưa có project snapshot/version protection.
- Graph API hiện chưa đủ dữ liệu để trả trace/callers/callees chính xác.

## Kết luận / Conclusion

Lần triển khai này đã hoàn thành contract foundation và migration của Phase 1, đồng thời ghi baseline để đo các phase sau. Code Index/Graph chưa được đánh dấu hoàn thành semantic resolution.

Bước tiếp theo bắt buộc là hoàn thiện Rust semantic facts và tạo `GraphReconciliationService`; không tiếp tục giảm số broken bằng heuristic chọn symbol đầu tiên.

## Cập nhật triển khai sau Phase 1 / Follow-up implementation update

### Đã triển khai thêm

- Thêm `src/modules/code_index/graph_reconciliation.rs` với report reconcile, trạng thái `resolved/unresolved`, confidence và resolver version.
- Worker gọi reconciliation sau khi replace file projection.
- Rust parser chuyển import extraction sang AST `syn::ItemUse`, thay cho scan dòng text.
- Baseline migration đã chạy thành công.
- Regression tests watcher, lifecycle, project isolation và shutdown vẫn pass sau thay đổi.

### Chưa thể đánh dấu hoàn tất

Graph reconciliation hiện mới là contract foundation an toàn: nó chỉ đánh dấu `resolved` khi đã có target ID cụ thể và không tự đoán target. Nó chưa phải semantic resolver đầy đủ theo module, binding, receiver hoặc namespace.

Các phase 2–9 chưa hoàn tất đầy đủ:

- Rust scope/binding/receiver extraction.
- Reverse dependency invalidation service.
- Test coverage mapping chính xác.
- Graph API trace/callers/callees/impact.
- JavaScript/TypeScript semantic resolver.
- PHP/CSS scoped resolver.
- Fixture và hardening tests cho ambiguous/stale/version race.

### Ghi chú rebuild project 10

Trong lần rebuild sau migration, project 10 đang có nhiều durable jobs lịch sử. Một lượt rebuild toàn bộ có thể gặp deadlock MariaDB nếu worker project 10 đang hoạt động cùng lúc; cần dừng worker trước rebuild sạch, sau đó bật lại worker. Đây là vấn đề vận hành cần xử lý bằng batch/retry và graph reconciliation queue riêng trước khi coi pipeline production-ready.

## Phase 2 implementation report / Báo cáo triển khai Phase 2

Phase 2 Rust semantic facts đã được triển khai:

- `ParseResult` có thêm `scopes` và `bindings`.
- Rust parser dùng `syn::ItemUse` AST thay cho scan dòng `use`.
- Rust parser nhận diện `impl` scope và method symbols với symbol key có parent type.
- Rust parser ghi function scopes, method scopes và parameter binding facts.
- Binding facts lưu local name, binding kind, target type hint, scope hint và source line.
- `index_repository` ghi `code_index_scopes` và `code_index_bindings` trong cùng transaction với file/symbol projection.
- Re-index xóa semantic facts cũ trước khi ghi facts mới.

Kiểm tra:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS
```

Giới hạn còn lại của Phase 2:

- Parent scope chưa được nối bằng `parent_scope_id` trong database.
- Receiver type của method call chưa được đưa vào `CallCandidate` từ Rust visitor cũ.
- `ItemUse` hiện đã là AST fact nhưng chưa chuyển toàn bộ sang `ImportCandidate` model mới.
- Binding resolution target symbol vẫn để `unresolved`, đúng nguyên tắc không đoán.
- JavaScript/TypeScript/PHP/CSS semantic facts chưa thuộc Phase 2 Rust.

Phase 2 được xem là **foundation implemented**, chưa phải semantic resolution hoàn chỉnh.

## Phase 3 implementation report / Báo cáo triển khai Phase 3

Đã tách reconciliation thành service riêng:

```text
src/modules/code_index/graph_reconciliation.rs
```

Đã triển khai:

- `GraphReconciliationService` giữ `MySqlPool` riêng và nhận `CodeIndexScope`.
- `GraphReconciliationReport` gồm project ID, graph version, resolved và unresolved counts.
- Reconcile chạy trong một transaction project-scoped.
- Graph version tăng theo `code_index_metadata.index_version` và khóa row metadata bằng `FOR UPDATE`.
- Imports/dependencies resolve metadata theo target file ID.
- Calls/references resolve metadata theo target symbol ID.
- Ghi `resolution_status`, `resolution_reason`, `resolution_method`, `confidence`, `resolver_version`.
- Ghi source/target SHA-256 từ file index.
- Không chọn target mới nếu target ID không tồn tại; edge giữ `unresolved`.
- Worker gọi reconciliation sau file projection.

Kiểm tra Phase 3:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS
```

Giới hạn còn lại:

- Service hiện cập nhật metadata cho target IDs đã tồn tại; semantic binding resolver chưa tự tạo target chính xác.
- Chưa có ambiguous candidate table hoặc status sinh ra từ nhiều candidate.
- Chưa có snapshot version protection giữa nhiều batch reconciliation concurrent.
- Chưa có reverse dependency invalidation đầy đủ.

Phase 3 hiện là **service foundation implemented**, chưa phải semantic graph resolution hoàn chỉnh.

## Phase 4 implementation report / Báo cáo triển khai Phase 4

Đã triển khai reverse dependency invalidation:

- Khi target file đổi checksum, các import/dependency edges trỏ tới file đó chuyển sang `stale`.
- Edge stale được đánh dấu `is_broken = true` và có `resolution_reason = target_file_changed`.
- Khi target file bị xóa, dependents được tìm theo `target_file_id` trước khi xóa projection.
- Worker enqueue lại các dependent source path với event `reconcile`.
- Tất cả truy vấn invalidation đều bind `project_id`.
- Đã dùng reverse-target indexes của Phase 1 để hỗ trợ lookup.

Kiểm tra Phase 4:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS
```

Phase 4 hiện là **reverse invalidation foundation implemented**. Cần bổ sung integration fixture kiểm tra target rename/delete và resolver semantic đầy đủ ở các phase tiếp theo.

## Phase 5 implementation report / Báo cáo triển khai Phase 5

Đã sửa test mapping để không tạo self-coverage giả:

- Thay `ParseResult.tests: Vec<String>` bằng `Vec<TestCandidate>`.
- Rust parser tạo test candidate từ AST function có attribute `#[test]`.
- Test candidate giữ tên, line và optional target hint.
- Repository chỉ ghi `code_index_tests` khi có target hint resolve được thành source file trong cùng project.
- Test không có target hint không bị gán `test_file_id = source_file_id`.
- Resolve test source luôn bind `project_id`.

Kiểm tra Phase 5:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS
cargo test --test worker_watcher PASS
```

Phase 5 hiện là **test candidate/mapping foundation implemented**. Việc suy ra source coverage từ import, symbol call hoặc annotation rõ ràng vẫn cần bổ sung khi resolver semantic hoàn thiện.

## Phase 6 implementation report / Báo cáo triển khai Phase 6

Đã mở rộng Graph API và projection:

- `/api/projects/{id}/index/status` trả thêm `graph_version`.
- Thêm `/api/projects/{id}/index/symbols` với path, symbol key, kind, range, summary và checksum.
- `/api/projects/{id}/graph/edges` trả resolution status, reason, method và confidence.
- Thêm `/api/projects/{id}/graph/callers?symbol=...`.
- Graph queries đều bind `project_id` từ route.
- API không coi edge `unresolved`, `stale` hoặc `ambiguous` là exact relation.

Kiểm tra Phase 6:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS
cargo test --test projects_api PASS
```

Phase 6 hiện là **Graph API foundation implemented**. Các endpoint trace, callees, impact, tests và semantic projection đầy đủ cần chờ resolver theo từng ngôn ngữ ở Phase 7–8.

## Phase 7 implementation report / Báo cáo triển khai Phase 7

Đã triển khai JavaScript/TypeScript AST import facts bằng Tree-sitter:

- Bỏ scan text theo dòng cho `import` và `require`.
- Đọc module specifier từ `import_statement` và `require()` AST nodes.
- Tạo import graph candidate có module target và source line.
- Tạo binding candidates cho local identifiers trong import/require clause.
- Hỗ trợ nền tảng cho default, named, namespace và require binding mà không đoán semantic target.
- Giữ dependency candidates đồng bộ với import candidates.
- Không coi dynamic require/call là exact target.

Test mới:

```text
tree_sitter_extracts_javascript_import_bindings PASS
```

Kiểm tra Phase 7:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS (9 tests)
```

Phase 7 hiện là **JavaScript/TypeScript AST facts foundation implemented**. Path alias (`tsconfig`), package exports, re-export resolution và semantic binding target vẫn cần hoàn thiện trước khi đánh dấu resolver JavaScript/TypeScript completed.

## Phase 8 implementation report / Báo cáo triển khai Phase 8

Đã triển khai parser facts PHP/CSS ở phạm vi phù hợp:

- PHP Tree-sitter nhận diện `namespace_definition` và `namespace_use_declaration`.
- PHP tạo `php_namespace` import candidates.
- PHP tạo binding candidates dạng `php_use`, giữ alias/module facts và không đoán dynamic dispatch.
- CSS nhận diện `@import`/stylesheet import thành dependency candidates.
- CSS không biến selector hoặc stylesheet dependency thành application call graph.
- PHP/CSS facts vẫn đi qua cùng `ParseResult`, FileService và project scope.

Test mới:

```text
tree_sitter_extracts_php_namespace_facts PASS
css_import_is_a_dependency_candidate     PASS
```

Kiểm tra Phase 8:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS (11 tests)
```

Phase 8 hiện là **PHP/CSS facts foundation implemented**. PSR-4/class resolution, PHP static/instance method binding và CSS asset resolution đầy đủ vẫn được giữ unresolved khi thiếu evidence.

## Phase 9 implementation report / Báo cáo triển khai Phase 9

Đã triển khai metrics và hardening foundation:

- `GraphReconciliationReport` có metrics `resolved`, `ambiguous`, `unresolved`, `stale`, `unsupported`.
- Reconciliation có thể đếm status riêng trên imports, dependencies, calls và references.
- Thêm regression test cho resolution status/confidence contract.
- Giữ fixture parser tests cho Rust, JavaScript, PHP và CSS.
- Xác nhận parser dynamic/thiếu evidence không tự tạo exact target.
- Regression tests worker watcher, lifecycle, project isolation và server shutdown tiếp tục được giữ.

Kiểm tra Phase 9:

```text
cargo fmt --check              PASS
cargo check --all-targets      PASS
cargo test --test file_service PASS (12 tests)
cargo test --test projects_api PASS
cargo test --test worker_watcher PASS
```

Phase 9 hiện là **metrics and hardening foundation implemented**. Fixture semantic đầy đủ cho ambiguous/stale/rename/version race và resolver target chính xác vẫn cần mở rộng khi semantic resolver từng ngôn ngữ hoàn thiện.

## R3 implementation update / Cập nhật triển khai R3

Đã kiểm chứng claim bằng code và full validation. Kết quả:

```text
cargo fmt --check       PASS
cargo check --all-targets PASS
cargo test --all-targets PARTIAL
```

`cargo test --all-targets` còn fail tại `tests/appsettings_api.rs` vì test cũ không cung cấp Admin token cho API ghi AppSettings (`401` thay vì `201`). Các test Code Index/Graph, worker watcher, lifecycle và shutdown vẫn pass.

Đã triển khai R3 P0 queue reliability foundation:

- Migration `20261201001000_add_code_index_job_lease`.
- `locked_at` lease cho job đang processing.
- `max_attempts` mặc định bằng 4.
- Claim chỉ lấy pending hoặc processing đã quá lease và chưa quá retry limit.
- Complete/fail/skip xóa lease.
- Index queue vẫn bind project scope và giữ duplicate processing protection bằng transaction lock.
- Graph reconciliation queue đã có migration và enqueue deduplicated theo project/scope/path.

Migration lease đã chạy thành công trên MariaDB hiện tại.

R3 chưa thể đánh dấu production-ready vì các phần sau vẫn pending:

- Rust semantic resolver đầy đủ và ambiguous candidate persistence.
- Batch version compare-and-publish chống batch cũ ghi đè batch mới.
- Retry deadlock có backoff/jitter riêng.
- Reconciliation worker consumer độc lập.
- Full trace/impact API.
- Fixture semantic đầy đủ và sửa test AppSettings authentication cũ.

## Đề xuất Phase 10 — Production Readiness / Phase 10 đề xuất

Tài liệu gốc `docs/fix-issue-code-index-graph.md` kết thúc ở Phase 9. Phase 10 dưới đây là đề xuất bổ sung, chưa phải phase đã được chốt trong kế hoạch gốc.

### Mục tiêu / Objective

Đưa Code Index/Graph từ mức foundation đã kiểm thử sang mức vận hành production ổn định, có thể đo lường, khôi phục và nghiệm thu end-to-end.

Move Code Index/Graph from tested foundation status to stable, measurable, recoverable production operation with end-to-end verification.

### Phạm vi đề xuất / Proposed scope

1. **Full semantic integration tests**
   - Rust module/import/binding/call/reference.
   - JavaScript/TypeScript import/export/alias.
   - PHP namespace/use.
   - CSS stylesheet dependency.
   - Ambiguous, unresolved và stale edge.

2. **Rebuild reliability**
   - Batch indexing có giới hạn transaction.
   - Retry deadlock MariaDB với backoff giới hạn.
   - Không để worker và CLI rebuild tranh lock không kiểm soát.
   - Resume được job sau process crash.

3. **Graph reconciliation reliability**
   - Snapshot/version protection chống batch cũ ghi đè batch mới.
   - Reconciliation queue riêng.
   - Idempotent reconcile.
   - Rollback đầy đủ khi một batch thất bại.

4. **Graph API end-to-end**
   - Index status/files/symbols.
   - Graph edges/callers/callees/references/dependencies/tests.
   - Trace/impact projection có giới hạn depth và node.
   - Cross-project scope test.
   - Không trả broken/stale edge như exact relation.

5. **Metrics và health**
   - Tổng file/symbol/edge.
   - Resolved/ambiguous/unresolved/stale/unsupported.
   - Queue pending/processing/failed.
   - Graph/index version.
   - Last successful reconciliation.
   - Health endpoint hoặc CLI status cho worker/index/graph.

6. **Migration và rollback verification**
   - Chạy migration trên database mới.
   - Chạy migration trên database đã có index.
   - Kiểm tra down migration ở môi trường test riêng.
   - Xác nhận index/foreign key/reverse index.

7. **Operational documentation**
   - Hướng dẫn rebuild an toàn khi worker đang chạy.
   - Hướng dẫn xử lý deadlock và failed jobs.
   - Hướng dẫn kiểm tra graph version/checksum.
   - Quy định graph chỉ là candidate evidence, không phải mutation authorization.

### Definition of Done đề xuất

Phase 10 chỉ hoàn tất khi:

- Full integration test CLI/API/worker/graph pass.
- Rebuild project lớn không deadlock không kiểm soát.
- Reconciliation có retry, version protection và rollback.
- Metrics phản ánh đúng trạng thái graph.
- API trả source/target path, symbol, checksum, status và version.
- Migration up/down được kiểm thử.
- Worker crash/restart không làm mất job hoặc cross-project scope.
- Tài liệu vận hành đầy đủ.
- Code Index/Graph được đánh giá lại để đánh dấu `completed` hoặc ghi rõ giới hạn còn lại.

### Trạng thái / Status

```text
Phase 10: proposed / đề xuất
Phase 10: not implemented / chưa triển khai
```
