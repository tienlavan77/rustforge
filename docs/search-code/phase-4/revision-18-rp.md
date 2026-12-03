# Giai đoạn 4 Revision 18 — Worker Stage Diagnostics Report

Ngày: 2026-12-02

## Đã triển khai

- Thêm parser-boundary test xác nhận Rust test fixture tạo đúng `TestCandidate`:
  - name `register_test`;
  - target hint `src/auth.rs`.
- Thêm bounded diagnostic cho live worker relation harness:
  - project ID;
  - test/source file IDs;
  - job count theo project/path;
  - pending relation count;
  - stage timeout rõ ràng.
- Giữ flow production pending evidence/deferred resolver và unique relation identity.
- Không direct INSERT relation trong live harness.
- Không thêm MCP.

## Runtime evidence

Live worker harness đã chạy tới kết quả chẩn đoán:

```text
project=1634
test_file_id=8329
source_file_id=8328
jobs=1
pending=0
```

Diễn giải:

```text
FileService write: PASS
File rows: PASS
Watcher/job stage: job tồn tại
Parser boundary: PASS độc lập
code_index_tests row sau worker: FAIL/MISSING
```

Worker job hoàn tất nhưng `code_index_tests` không được tạo trong production transaction. Đây là first failing stage: **worker/index relation insert stage**, trước reconciliation/search. Test vẫn `ignored`; không chuyển thành PASS.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code --no-fail-fast: 14 passed
cargo test --test worker_watcher --no-fail-fast: 4 passed, 1 ignored
```

Parser test:

```text
rust_test_parser_preserves_target_hint: PASS
```

## Acceptance matrix

| Stage/capability | R18 status | Evidence |
|---|---|---|
| Parser target hint | PASS | Parser-boundary test |
| File write/file rows | PASS | Worker fixture diagnostics |
| Durable worker job | PARTIAL | Job count exists, relation job evidence chưa đủ |
| Worker file indexing | PASS | File rows persisted |
| `code_index_tests` production insert | BLOCKED | Job completes nhưng pending=0/relation row missing |
| Deferred source resolution | DEFERRED | Chưa có pending row để resolve |
| Reconciliation/publication | DEFERRED | Relation stage chưa tạo row |
| Search relation=tests | PASS fixture scope | 14 search tests |
| Live worker tests relation creation | DEFERRED/BLOCKED at insert stage | Exact diagnostic above |
| Existing live graph modify/delete | PASS | Existing worker tests |
| MCP | OUT OF SCOPE R18 | Explicit scope lock |

## Next single blocker

Cần nối `TestCandidate` từ `parse_scanned_file` vào `replace_file` transaction trên runtime worker path đang chạy. Parser đã tạo hint, nhưng worker job thực tế chưa tạo pending/resolved row. Không cần thêm migration/helper mới trước khi sửa stage insert này.

## Release decision

`Parser target hint`: **PASS**.

`Search fixture semantics`: **PASS**.

`Worker initial tests relation creation`: **BLOCKED/DEFERRED tại production insert stage**.

`Source-trigger/publication/search live relation`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
