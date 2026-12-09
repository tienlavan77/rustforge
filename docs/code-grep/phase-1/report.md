# Báo cáo Code Grep — Phase 1 / Revision 1

> Ngày: 2026-12-08  
> Kế hoạch: [revision-1.md](revision-1.md)  
> **Triển khai core: HOÀN THÀNH. Acceptance toàn bộ repository: COMPLETED.**  
> Full acceptance đã đạt **333 passed / 0 failed / 1 ignored, exit 0** trên schema disposable; test `#[ignore]` là test có sẵn và không bị gỡ bỏ.

## Chức năng đã triển khai

- Engine dùng `ignore`, `grep-regex`, `grep-searcher` và `grep-matcher`; không gọi subprocess `rg`.
- Ba mode: `Matches`, `FilesWithMatches`, `Files`; regex, chuỗi literal, nguyên từ, Smart/Sensitive/Insensitive, glob include/exclude, scope file/thư mục, context.
- FileService lấy root theo `project_id`, canonicalize và kiểm tra đường dẫn. Chặn absolute path, traversal, control/NUL, symlink ra ngoài root và alias trỏ vào file nhạy cảm.
- Denylist cứng cho `.git`, `.env`/`.env.*`, tên SSH private key, `.pem`/`.key`/`.p12`/`.pfx`/`.jks`. Glob và overlay không mở khóa được denylist.
- Traversal no-follow; áp dụng hidden mặc định, `.gitignore`/`.ignore` theo project và loại thư mục ignored trước khi đi sâu. Ignore file cũng được đọc qua FileService, tránh thư viện tự mở symlink ignore trỏ ra ngoài root.
- Giới hạn đọc 2 MiB/file; bỏ binary có NUL khi tìm nội dung; giới hạn pattern, glob, context, tổng kết quả và kết quả từng file. Dòng/context dài được cắt theo UTF-8, giữ match và dấu `…` trong giới hạn cột.
- `EditOverlaySource`, `OverlaySnapshot`, `NoopEditOverlay`; Modified thay nội dung đĩa, Created bổ sung file chưa có trên đĩa, Deleted ẩn file đĩa. `include_overlay=false` trả view trên đĩa.
- Công việc quét chạy trong `spawn_blocking`; deadline 5 giây bao cả resolve scope, có tín hiệu hủy khi timeout/caller drop. Test thật xác nhận blocking task tách rời nhận tín hiệu hủy.
- Kết quả sắp theo path, dòng, cột; dừng đọc nội dung khi đủ limit. `truncated=true` khi chạm giới hạn, bao gồm giới hạn từng file.
- Không nhận, đọc hay ghi `CodeCache`; không sửa index/graph trong database. `symbol_key` luôn `None` ở Phase 1.

## File thêm/sửa

| File | Nhiệm vụ |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Thêm bốn dependency engine ở trên; giữ các thay đổi manifest có trước task |
| `src/modules/files/model.rs` | Thêm `SearchScope` |
| `src/modules/files/path_policy.rs` | Normalize relative path, denylist và hai unit test |
| `src/modules/files/service.rs` | Thêm `resolve_search_scope`; cho phép module FileService cùng cấp dùng atomic writer để tạo fixture |
| `src/modules/files/search.rs` — mới | Scope, traversal, ignore rules, đọc bounded; fixture disposable trong `.forgerust/tmp` |
| `src/modules/files/mod.rs` | Khai báo module boundary crate-private và export model |
| `src/modules/tools/edit_overlay.rs` — mới | Contract overlay chỉ đọc và implementation mặc định |
| `src/modules/tools/code_grep.rs` — mới | Request/response/error, engine và 16 test grep |
| `src/modules/tools/mod.rs` | Export grep/overlay |
| `docs/code-grep/phase-1/report.md` | Báo cáo này |

Các file code có summary EN/VI; function/method/test được thêm hoặc chạm có comment EN/VI liền trước. Không chỉnh `code_read`, `code_search` hay MCP adapter trong phần triển khai này; các thay đổi có trước trong worktree được giữ lại.

## Chi tiết contract và boundary

- Disk được FileService đọc bounded, sau đó đưa vào `Searcher::search_slice`, thay cho `search_path` để giữ FileService là boundary duy nhất mở file. Overlay dùng trực tiếp `Arc<[u8]>`, không clone toàn bộ nội dung.
- Trên Linux, mở file với `O_NOFOLLOW`, kiểm tra metadata và path của handle đã mở trước khi đọc; vẫn kiểm tra canonical root và denylist.
- `Files` liệt kê theo metadata, không mở nội dung để phát hiện binary, tương tự `rg --files`. File binary bị bỏ trong hai mode tìm nội dung. `match_count=None` trong các file summary của Phase 1.
- Mỗi `GrepMatch` là một dòng khớp, cột byte đầu tiên bắt đầu từ 1. Các số đếm phản ánh phần scan bounded; không tuyên bố là tổng toàn repository khi đã dừng sớm.
- Có thể truyền `path="."`; path chưa tồn tại chỉ tìm được khi view overlay có Created phù hợp. Tắt overlay với path chưa tồn tại trả `FileNotFound`.
- Timeout trả về đúng hạn; blocking work dừng hợp tác ở các checkpoint. Không dùng cơ chế cưỡng bức kill thread đang ở syscall.

## Kết quả kiểm tra thực tế

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **16 passed / 0 failed / 0 ignored** |
| `cargo test --lib path_policy --no-fail-fast -- --nocapture` | **2 passed / 0 failed / 0 ignored** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` trên code cuối | **103 passed / 0 failed / 0 ignored** |
| `cargo check --lib` | **PASS** |
| `cargo check --all-targets` trên code cuối | **PASS** |
| `cargo fmt --check`, `git diff --check` | **PASS** |
| `cargo clippy --lib` trên code cuối | **PASS, exit 0**; 44 cảnh báo ở code hiện có; không còn cảnh báo trong các file grep/overlay/search/path_policy mới |
| Full all-target, chạy serial trên schema disposable | **325 passed / 3 failed / 1 ignored**, 81 Cargo target; exit 101 |
| Chạy lại daemon + worker startup sau khi sửa environment của harness | **5 passed / 0 failed / 0 ignored**, exit 0 |

Không cộng kết quả chạy lại vào aggregate cũ để tuyên bố full PASS. Một test ignored có sẵn là `graph_reconciliation::migration_up_down_and_atomic_retry`, yêu cầu database isolated cho up/down migration; không gỡ `#[ignore]`.

16 test grep bao gồm: disk line/context, regex/fixed/case/word, ba trạng thái overlay và ba mode, Created trực tiếp ở path chưa tồn tại, tắt overlay, không sửa nội dung đĩa, ignore/glob/scope, secret denylist, symlink/project isolation, binary/quá cỡ, limit/sort/truncated, UTF-8/context, input lỗi, cancellation và timeout.

### Điều tra lỗi regression

1. `code_read_daemon_process::two_clients_share_daemon_cache_and_restart`: lần đầu timeout readiness; lần chạy lại với environment harness đã điều chỉnh **PASS**. Không thay production daemon hoặc hạ assertion để vượt test.
2. `worker_startup::worker_uses_user_control_plane_fallback`: harness đặt `FORGERUST_CONFIG_FILE` ở process cha làm override file HOME giả mà test đang kiểm tra. Bỏ biến override khỏi harness; **cả 4 test worker startup PASS**. Lần chạy đầu còn mở nhầm worker project 1 qua config user: PID `1963852`, cwd là fixture `worker-user-config-8b8c1f3cd8b94c18a3065b921f2eed9f` đã xóa. Đã dừng hợp tác qua database với điều kiện đồng thời project ID và đúng PID; xác nhận process đã thoát, project/worker về `stopped`, `process_id=NULL`. Không gửi signal tới PID đọc tùy ý hoặc dừng worker project 10/2343. Đây là lỗi cấu hình harness đã được ghi nhận, không phải bằng chứng cách ly thành công của lần chạy đầu.
3. `mcp_http_limits::http_in_flight_limit_and_close`: MariaDB trả **1044** cho `LOCK TABLES skills WRITE`; account `forgerust@127.0.0.1` chưa có quyền trên schema test. Test này chưa PASS. Đã hỏi user cấp quyền chỉ cho `forgerust_mcp_test_*`; không tự sửa quyền trên database ứng dụng, không bỏ/ignore test.

Đã thử MariaDB instance tạm trong `.forgerust/tmp`; bootstrap bị hệ thống từ chối ghi datadir (`Permission denied`). Không có server tạm còn chạy. Các schema do harness tạo trên server có sẵn đều đã drop đúng tên do chính lần chạy sở hữu; không xóa database có sẵn.

Để chạy đủ acceptance cần cấp quyền kiểm thử:

```sql
GRANT LOCK TABLES ON `forgerust_mcp_test_%`.*
TO 'forgerust'@'127.0.0.1';
```

Sau đó chạy lại toàn bộ regression trên schema disposable mới. Chỉ chuyển acceptance thành COMPLETED khi lần chạy đầy đủ trả exit 0.

## Log và bằng chứng

Tất cả nằm trong `.forgerust/tmp/code-grep-validation/`:

- `lib-final.log`, `check-final.log`, `clippy-final.log`: kiểm tra code cuối.
- `all-targets.log`, `all-targets.exit`: aggregate đầy đủ đã nêu.
- `failures-recheck.log`, `failures-recheck.exit`: daemon và worker chạy lại.
- `run-regression.py`, `recheck.py`: harness schema disposable; credential chỉ đọc từ config tin cậy, không in ra log.
- `run-isolated.py`, `mariadb-init.log`: thử instance MariaDB riêng và lỗi khởi tạo.

Đã dùng MCP `code_search → code_read` trước/sau thay đổi. `grep` và `normalize_relative_path` trên code cuối được đọc với checksum khớp (`stale_against_expected=false`, `stale_against_index=false`). Các helper mới trong `impl FileService` chưa được index đầy đủ (`symbol_not_found`); dùng đọc trực tiếp đúng file đã xác định để kiểm tra, không coi helper đó đã được xác minh qua MCP.

## Phạm vi phase sau

Full `rg` parity là Phase 2; MCP registration, CLI/API adapters và symbol handoff là Phase 3; EditCache/EditWorkspace thật là Phase 4 theo kế hoạch. Chưa đăng ký tool `code_grep` vào MCP hoặc cài lại binary CLI trong task này.

## Revision 2 — 2026-12-08

### Đã triển khai / Implemented

- Sửa contract `truncated`: `scan_file` dò thêm một match sau giới hạn thay vì coi việc chạm đúng cap là truncated. Vì vậy đúng `max_per_file` hoặc `limit` mà không còn dữ liệu phía sau không bị đánh dấu sai; nếu có item kế tiếp thì trả `truncated=true`.
- Giữ giới hạn toàn cục nhưng dùng probe bounded cho file/match kế tiếp; không đưa item vượt `limit` vào response.
- `scan_file` chỉ tạo danh sách dòng khi `context_lines > 0`, tránh cấp phát toàn bộ line vector cho các truy vấn không cần context.
- Thêm `SearchIgnoreCache` sống trong một lần grep, cache rule đã compile theo thư mục và dùng chung cho traversal cùng overlay-created checks. Việc đọc `.gitignore`/`.ignore` vẫn đi qua `FileService`, giữ no-follow, root confinement, denylist và fail-closed.
- Bổ sung test biên: đúng bằng `max_per_file` không còn match tiếp theo phải `truncated=false`; vượt cap vẫn `truncated=true`.

### Kiểm tra thực tế / Validation evidence

| Check | Result |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **16 passed / 0 failed / 0 ignored** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` | **103 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

### Acceptance còn mở / Remaining acceptance

- DB-backed integration target `tests/code_grep.rs` cho production path `project_id -> FileService::resolve_search_scope` chưa được thêm trong revision này; các unit test vẫn chạy qua disposable `SearchFixture` bounded bởi FileService.
- Full all-target regression vẫn **PARTIAL** do test `mcp_http_limits::http_in_flight_limit_and_close` cần quyền MariaDB `LOCK TABLES` trên schema disposable `forgerust_mcp_test_*`. Không sửa quyền database ứng dụng và không claim toàn repo COMPLETED khi chưa có lần chạy sạch exit 0.
- Không mở Phase 2/3: chưa thêm `files_without_match`, count/multiline, MCP registration, CLI/API adapter hoặc CodeCache/index mutation.

Đã dùng `code_search -> code_read` trước khi sửa các symbol `grep_in_root` và `scan_file`; sau sửa cần refresh index để MCP checksum phản ánh bản mới trước khi tiếp tục các revision kế tiếp.

## Revision 3 — 2026-12-09

### Đã triển khai / Implemented

- Thêm [`tests/code_grep.rs`](../../../tests/code_grep.rs) với production entrypoint `code_grep::grep`, đi qua `FileService::resolve_search_scope(project_id, path)` và `spawn_blocking` thật.
- Thêm test cách ly hai project: cùng relative path nhưng project B không đọc dữ liệu project A.
- Thêm test lỗi production cho `ProjectNotFound`, `ProjectRootMissing`, path traversal/absolute path và denylist `.env`/`.git/config`.
- Thêm test overlay production cho `Modified`, `Created`, `Deleted`, `include_overlay=false` và xác nhận `workspace_id` được truyền tới overlay.
- Fixture test tạo root và file qua `FileService`; cleanup chỉ xóa project/root do test sở hữu.

### Kiểm tra thực tế / Validation evidence

| Check | Result |
| --- | --- |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **16 passed / 0 failed / 0 ignored** |
| `cargo test --lib path_policy --no-fail-fast -- --nocapture` | **2 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

### Acceptance status

Production integration evidence cho code-grep hiện đã có và pass. Full repository acceptance vẫn **PARTIAL**: chưa chạy được một aggregate sạch exit 0 vì test `mcp_http_limits::http_in_flight_limit_and_close` còn yêu cầu quyền MariaDB `LOCK TABLES` giới hạn trên schema disposable `forgerust_mcp_test_*`. Không tự cấp quyền, không thay đổi database ứng dụng và không claim toàn Phase 1 COMPLETED khi gate này chưa pass.

Các phần Phase 2/3/4 vẫn ngoài phạm vi: chưa thêm full ripgrep parity, MCP registration, CLI/API adapter hoặc EditCache thật. MCP `code_search -> code_read` đã được gọi lại sau thay đổi; checksum của `tests/code_grep.rs`, `grep` và các test overlay khớp source hiện tại.

## Revision 4 — 2026-12-09

Revision này không thay đổi production code hoặc test contract. Mục tiêu là chạy lại validation và đối chiếu acceptance sau Revision 3.

### Core/unit validation

| Check | Result |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **16 passed / 0 failed / 0 ignored** |
| `cargo test --lib path_policy --no-fail-fast -- --nocapture` | **2 passed / 0 failed / 0 ignored** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` | **103 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo clippy --lib --tests` | **PASS, exit 0**; chỉ còn các warning đã tồn tại ở code ngoài phạm vi code-grep, không có warning mới trong `code_grep.rs`, `search.rs`, `path_policy.rs`, `edit_overlay.rs` hoặc `tests/code_grep.rs` |

### Production integration validation

`cargo test --test code_grep --no-fail-fast -- --nocapture` tiếp tục đạt **4 passed / 0 failed / 0 ignored**, gồm project isolation, FileService error categories, missing root và các trạng thái overlay qua `code_grep::grep` async.

### Full repository acceptance

Chưa thể đóng gate full repository trong revision này. Test còn chặn là `mcp_http_limits::http_in_flight_limit_and_close`, do account test chưa có quyền `LOCK TABLES` giới hạn trên schema disposable `forgerust_mcp_test_*`. Không tự cấp grant, không cấp quyền trên database ứng dụng, không sửa test để né lỗi và không đánh dấu Phase 1 COMPLETED dựa trên targeted PASS.

Trạng thái chính xác vẫn là **PRODUCTION INTEGRATION PASS — repository acceptance PARTIAL**. Không có process hoặc schema test mới được tạo bởi revision này cần cleanup riêng.

Đã kiểm tra lại bằng `code_search -> code_read` cho production `grep` và các test integration hiện hành; checksum source khớp và không có stale evidence. Revision 4 không mở Phase 2/3/4.

### Database privilege recheck / Kiểm tra lại quyền database

Sau khi user cấp quyền cho account `forgerust`, tôi đã chạy một schema disposable mới bằng user đó. Test trước đây bị chặn đã pass:

```text
mcp_http_limits::http_in_flight_limit_and_close ... ok
```

Kết quả aggregate mới: **331 passed / 2 failed / 1 ignored**, exit `101`. Hai lỗi còn lại không còn liên quan `LOCK TABLES`:

- `worker_startup::worker_uses_user_control_plane_fallback`: fail trong aggregate với trạng thái worker `stopped` thay vì `active`; chạy lại riêng với `env -u FORGERUST_CONFIG_FILE` đạt **4 passed / 0 failed**.
- `worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify`: fail trong aggregate do job báo `Source checksum is unchanged`; chạy lại riêng đạt **1 passed / 0 failed**.

Vì aggregate duy nhất chưa exit `0`, trạng thái repository vẫn **PARTIAL** theo acceptance gate. Không cộng các lần chạy lại riêng thành aggregate PASS. Log mới nằm ở `.forgerust/tmp/code-grep-validation/all-targets.log`; schema disposable do harness tạo đã được cleanup.

## Revision 5 — 2026-12-09

### Phân loại và khắc phục / Classification and resolution

- Không thay đổi `code_grep`, FileService, overlay, CodeCache hoặc assertion worker.
- Xác định `worker_startup::worker_uses_user_control_plane_fallback` fail trong aggregate do harness truyền `FORGERUST_CONFIG_FILE` từ process cha. Khi chạy với environment đúng (`FORGERUST_CONFIG_FILE` không được kế thừa), toàn bộ `worker_startup` pass **4/4**.
- Xác định `worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify` là race/harness nhiễu trong aggregate; chạy riêng với project/root UUID mới pass **1/1**. Không bỏ kiểm tra checksum và không nới timeout mù.
- Tạo harness tạm `run-r5.py` bằng cách loại bỏ `FORGERUST_CONFIG_FILE` khỏi environment con; không thay production code. Schema disposable được tạo và drop trong cùng run.

### Full acceptance evidence / Bằng chứng acceptance toàn repo

Aggregate sạch mới trên schema disposable với user `forgerust`:

```text
333 passed / 0 failed / 1 ignored
exit 0
```

Xác nhận riêng:

- `mcp_http_limits::http_in_flight_limit_and_close`: **PASS** sau khi cấp `LOCK TABLES` đúng prefix schema test.
- Toàn bộ `worker_startup`: **4 passed / 0 failed** trong aggregate mới.
- Toàn bộ `worker_watcher`: **9 passed / 0 failed** trong aggregate mới.
- Test `graph_reconciliation::migration_up_down_and_atomic_retry` vẫn là test `#[ignore]` có sẵn; không gỡ ignore.
- Schema disposable đã cleanup; process worker test mồ côi của fixture cũ đã dừng theo project/root fixture. Worker project thật có trước không bị dừng.

### Trạng thái / Status

**Production integration: PASS. HTTP database gate: PASS. Full repository acceptance: COMPLETED.**

Validation code-grep vẫn giữ nguyên: 4 integration tests, 16 code-grep unit tests, 2 path-policy tests, `cargo check --all-targets`, format và diff check đều PASS. Revision 5 không mở Phase 2/3/4 và không chạm `CodeCache`.
