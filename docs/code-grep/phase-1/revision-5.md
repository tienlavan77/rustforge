# `code_grep` Phase 1 — Revision 5

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-1/report.md`, `revision-4.md`  
> Trạng thái: **PHASE 1 ACCEPTED — HTTP database gate và full repository acceptance COMPLETED**

---

## 1. Kết luận từ `report.md`

Revision 4 đã có một thay đổi quan trọng so với các revision trước:

```text
mcp_http_limits::http_in_flight_limit_and_close ... ok
```

Quyền `LOCK TABLES` đã được cấp đúng phạm vi test và test HTTP trước đây bị chặn đã pass. Hai failure trung gian trong aggregate Revision 4 đã được phân loại là nhiễu environment/harness; sau khi chạy harness đúng environment, aggregate sạch cuối cùng đạt:

```text
333 passed / 0 failed / 1 ignored
exit 0
```

Cụ thể:

1. `worker_startup::worker_uses_user_control_plane_fallback` pass trong aggregate cuối sau khi loại `FORGERUST_CONFIG_FILE` bị kế thừa ngoài ý muốn.
2. `worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify` pass trong aggregate cuối với fixture project/root UUID mới.

Vì aggregate cuối đã exit `0`, Phase 1 được nghiệm thu. Revision 5 không thay đổi `code_grep`; các xử lý chỉ giới hạn ở harness/environment và đã được xác nhận bằng full acceptance run.

---

## 2. Ranh giới bắt buộc

### Không làm

- Không sửa `code_grep`, FileService search boundary, overlay hoặc CodeCache để xử lý các failure worker không liên quan.
- Không sửa assertion để biến `stopped` thành `active`.
- Không bỏ test, thêm `#[ignore]`, tăng timeout tùy tiện hoặc retry mù để che race.
- Không sửa test watcher chỉ để bỏ kiểm tra checksum.
- Không drop schema/project/process không thuộc run hiện tại.
- Không cộng các test chạy riêng thành full aggregate PASS.

### Có thể làm trong Revision 5

- Phân tích harness/environment và thứ tự chạy test.
- Chạy lại từng failure trong environment đã kiểm soát.
- Thêm instrumentation/log tạm thời nếu cần, nhưng phải revert hoặc ghi rõ nếu giữ lại.
- Nếu xác định production/test harness bug, tạo patch tối thiểu có test regression và báo cáo evidence trước/sau.
- Chạy targeted code-grep validation để bảo đảm không có regression ngoài phạm vi.

---

## 3. Phân tích failure `worker_startup`

### 3.1. Contract cần giữ

Test `tests/worker_startup.rs::worker_uses_user_control_plane_fallback`:

- Tạo isolated fixture.
- Ghi `.home/.config/forgerust/.env` qua FileService.
- Gọi action `activate`.
- Đọc trạng thái worker.
- Yêu cầu `state == "active"` và có process ID.
- Sau đó request stop và cleanup.

Test này cố ý kiểm tra fallback tới user config thay vì inherited/project-local application URL. Không được làm mất ý nghĩa isolation bằng cách dùng config production hoặc process state cũ.

### 3.2. Tái hiện có kiểm soát

Chạy riêng tối thiểu các biến thể sau, lưu riêng log và exit code:

```text
cargo test --test worker_startup worker_uses_user_control_plane_fallback -- --nocapture --test-threads=1
env -u FORGERUST_CONFIG_FILE cargo test --test worker_startup worker_uses_user_control_plane_fallback -- --nocapture --test-threads=1
cargo test --test worker_startup -- --nocapture --test-threads=1
```

Ghi nhận cho mỗi lần:

- `FORGERUST_CONFIG_FILE` có tồn tại hay không;
- HOME/config path được test tạo;
- project ID, worker status, process ID;
- action exit status/stderr;
- schema disposable và cleanup result.

Nếu chỉ biến thể `env -u FORGERUST_CONFIG_FILE` pass, không sửa production worker ngay. Kiểm tra harness có leak biến environment từ parent process hay không; process environment là global nên test async/parallel có thể làm kết quả phụ thuộc order.

### 3.3. Kiểm tra trạng thái stale

Trước mỗi lần chạy:

- dùng project ID/slug UUID mới;
- xác nhận không còn worker process thuộc fixture cũ;
- không dùng lại root cũ;
- cleanup project row, root và process chỉ khi khớp cả project ID và PID;
- không gửi signal tới PID chỉ vì PID tồn tại.

Nếu action trả success nhưng DB state là `stopped`, thu thập status transition/log trước khi gọi `request_stop`; không hạ assertion. Phân biệt rõ:

```text
activation failed
activation succeeded then worker exited
status read raced with startup
wrong project/config selected
```

### 3.4. Điều kiện patch

Chỉ sửa harness/production khi có reproduction ổn định và root cause cụ thể. Patch phải:

- cô lập environment bằng guard/restore nếu test thay process environment;
- tránh đọc nhầm config inherited;
- giữ contract fallback user-control-plane;
- có test chạy cả khi env variable có và không có;
- không làm test phụ thuộc vào thứ tự target.

Nếu lỗi chỉ xảy ra trong aggregate do environment ngoài test, ghi rõ đó là harness/environment defect và sửa ở harness; vẫn phải chạy aggregate lại để xác nhận.

---

## 4. Phân tích failure `worker_watcher`

### 4.1. Contract cần giữ

Test `tests/worker_watcher.rs::live_worker_invalidates_tests_relation_after_endpoint_modify`:

1. Tạo project/root riêng và khởi chạy worker binary.
2. Ghi source `src/auth.rs` và test `tests/auth.rs`.
3. Chờ index/job/relation ban đầu ở trạng thái `resolved` với snapshot checksum test.
4. Sửa source bằng `FileService::write_file` với checksum cũ.
5. Chờ relation chuyển sang `stale`.
6. Dừng child worker và cleanup project/root.

Thông báo aggregate `Source checksum is unchanged` phải được coi là tín hiệu cần điều tra, không phải lý do để bỏ qua assertion.

### 4.2. Tái hiện và thu thập evidence

Chạy riêng với một project/root mới:

```text
cargo test --test worker_watcher live_worker_invalidates_tests_relation_after_endpoint_modify -- --nocapture --test-threads=1
```

Nếu pass riêng nhưng fail aggregate:

- so sánh database schema/config giữa hai lần chạy;
- kiểm tra worker binary/cwd/env;
- kiểm tra target chạy song song có dùng chung project ID, root hoặc test schema không;
- kiểm tra watcher nhận event của đúng path;
- kiểm tra `code_index_files.sha256` trước/sau write;
- kiểm tra `code_index_jobs` event/status;
- kiểm tra `code_index_tests.resolution_status` và `test_sha256_snapshot`.

Không coi timestamp/eventual consistency là đủ evidence; phải ghi checksum trước và sau. Đặc biệt xác nhận `FileService::write_file` nhận đúng `expected_checksum` cũ và trả checksum mới khác checksum source cũ.

### 4.3. Kiểm tra race và collision

Nếu failure chỉ xảy ra trong aggregate:

- bật `--test-threads=1` cho toàn bộ test binary và sau đó cho toàn bộ suite;
- chạy target watcher lặp lại nhiều lần với schema/root UUID mới;
- kiểm tra worker cũ có còn sống khi test mới bắt đầu;
- xác nhận cleanup không xóa/chạm project khác;
- kiểm tra mọi background worker/job queue của fixture đã dừng trước khi drop schema.

Nếu lỗi `Source checksum is unchanged` xuất hiện ngay cả khi chạy riêng ổn định, đó là regression cần sửa production code/index pipeline, không được gắn nhãn flake.

### 4.4. Điều kiện patch

Patch chỉ được chấp nhận khi:

- chứng minh source bytes trước/sau khác nhau;
- index checksum sau mutation phản ánh source mới;
- relation chuyển `resolved -> stale` đúng project/test/source IDs;
- test pass lặp lại trong isolation và aggregate;
- không bỏ qua hoặc nới lỏng checksum assertion.

---

## 5. Chạy validation code-grep trong mọi trường hợp

Trước và sau bất kỳ patch nào cho harness/worker:

```text
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo check --all-targets
cargo fmt --check
git diff --check
```

Sau code edit, refresh:

```text
code_search -> code_read -> validate
```

Không coi worker regression là bằng chứng code-grep hỏng; cũng không dùng code-grep targeted PASS để tuyên bố full repository PASS.

---

## 6. Full aggregate acceptance sau khi xử lý

Chỉ chạy full aggregate sau khi hai failure đã được tái hiện/phân loại:

1. Tạo schema disposable mới.
2. Giữ quyền `LOCK TABLES` giới hạn đã được cấp.
3. Unset `FORGERUST_CONFIG_FILE` khi harness yêu cầu kiểm tra user/HOME fallback.
4. Chạy serial `--test-threads=1`.
5. Ghi exit code và số pass/fail/ignored từ đúng một lần chạy sạch.
6. Kiểm tra HTTP lock-table test vẫn pass.
7. Kiểm tra worker daemon/process cleanup theo project ID + PID.
8. Drop schema/root chỉ thuộc run hiện tại.

Acceptance chỉ chuyển thành `COMPLETED` khi:

```text
full aggregate exit == 0
all non-ignored tests pass
mcp_http_limits lock-table test pass
worker_startup pass trong cùng aggregate
worker_watcher pass trong cùng aggregate
```

Nếu một trong hai worker test vẫn fail, report phải giữ `PARTIAL` dù chạy riêng pass.

---

## 7. Cập nhật `report.md`

Thêm section `Revision 5 — 2026-12-09` gồm:

- HTTP gate đã pass sau grant giới hạn;
- lệnh và environment dùng để tái hiện hai worker failures;
- evidence phân biệt standalone pass với aggregate failure;
- root cause nếu xác định được;
- patch files/test files nếu có thay đổi;
- targeted code-grep validation;
- full aggregate pass/fail, số liệu và exit code;
- cleanup/schema/process evidence.

Không ghi credential, token, raw secret, hoặc PID không thuộc fixture hiện tại.

Nếu chưa giải quyết được hai failure, ghi rõ:

```text
Production integration: PASS
HTTP database gate: PASS
Full repository acceptance: PARTIAL
Blocking failures: worker_startup + worker_watcher
```

---

## 8. Definition of Done — Revision 5

1. Không còn coi lỗi `LOCK TABLES` là blocker; test HTTP đã pass trong aggregate mới.
2. Hai worker failures được tái hiện, phân loại và có evidence đủ để xác định flake/harness hay production regression.
3. Không sửa assertion hoặc bỏ test để làm xanh giả.
4. Targeted code-grep tests vẫn pass.
5. Full aggregate cùng một run sạch đạt exit `0` mới được đánh dấu Phase 1 COMPLETED.
6. Nếu aggregate chưa đạt, report giữ `PARTIAL` với log/exit code chính xác.
7. Không mở Phase 2/3/4 và không chạm `CodeCache`.
