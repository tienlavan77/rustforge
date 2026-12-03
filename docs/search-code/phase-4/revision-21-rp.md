# Giai đoạn 4 Revision 21 — Production Boundary Acceptance Report

Ngày: 2026-12-02

## Acceptance A — production `replace_file`

Đã thêm `production_replace_file_creates_tests_relation_in_both_orders` dùng đúng production API:

```text
ParserRegistry::with_supported_languages
parse_scanned_file
index_repository::replace_file
```

Không direct INSERT `code_index_tests`.

Hai thứ tự đã PASS:

```text
source-before-test -> resolved relation
 test-before-source -> pending/deferred path rồi resolved khi source indexed
```

Assertions:

```text
logical relation row tồn tại
source_file_id có giá trị
resolution_status=resolved
relation không duplicate sau re-index cùng input
```

Root cause được sửa: resolved INSERT bind sai thứ tự parameter (`source_file_id` được bind vào vị trí `test_name`), khiến relation production không xuất hiện đúng. Query đã sửa để bind `test_name`, checksum, target hint, project và source ID theo đúng SQL placeholder.

## Acceptance B — live worker wiring

Live worker harness vẫn chưa tạo relation row trong thời gian polling và test tiếp tục `ignored`:

```text
worker job/file rows có
code_index_tests row chưa quan sát được
```

Vì vậy không claim worker wiring hoặc live mutation propagation PASS từ Acceptance A.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 16 passed
cargo test --test worker_watcher live_worker_invalidates_tests_relation_after_endpoint_modify: ignored
```

## Acceptance matrix

| Boundary | Status | Evidence |
|---|---|---|
| Parser production | PASS | Target hint boundary test |
| replace_file source-before-test | PASS | Production API test |
| replace_file test-before-source | PASS | Production API test + source trigger |
| Idempotent re-index | PASS | Logical count stable |
| Worker job wiring | DEFERRED | Live row still missing |
| Publication/search live relation | DEFERRED | Worker prerequisite chưa PASS |
| Existing live graph modify/delete | PASS | Worker regression |
| Rename graph publication | DEFERRED | No requirement |
| MCP | OUT OF SCOPE R21 | Explicit scope lock |

## Release decision

`Production relation insert boundary`: **PASS**.

`Source-trigger resolution via direct production boundary`: **PASS**.

`Live worker relation creation/wiring`: **DEFERRED** vì subprocess worker vẫn chưa quan sát `code_index_tests` row.

`Live worker mutation propagation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
