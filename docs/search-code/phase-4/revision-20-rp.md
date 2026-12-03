# Giai đoạn 4 Revision 20 — Runtime Boundary Capture Report

Ngày: 2026-12-02

## Đã triển khai

- Live worker harness được cập nhật để:
  - capture worker stderr pipe an toàn;
  - chọn job theo project/path;
  - ghi bounded diagnostic khi relation timeout;
  - phân biệt jobs/pending relation counts.
- Parser boundary test vẫn PASS với `tests_count=1`, target hint exact.
- Không thêm migration/search abstraction mới và không thêm MCP.

## Runtime result

Live harness vẫn chưa đạt relation row và tiếp tục `ignored`. Diagnostic hiện tại giữ:

```text
project_id
 test_file_id/source_file_id
job count theo project/path
pending relation count
```

Worker process được capture stderr pipe nhưng failure stage vẫn là production relation insert: file rows/job tồn tại, `code_index_tests` row không xuất hiện. Chưa có runtime `replace_tests_count`/relation affected-row evidence đủ để claim PASS.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 15 passed
cargo test --test worker_watcher live_worker_invalidates_tests_relation_after_endpoint_modify: ignored
```

## Acceptance matrix

| Stage | R20 status | Evidence |
|---|---|---|
| Parser target hint | PASS | Parser boundary test |
| Worker binary/harness | PARTIAL | stderr pipe + bounded diagnostics |
| File rows | PASS | Existing live fixture |
| Worker job | PARTIAL | Job observed by project/path |
| `replace_file` runtime tests_count | DEFERRED | Chưa thu được giá trị runtime trực tiếp |
| Production relation insert | BLOCKED/DEFERRED | `code_index_tests` row missing |
| Source-trigger/publication/search | DEFERRED | Insert prerequisite chưa PASS |
| Existing graph modify/delete | PASS | Worker regression |
| MCP | OUT OF SCOPE R20 | Explicit scope lock |

## Release decision

`Parser fixture`: **PASS**.

`Runtime boundary capture`: **PARTIAL**.

`Production relation insert`: **BLOCKED/DEFERRED** tại stage trước khi row xuất hiện.

`Source-trigger/publication/search live relation`: **DEFERRED**.

`Mutation acceptance`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
