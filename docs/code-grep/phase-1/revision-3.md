# `code_grep` Phase 1 — Revision 3

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-grep/phase-1/report.md`, `revision-1.md`, `revision-2.md`  
> Trạng thái: **CORE + Revision 2 IMPLEMENTED — production integration và full acceptance còn mở**

---

## 1. Kết luận sau khi đọc `report.md`

`report.md` đã ghi nhận các hạng mục kỹ thuật của Revision 2 là **đã triển khai**:

- `scan_file` đã probe thêm một match để tránh false-positive `truncated`.
- `scan_file` chỉ materialize danh sách dòng khi cần context.
- `SearchIgnoreCache` đã được thêm và dùng trong một lần traversal, không chạm `CodeCache`.
- Unit/lib checks hiện có vẫn PASS: 16 test `code_grep`, 2 test `path_policy`, 103 lib tests; `cargo check --all-targets`, `cargo fmt --check`, `git diff --check` PASS.

Không lặp lại các việc đã hoàn tất trong Revision 2. Revision 3 tập trung vào **đóng bằng chứng production path và acceptance**, không mở full `rg` parity, MCP registration hoặc EditCache thật.

Các gap còn lại được `report.md` xác nhận:

1. Chưa có DB-backed integration target `tests/code_grep.rs` gọi entrypoint production `code_grep::grep`.
2. Full all-target regression vẫn PARTIAL vì `mcp_http_limits::http_in_flight_limit_and_close` cần quyền MariaDB `LOCK TABLES` trên schema disposable.
3. Cần refresh lại evidence MCP sau Revision 2 và ghi kết quả thực tế, không suy đoán từ unit tests.

---

## 2. Phạm vi Revision 3

### Trong phạm vi

1. Thêm `tests/code_grep.rs` để kiểm tra đường production:

```text
MySQL project row
  -> FileService::root(project_id)
  -> FileService::resolve_search_scope(project_id, path)
  -> tokio::task::spawn_blocking
  -> code_grep::grep_in_root
  -> GrepResponse / CodeGrepError
```

2. Kiểm tra project isolation, path/security error và overlay qua `grep()` async thật.
3. Chạy validation targeted và full regression trên schema disposable mới sau khi database owner cấp quyền cần thiết.
4. Cập nhật `report.md` bằng số liệu/log thực tế; chỉ đổi trạng thái sang COMPLETED khi một lần chạy acceptance sạch trả exit 0.

### Ngoài phạm vi

- Không thêm `files_without_match`, `count`, `count_matches` hoặc các option Phase 2.
- Không đăng ký MCP tool, không sửa `src/modules/mcp/server.rs`, không thêm CLI/API adapter.
- Không populate `symbol_key`.
- Không sửa `CodeCache`, `code_read`, `code_search` hoặc index/graph database.
- Không sửa test để né quyền MariaDB, không thêm `#[ignore]`, không cấp quyền rộng trên database ứng dụng.

---

## 3. Hướng dẫn triển khai integration test

### 3.1. Tạo `tests/code_grep.rs`

Dùng convention và fixture đã có trong `tests/code_read.rs`:

- `Settings::from_env()` để lấy cấu hình tin cậy.
- `create_pool(&settings.database)` và `run_migrations(&pool)`.
- `FileService::new(pool.clone())`.
- Tạo project row disposable với tên/slug có UUID, `root_path` bên dưới `.forgerust/tmp`.
- Gọi `files.create_project_root(project_id).await?`.
- Tạo nội dung test bằng `files.write_file(...)`, không dùng `std::fs::write` để bypass FileService.
- Cleanup chỉ những project/root do test sở hữu.

Nếu helper trong `tests/code_read.rs` là private, copy tối thiểu pattern cần thiết vào `tests/code_grep.rs`; không biến test helper production thành API công khai chỉ để phục vụ test.

### 3.2. Test production happy path và isolation

Tạo tối thiểu hai project disposable:

```text
project A/src/lib.rs = "needle from A\n"
project B/src/lib.rs = "different project\n"
```

Gọi:

```rust
code_grep::grep(
    &files,
    &NoopEditOverlay,
    GrepRequest {
        project_id: project_a,
        path: Some("src/lib.rs".into()),
        pattern: Some("needle".into()),
        ...defaults...
    },
).await?
```

Assert:

- `GrepResponse.project_id == project_a`.
- Kết quả có `src/lib.rs`, `source == GrepSource::Disk`, `dirty == false`.
- `project_b` với cùng path/pattern không đọc nội dung của project A.
- Root/path response luôn là project-relative normalized path, không lộ absolute root.
- `symbol_key` vẫn là `None` ở Phase 1.

Dùng helper tạo request mặc định để mỗi test chỉ thay field đang kiểm tra; không làm thay đổi public contract chỉ vì test.

### 3.3. Test FileService/domain errors qua production entrypoint

Gọi `code_grep::grep` thay vì `grep_in_root` và assert variant domain ổn định:

| Input | Expected |
| --- | --- |
| `project_id` không tồn tại | `CodeGrepError::FileService(FileServiceError::ProjectNotFound)` |
| project có `root_path` không tồn tại | `CodeGrepError::FileService(FileServiceError::ProjectRootMissing)` |
| `path = "../outside.rs"` | `CodeGrepError::InvalidPath(_)` |
| `path = "/etc/passwd"` | `CodeGrepError::InvalidPath(_)` |
| `path = ".env"` hoặc `.git/config` | `CodeGrepError::DeniedPath(_)` |
| path có NUL/control | `CodeGrepError::InvalidPath(_)` hoặc category đã được contract hóa tương đương |

Không assert absolute temporary root, raw database error text, hoặc secret/source content trong error message.

Nếu test project missing root cần insert row trực tiếp vào disposable test schema, chỉ insert metadata tối thiểu, không tạo thư mục; cleanup theo chính project ID được tạo.

### 3.4. Test overlay qua `grep()` async

Tạo mock `EditOverlaySource` trong integration test:

```rust
struct MockOverlay {
    snapshot: OverlaySnapshot,
}

impl EditOverlaySource for MockOverlay {
    fn snapshot(&self, _project_id: u64, _workspace_id: Option<&str>) -> OverlaySnapshot {
        self.snapshot.clone()
    }
}
```

Kiểm tra qua entrypoint production:

1. `Modified`: disk chứa nội dung cũ, overlay chứa `needle-new`; chỉ thấy nội dung mới, `source = EditOverlay`, `dirty = true`.
2. `Created`: path chưa tồn tại trên disk nhưng overlay có entry; tìm được khi `include_overlay = true`.
3. `Deleted`: disk có file khớp nhưng overlay `Deleted`; response không có match/file.
4. `include_overlay = false`: overlay bị bỏ qua, response phản ánh disk.
5. `workspace_id`: mock nhận đúng workspace ID được truyền vào request.

Dùng normalized key (`src/lib.rs`) trong `OverlaySnapshot.entries`. Không đưa `.env`, `.git`, private-key suffix hoặc path traversal vào overlay để kỳ vọng bypass denylist; các path này phải bị reject/skip theo security contract.

---

## 4. Validation code sau khi thêm test

Thực hiện theo thứ tự, ghi output vào thư mục log disposable:

```text
cargo fmt --check
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo check --all-targets
cargo clippy --lib --tests
cargo fmt --check
cargo test --lib --no-fail-fast -- --test-threads=1
```

Sau mỗi thay đổi code, bắt buộc refresh workflow:

```text
code_search -> code_read(symbol, expected_sha256) -> test/validate
```

Các symbol cần xác minh sau thay đổi:

- `src/modules/tools/code_grep.rs::grep`
- `src/modules/tools/code_grep.rs::grep_in_root`
- `src/modules/files/service.rs::resolve_search_scope` hoặc helper production tương ứng
- `tests/code_grep.rs` test functions

Nếu index chưa nhận helper trong `impl FileService`, ghi rõ limitation trong report; không coi kết quả `symbol_not_found` là bằng chứng source không tồn tại.

---

## 5. Full acceptance gate

### 5.1. Database privilege

Theo `report.md`, test còn mở là:

```text
mcp_http_limits::http_in_flight_limit_and_close
MariaDB error 1044 tại LOCK TABLES skills WRITE
```

Chỉ database owner/DBA mới thực hiện grant giới hạn cho schema test:

```sql
GRANT LOCK TABLES ON `forgerust_mcp_test_%`.*
TO 'forgerust'@'127.0.0.1';
FLUSH PRIVILEGES;
```

Không tự chạy grant nếu chưa được ủy quyền rõ ràng. Không cấp quyền cho schema production, không thay đổi user production policy.

### 5.2. Chạy regression sạch

Sau khi quyền đã được cấp:

1. Tạo schema disposable mới, không tái sử dụng schema của lần chạy lỗi.
2. Không truyền `FORGERUST_CONFIG_FILE` từ process cha khi test `worker_startup` cần kiểm tra HOME/user config.
3. Chạy full all-target regression serial với `--test-threads=1`.
4. Xác nhận riêng các test trước đây gây nhiễu:
   - `mcp_http_limits::http_in_flight_limit_and_close`
   - `code_read_daemon_process::two_clients_share_daemon_cache_and_restart`
   - toàn bộ `worker_startup`
5. Chỉ chấp nhận trạng thái:
   - exit code `0`;
   - mọi test không-ignored PASS;
   - test migration đã `#[ignore]` vẫn được ghi nhận là ignored, không gỡ attribute;
   - không còn daemon/worker test process sót lại;
   - schema disposable do lần chạy sở hữu được drop đúng cách.

Nếu grant chưa có hoặc full run tiếp tục lỗi, giữ trạng thái **PARTIAL**, ghi lỗi và log path; không đổi report thành COMPLETED.

---

## 6. Cập nhật báo cáo

Sau khi hoàn tất, cập nhật cuối `docs/code-grep/phase-1/report.md` bằng section `Revision 3 — 2026-12-08` gồm:

- file `tests/code_grep.rs` và các test đã thêm;
- số lượng pass/fail/ignored của targeted tests;
- kết quả full all-target và exit code;
- xác nhận quyền MariaDB chỉ áp dụng trên schema test (không ghi secret/password);
- các log path trong `.forgerust/tmp/code-grep-validation/`;
- trạng thái `COMPLETED` chỉ khi full acceptance đạt exit 0, ngược lại ghi `PARTIAL` và nguyên nhân chính xác.

Không cộng dồn kết quả của nhiều lần chạy lỗi thành một aggregate PASS. Báo cáo phải phân biệt rõ:

```text
core/unit validation
production integration validation
full repository acceptance
```

---

## 7. Definition of Done — Revision 3

1. `tests/code_grep.rs` compile và pass qua production `code_grep::grep`.
2. Có evidence cho project isolation, `ProjectNotFound`, `ProjectRootMissing`, `DeniedPath`, `InvalidPath`.
3. Có evidence cho `Modified`, `Created`, `Deleted`, `include_overlay=false` qua async production entrypoint.
4. `cargo fmt --check`, `cargo check --all-targets`, targeted tests và clippy đạt; warning mới trong file code-grep không được chấp nhận.
5. Full all-target regression đạt exit 0 trong một lần chạy sạch, trừ test `#[ignore]` có sẵn.
6. `report.md` phản ánh đúng evidence thực tế; không claim acceptance COMPLETED nếu database privilege hoặc test còn thiếu.
7. Không mở Phase 2/3/4 và không chạm `CodeCache`.
