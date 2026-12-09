# `code_grep` Phase 1 — Revision 4

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-1/report.md`, `revision-2.md`, `revision-3.md`  
> Trạng thái: **PRODUCTION INTEGRATION PASS — repository acceptance vẫn PARTIAL vì database privilege**

---

## 1. Kết luận sau Revision 3

`report.md` đã xác nhận các hạng mục code của Revision 2 và production integration của Revision 3 đều đạt:

- `tests/code_grep.rs` đã tồn tại và gọi `code_grep::grep` qua đường production thật.
- Production path đã đi qua `project_id -> FileService::resolve_search_scope -> spawn_blocking`.
- Project isolation đã được kiểm chứng.
- Các trạng thái `Modified`, `Created`, `Deleted`, `include_overlay=false` và `workspace_id` đã được kiểm chứng qua async entrypoint.
- Kết quả targeted hiện có: 4 integration tests, 16 `code_grep` unit tests, 2 `path_policy` unit tests; các check format, check all-targets và diff check PASS.

**Không triển khai lại test hoặc sửa core engine trong Revision 4.** Gap duy nhất được report ghi nhận là full all-target acceptance chưa đạt vì:

```text
mcp_http_limits::http_in_flight_limit_and_close
MariaDB error 1044 tại LOCK TABLES skills WRITE
```

Revision 4 chỉ hướng dẫn đóng acceptance gate một cách reproducible và cập nhật evidence chính xác. Nếu chưa có quyền database phù hợp, kết quả bắt buộc vẫn là `PARTIAL`.

---

## 2. Phạm vi Revision 4

### Trong phạm vi

1. Xác minh trạng thái working tree và các file của code-grep không bị thay đổi ngoài chủ ý.
2. Chạy lại targeted validation sau khi report Revision 3 đã được cập nhật.
3. Có quyền database owner/DBA cấp giới hạn cho disposable test schemas thì chạy full regression sạch.
4. Đối chiếu các test failure và phân loại lỗi môi trường/harness với lỗi production code.
5. Cập nhật `docs/code-grep/phase-1/report.md` bằng evidence của lần chạy mới.

### Ngoài phạm vi

- Không sửa `tests/mcp_http_limits.rs` để bỏ `LOCK TABLES`.
- Không thêm `#[ignore]`, không hạ assertion, không đổi logic in-flight limit/close.
- Không tự cấp quyền MariaDB nếu chưa được user/DBA ủy quyền rõ ràng.
- Không cấp quyền cho database ứng dụng hoặc wildcard ngoài prefix schema test.
- Không mở Phase 2 full `rg` parity.
- Không đăng ký MCP tool, không sửa MCP/CLI/API adapter, không triển khai EditCache.
- Không chạm `CodeCache`, `code_read`, `code_search` hoặc index/graph persistence.

---

## 3. Targeted validation trước full regression

Chạy trong repository root và lưu log vào thư mục disposable đã được report sử dụng:

```text
cargo fmt --check
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo check --all-targets
cargo clippy --lib --tests
cargo test --lib --no-fail-fast -- --test-threads=1
cargo diff --check  # nếu không có command này, dùng git diff --check
```

Kỳ vọng tối thiểu:

- 4 production integration tests pass.
- 16 `code_grep` unit tests pass.
- 2 `path_policy` unit tests pass.
- 103 lib tests pass nếu source không đổi.
- Không có warning mới trong `code_grep.rs`, `edit_overlay.rs`, `search.rs`, `path_policy.rs` hoặc `tests/code_grep.rs`.

Sau mọi code edit, dùng lại workflow bắt buộc:

```text
code_search -> code_read(path, symbol, expected_sha256) -> validate
```

Các symbol cần xác minh:

- `tests/code_grep.rs::production_grep_is_project_scoped`
- `tests/code_grep.rs::production_grep_rejects_missing_and_unsafe_scopes`
- `tests/code_grep.rs::production_grep_applies_overlay_states`
- `src/modules/tools/code_grep.rs::grep`
- `src/modules/files/search.rs::SearchIgnoreCache`

Nếu chỉ chỉnh docs/report thì không cần re-run code search cho production symbols, nhưng phải giữ nguyên checksum/source evidence đã được ghi nhận.

---

## 4. Quy trình đóng database acceptance gate

### 4.1. Quyền tối thiểu

Lỗi còn lại yêu cầu account test có quyền `LOCK TABLES` trên schema disposable. User/DBA phải cấp quyền giới hạn, ví dụ:

```sql
GRANT LOCK TABLES ON `forgerust_mcp_test_%`.*
TO 'forgerust'@'127.0.0.1';
FLUSH PRIVILEGES;
```

Quy tắc an toàn:

- Chỉ DBA/user database có thẩm quyền thực hiện grant.
- Không in password/token trong log hoặc report.
- Không cấp quyền trên schema production.
- Không mở rộng thành `GRANT ALL` chỉ để làm test pass.
- Nếu account/host thực tế khác, ghi lại category thay đổi nhưng không ghi credential.

### 4.2. Tạo và chạy schema disposable mới

Sau khi quyền đã được cấp:

1. Tạo schema có prefix test mới, do chính run sở hữu.
2. Chạy migration/setup từ harness hiện hành.
3. Không tái sử dụng schema của lần chạy lỗi.
4. Không truyền `FORGERUST_CONFIG_FILE` từ process cha nếu test cần kiểm tra user/HOME config.
5. Chạy full all-target regression serial (`--test-threads=1`) để giảm race giữa DB fixture, worker và daemon.
6. Ghi riêng exit code và log của từng target; không cộng các lần chạy lỗi thành một aggregate PASS.

Bắt buộc xác nhận trực tiếp:

- `mcp_http_limits::http_in_flight_limit_and_close` không còn lỗi `1044`.
- `code_read_daemon_process::two_clients_share_daemon_cache_and_restart` pass.
- Toàn bộ `worker_startup` pass mà không mở nhầm worker/project ngoài fixture.
- Test `graph_reconciliation::migration_up_down_and_atomic_retry` nếu vẫn `#[ignore]` phải được ghi là ignored, không gỡ attribute.
- Không còn daemon/worker process test sót lại sau cleanup.
- Chỉ drop schema/root/process do run hiện tại sở hữu.

### 4.3. Nếu gate vẫn fail

Giữ trạng thái `PARTIAL` và ghi chính xác:

- target/test name;
- database error category và schema test liên quan, không ghi credential;
- exit code;
- log path;
- đã cleanup những resource nào.

Không sửa code-grep để che lỗi hạ tầng và không tuyên bố Phase 1 COMPLETED.

---

## 5. Cập nhật `report.md`

Thêm section mới:

```text
## Revision 4 — 2026-12-09
```

Section phải phân biệt ba lớp evidence:

1. **Core/unit validation** — unit tests, format, check, clippy.
2. **Production integration validation** — `tests/code_grep.rs`, project isolation, FileService path và overlay.
3. **Full repository acceptance** — toàn bộ all-target regression và exit code.

Nếu full run đạt exit `0`:

- ghi số lượng pass/fail/ignored thực tế;
- ghi test `mcp_http_limits` đã pass;
- ghi `Acceptance toàn bộ repository: COMPLETED`;
- ghi rõ test `#[ignore]` có sẵn vẫn ignored;
- ghi log path và cleanup evidence.

Nếu chưa đạt:

- giữ `Acceptance toàn bộ repository: PARTIAL`;
- nêu nguyên nhân duy nhất còn lại nếu là database privilege;
- không thay đổi số liệu cũ thành số liệu của run mới nếu hai run khác nhau;
- không dùng targeted PASS để suy ra full repository PASS.

Không ghi schema password, token, absolute path nhạy cảm hoặc nội dung secret vào report.

---

## 6. Definition of Done — Revision 4

1. Targeted validation chạy lại và vẫn pass, không warning mới trong code-grep.
2. Production integration evidence của Revision 3 được giữ nguyên và không bị thay thế bởi unit-test-only evidence.
3. Nếu DBA cấp quyền: full all-target regression sạch đạt exit `0`, test HTTP lock table pass, resource cleanup hoàn tất.
4. Nếu DBA chưa cấp quyền hoặc full run còn fail: report giữ trạng thái `PARTIAL` với bằng chứng cụ thể.
5. Không sửa test để né lỗi, không cấp quyền ngoài phạm vi test, không tự động đánh dấu COMPLETED.
6. Không mở Phase 2/3/4 và không chạm `CodeCache`.

Sau khi đạt các điều kiện trên, Phase 1 có thể đóng và chuyển sang kế hoạch **Phase 2 — Full `rg` parity**; việc chuyển phase phải là task riêng, không thực hiện lẫn trong Revision 4.
