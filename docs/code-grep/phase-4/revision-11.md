# `code_grep` Phase 4 — Revision 11: Sửa bốn target regression, hoàn tất full disposable exit 0 và chốt Phase 4

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 10, `revision-10.md`
> Trạng thái trước revision: **PARTIAL — Phase 4 targeted suites đã pass sau source changes cuối; full disposable all-target regression đang exit 101 với 4 target fail và strict clippy còn diagnostics**

---

## 1. Tóm tắt report hiện tại

### Đã đạt sau source changes cuối (Revision 10)

- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `git diff --check`: **PASS**.
- `cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1`: **9 passed / 0 failed / 0 ignored**.
- Owned disposable MariaDB targeted run: `code_grep` **11/11**, `edit_workspace` **6/6**, `mcp_stdio` **6/6**, `search_code` **16/16**, `worker_watcher` **9/9** (**0 failed / 0 ignored**, exit 0).
- `cargo clippy --lib --tests`: **exit 0** (có warning tồn tại từ trước và 3 lint trong phạm vi Phase 4 khi chạy strict `-D warnings`).

### Vì sao Phase 4 vẫn PARTIAL

Full disposable `cargo test --all-targets --no-fail-fast -- --test-threads=1` chạy thật nhưng trả **exit 101** với 4 target fail:

1. `mcp_cli_tools_local_mutation` (`fresh_registry_code_search_is_default_project_tool`)
2. `projects_api` (2 test trong `lifecycle` trả HTTP 401)
3. `search_api` (2 HTTP test trả HTTP 500)
4. `search_benchmark` (`search_baseline_matrix` không có sample thành công)

Ngoài ra, strict clippy (`-- -D warnings`) có 57 diagnostics toàn repo (gồm 3 lint trên code Phase 4 đã chạm) và chưa có remote CI cho worktree hiện tại.

### Kết quả đối chiếu source bằng `code_search` → `code_read`

1. `tests/mcp_cli_tools_local_mutation.rs:563` (`fresh_registry_code_search_is_default_project_tool`): đang assert danh sách cứng 6 builtin tool cũ (`code_grep`, `code_read`, `code_search`, `skills_*`) và `registry_counts == [1, 6, 8, 13, 0, 0]`. Việc thêm 9 edit tools vào builtin registry làm lệch expectation hoặc lộ khác biệt giữa global catalog với project-bound projection.
2. `src/modules/tools/code_search.rs:136` (`search`) gọi `FileService::workspace_read_guard(request.project_id)` (mở thư mục root trên disk trong `src/modules/files/workspace_transaction.rs:382`). Trong khi đó:
   - `tests/search_api.rs:127` (`project_search_http_contract_is_authenticated_and_bounded`) insert `root_path = /tmp/{name}` trực tiếp vào DB mà **không tạo project root trên disk**.
   - `tests/search_benchmark.rs:45` (`search_baseline_matrix`) insert `root_path = .forgerust/tmp/{name}` trực tiếp vào DB mà **không tạo project root trên disk**.
   - Nếu `workspace_read_guard` gặp `root` không tồn tại trên disk, `code_search::search` sẽ lỗi `FileService` → HTTP `search_api` trả `500` và `search_benchmark` đếm thành `RequestError` (0 successful samples).
3. `tests/projects_api.rs:206` (`lifecycle`): hai test spawn binary thật `forgerust-server` với JWT config test; cần kiểm tra nguyên nhân 401 thật từ log/response (ví dụ mismatch `AUTH_JWT_*`, config loader, token signing hoặc database URL/user state giữa test process và server process). Không đoán mò khi chưa xem log failure thật.

Revision 11 chỉ tập trung sửa đúng 4 target fail này, dọn 3 clippy diagnostics của Phase 4 (không suppress rộng), rồi chạy lại targeted + full disposable all-target regression để chốt Phase 4. Không thay đổi kiến trúc `code_grep`/`code_read`/`EditWorkspace`.

---

## 2. P0 — Sửa 4 target fail của full regression

### 2.1. `mcp_cli_tools_local_mutation`

- Đọc toàn bộ contract bootstrap/catalog trong `src/modules/mcp/registry.rs`, `src/modules/mcp/persistence.rs`, `src/modules/mcp/server.rs` và `tests/mcp_cli_tools_local_mutation.rs:563`.
- Chốt rõ một trong hai hướng đúng với hợp đồng sản phẩm đã thiết kế ở Phase 4:
  - **Nếu 9 edit tools thuộc builtin registry với policy project-scoped (bound stdio only):** cập nhật expectation của `fresh_registry_code_search_is_default_project_tool` (tên tools và counts), đồng thời assert rõ 9 edit tools **không lộ ra** trên global stdio (`project = None`) và **không lộ ra** trên HTTP session.
  - **Nếu bootstrap mặc định không seed policy allow cho edit tools (hoặc tách catalog):** giữ invariant đúng như thiết kế và đảm bảo cả `mcp_stdio`, `edit_workspace` lẫn `mcp_cli_tools_local_mutation` nhất quán một contract duy nhất.
- Không hạ assertion bảo mật (project isolation, global denied, caller `project_id` override denied, HTTP hidden, bootstrap replay idempotency).

### 2.2. `search_api` và `search_benchmark` (root/read-guard contract)

- Kiểm tra rõ nguyên nhân thực tế của HTTP 500 trong `tests/search_api.rs` và `RequestError` trong `tests/search_benchmark.rs` trước khi sửa.
- Xác định đúng boundary cần sửa — **không yếu hóa `workspace_read_guard` để bỏ qua journal đang `Publishing` hay `RecoveryRequired`**:
  - Kiểm tra mọi test fixture của `search_api` và `search_benchmark` có tạo project root thật qua `FileService::create_project_root` (và dọn sạch bằng `FileService::remove_project_root` khi teardown) hay chưa, giống cách `search_code` đã được cập nhật ở Revision 10.
  - Đồng thời kiểm tra semantics của `code_search::search` khi gọi `workspace_read_guard`:
    - Nếu project có root trên disk: bắt buộc phải khóa/kiểm tra journal state (`Publishing`/`RecoveryRequired` phải fail closed).
    - Không tự ý bỏ lỗi missing root trong production nếu contract yêu cầu mọi project hợp lệ phải có root trên disk; ngược lại, nếu contract HTTP/domain cho phép search trên project metadata khi thư mục `.forgerust/edit-transactions` chưa tồn tại nhưng **root vẫn tồn tại**, phải đảm bảo `gate(root, false)` không fail chỉ vì chưa từng có edit transaction.
    - Kiểm tra thêm lỗi HTTP 500 thứ hai trong `search_api` (có thể là `cli_and_http_tests_relation_parity` hoặc test khác cùng file) để chắc không sót nguyên nhân khác ngoài missing root.

### 2.3. `projects_api` (2 test `lifecycle` trả 401)

- Chạy riêng `cargo test --test projects_api --no-fail-fast -- --nocapture --test-threads=1` trong owned disposable schema để lấy body/log 401 chính xác.
- Kiểm tra `tests/projects_api.rs:206` (`worker_lifecycle_and_project_isolation`, `server_sigterm_stops_all_managed_workers`), `start_server`, `admin_token` và auth middleware/config loading (`src/config/settings.rs` / `ConfigSource::load`):
  - Kiểm tra xem `forgerust-server` child process có đang đọc nhầm `FORGERUST_DATABASE_URL` / config file khác với `pool` của test (do disposable schema env hoặc `ConfigSource`) nên user vừa insert trong test DB không tồn tại ở server DB hay không, hoặc JWT secret/issuer/audience bị override bởi config ngoài.
  - Sửa đúng root cause (harness env wiring hoặc production config/auth bug nếu phát hiện thật); **không** bypass auth, không hạ kiểm tra JWT, không bỏ `#[cfg(target_os = "linux")]` test.

---

## 3. P1 — Dọn 3 clippy diagnostics thuộc phạm vi Phase 4

Không cần sửa hàng loạt warning unrelated cũ ngoài phạm vi nếu policy repo không ép `-D warnings`, nhưng phải xử lý sạch các lint trên code mới/đã sửa ở Phase 4:

1. Lint điều kiện trong `FileService` (`workspace_transaction.rs` / `service.rs`).
2. Lint quá nhiều tham số trong `EditWorkspace` (gom vào struct request/params rõ nghĩa thay vì gắn `#[allow(...)]` bừa bãi nếu gọn).
3. Lint complex type trong `edit_patch.rs` (tạo `type` alias nội bộ rõ nghĩa).

Sau đó chạy lại cả:

- `cargo clippy --lib --tests` (bắt buộc **exit 0**);
- `cargo clippy --lib --tests -- -D warnings` (ghi rõ còn bao nhiêu warning pre-existing ngoài Phase 4, và **0 warning** trên các file Phase 4 đã chạm).

---

## 4. P0 — Validation gate để chốt Phase 4

Chạy tuần tự (không có tiến trình Cargo song song) trên **owned disposable MariaDB schema mới** sau source change cuối cùng:

```text
cargo fmt --all --check
cargo check --all-targets
git diff --check
cargo clippy --lib --tests
cargo test --lib workspace_transaction --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_local_mutation --test projects_api --test search_api --test search_benchmark --no-fail-fast -- --test-threads=1
cargo test --test code_grep --test mcp_stdio --test edit_workspace --test worker_watcher --test search_code --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Yêu cầu bằng chứng:

- Tách rõ kết quả từng target: `passed / failed / ignored`, exit code, owned schema ID đã tạo và đã drop.
- Mọi target trong full `cargo test --all-targets` phải đạt **exit 0** (0 failed). Mọi `#[ignore]` test phải được liệt kê riêng và không tính là PASS.
- Chạy lại `code_search` → `code_read` checksum cho các file production vừa sửa sau edit cuối (ghi rõ nếu index chưa kịp refresh).
- Ghi rõ trạng thái Remote CI: chỉ cập nhật remote CI khi commit/push và có run thực tế trên GitHub Actions; không dùng local PASS để thay thế remote CI evidence.

---

## 5. Definition of Done Revision 11

Phase 4 chỉ được chuyển sang **LOCAL ACCEPTED (chờ Remote CI)** hoặc **COMPLETED / ACCEPTED** khi:

1. Cả 4 target từng fail ở Revision 10 (`mcp_cli_tools_local_mutation`, `projects_api`, `search_api`, `search_benchmark`) pass không hạ guard bảo mật hay bỏ fixture thật.
2. Toàn bộ Phase 4 targeted suites (`workspace_transaction`, `code_grep`, `mcp_stdio`, `edit_workspace`, `worker_watcher`, `search_code`) tiếp tục pass sau source change cuối.
3. Không còn clippy warning trên các file Phase 4 đã sửa/thêm; `cargo clippy --lib --tests` exit 0.
4. Full serial disposable `cargo test --all-targets --no-fail-fast -- --test-threads=1` đạt **exit 0** trên source cuối cùng, có chứng cứ dọn sạch schema và fixture root.
5. `docs/code-grep/phase-4/report.md` được đọc, tóm tắt Revision 1–10 trước khi append Revision 11.
6. Chỉ sau khi `docs/code-grep/phase-4/report.md` đạt full exit 0 và ổn định mới cân nhắc tóm tắt vào `docs/code-grep/report.md` (và vẫn tách riêng local acceptance với remote CI nếu chưa push).

Nếu còn bất kỳ target nào fail/blocked trong full run, giữ Phase 4 **PARTIAL**.
