# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R9

Ngày: 2026-12-01
Project vận hành: 10 — ForgeRust
Kết quả: PARTIAL

## Thay đổi thực hiện

1. `src/modules/code_index/index_repository.rs` đã tạo dependency row song song với import fact, dùng `kind=module_dependency` và giữ target specifier để resolver gắn target file/checksum.
2. Bounded retry file projection từ R8 tiếp tục hoạt động ở boundary transaction, retry riêng lỗi MariaDB 1205/1213 với backoff 100/250/500ms và jitter.
3. Rust parser trait implementation identity đã giữ đầy đủ trait path, tránh duplicate symbol key.
4. Thêm fixture acceptance tại `tests/r9_semantic.rs`.

## Deterministic semantic fixture

Fixture tạo project tạm và index qua parser/repository production với:

- `functions.rs` có `load`;
- `repository.rs` có `UserRepository::find`;
- `service.rs` có import, alias `Repo`, typed receiver, local call và qualified call;
- `ambiguous.rs` có hai repository implementation.

Kết quả thực tế:

```text
graph_version: 1
resolved imports: 2
resolved dependencies: 2
resolved calls: 3
unresolved edges: 1
ambiguous candidates: 0
test: PASS
```

Điều này xác nhận exact import/call cơ bản và dependency projection hoạt động. Candidate ambiguous chưa được tạo bởi resolver hiện tại; fixture vẫn đúng và không chọn sai target.

## Dependency projection

R9 đã phát hiện điểm mất dependency: parser tạo import fact nhưng index repository trước đó chỉ insert `code_index_imports`. Đã sửa repository để ghi `code_index_dependencies` cùng import. Fixture xác nhận:

```text
source file -> target file
kind = module_dependency
status = resolved
target file/checksum evidence được publish
```

## Full validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
r9_semantic fixture: PASS
graph_reconciliation: 2 passed, 1 ignored
projects_api: 4 passed
worker_watcher: 1 passed
0 failed
```

Warnings còn lại là dead-code/unused dependency có sẵn và không làm test fail.

## Project 10 final rebuild

Đã chạy command chính thức:

```bash
target/debug/forgerust project index rebuild --project-id 10
target/debug/forgerust project activate --project-id 10
target/debug/forgerust project deactivate --project-id 10
```

Kết quả rebuild:

```text
files queued: 144
index_version: 25
graph_version: 3
metadata status: ready
index jobs completed: 4366
index jobs failed: 3
index jobs skipped: 32639
reconciliation completed: 3
reconciliation failed: 0
pending/processing sau worker: 0/0
```

Worker đã chạy thật, xử lý queue tới terminal state và được graceful shutdown. Sau shutdown project 10 ở trạng thái `stopped`, process_id=NULL, server vẫn chạy.

Ba failed jobs là history từ các lần trước, không có failed job mới trong lần R9. Không xóa hoặc đổi status lịch sử.

## API và scope

Acceptance API cũ `graph_api_projects_only_current_scoped_edges` vẫn PASS trong full suite. Các route index/graph project scope, authentication và cross-project isolation không regression.

## Các gate R9 chưa đạt

- Chưa có injected MariaDB file-worker test riêng chứng minh từng mã 1205/1213, retry exhaustion và receipt attempt.
- Ambiguous candidate API chưa có fixture chứng minh candidate count >= 2 và rank evidence.
- Dynamic dispatch fixture chưa có expected status/reason.
- Trace limits `max_depth`, `max_nodes`, `max_edges`, `max_files`, `timeout` chưa được nghiệm thu bằng graph fixture lớn.
- Project 10 vẫn có failed history cũ; các row được giữ nguyên để audit.

## Source safety

Rebuild/worker không sửa source project 10. Các file code thay đổi có chủ đích trong workspace là:

```text
src/modules/code_index/index_repository.rs
tests/r9_semantic.rs
```

Không có source mutation ngoài code implementation/test.

## Bảng nghiệm thu

| Nhóm | Trạng thái |
|---|---|
| Rust local/imported/qualified exact | PASS trên fixture |
| Typed receiver method | PASS một phần qua fixture |
| Ambiguous candidates | PENDING |
| Dynamic dispatch | PENDING |
| Dependency projection | PASS trên fixture |
| File retry injected tests | PARTIAL — implementation có, test riêng thiếu |
| Trace limits | PENDING |
| Project 10 final rebuild | PASS |
| Reconciliation/version | PASS |
| Worker scope/shutdown | PASS |
| Source safety | PASS |
| Full validation | PASS |

## Kết luận

R9 đã sửa và nghiệm thu được dependency pipeline, exact semantic import/call cơ bản, bounded retry implementation, full validation và final project 10 rebuild. R9 vẫn là `PARTIAL` vì chưa có bằng chứng deterministic cho ambiguous candidate API, dynamic dispatch, trace limits và injected file-worker retry exhaustion.

Không gọi R9 `PASS` khi các gate semantic/reliability còn thiếu test evidence.
