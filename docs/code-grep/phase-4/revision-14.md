# `code_grep` Phase 4 — Revision 14: Hướng dẫn thực thi Remote CI sau audit

> Ngày: 2026-12-11
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 13, `.github/workflows/phase3-search.yml`
> Trạng thái hiện tại: **LOCAL ACCEPTED — chờ Remote CI; remote coverage chưa đủ để đóng Phase 4**

---

## 1. Kết luận từ report hiện tại

Revision 12 đã có fresh owned-disposable MariaDB acceptance và full local all-target exit 0. Revision 13 đã audit workflow hiện tại:

- workflow hiện hành là `.github/workflows/phase3-search.yml`;
- workflow có MariaDB service và chạy `scripts/validate-search-phase3.sh`;
- script có format, check và all-target validation;
- workflow chưa chạy explicit ordinary clippy;
- workflow chưa ép `--test-threads=1`;
- workflow dùng một service database cố định, chưa tạo schema disposable riêng có identity/cleanup evidence;
- workflow chưa sinh báo cáo Phase 4 riêng cho journal/receipt cleanup, ignored tests, per-target counts và subprocess cleanup;
- chưa có run cho exact SHA chứa source Revision 12/13.

Vì vậy không được dùng historical Phase 3 run hoặc một workflow PASS không đủ coverage để ghi `COMPLETED / ACCEPTED` cho Phase 4.

---

## 2. P0 — Tạo remote evidence cho đúng source SHA

Trước khi đánh giá remote acceptance:

1. Xác định commit chứa đúng source đã được fresh owned-disposable validation.
2. Chạy lại tối thiểu format/check/diff-check/ordinary clippy nếu source thay đổi sau Revision 12.
3. Commit và push branch hoặc mở pull request theo workflow trigger hiện hành.
4. Ghi exact commit SHA sau push; không dùng branch name hoặc baseline SHA để thay thế.
5. Xác nhận workflow được trigger bởi đúng path thay đổi. Nếu chỉ push tài liệu không nằm trong `paths`, workflow có thể không chạy; không coi việc không có run là PASS.
6. Theo dõi run đến trạng thái terminal (`success`, `failure`, `cancelled`, `timed_out` hoặc tương đương) trước khi kết luận.

Không commit credential, password database, JWT secret, token, raw staged content, patch/diff nhạy cảm hoặc absolute secret path.

---

## 3. P0 — Bổ sung hoặc xác nhận workflow Phase 4

Workflow hiện tại mang tên Phase 3 và chưa đủ evidence cho Phase 4. Cần chọn một trong hai hướng minh bạch:

### Hướng A — Mở rộng workflow hiện tại

Chỉ thực hiện khi được chấp thuận scope CI:

- đổi tên/job description để phản ánh cả Phase 4;
- giữ MariaDB readiness và secret redaction;
- chạy `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check`, `cargo clippy --lib --tests`;
- chạy `workspace_transaction` và các target Phase 4 bắt buộc;
- chạy full serial all-target với `--test-threads=1`;
- tạo database/schema disposable riêng cho từng run hoặc ghi rõ cơ chế isolation/cleanup của runner;
- upload report đã redacted với passed/failed/ignored counts, command exit codes, schema cleanup và process cleanup.

### Hướng B — Thêm workflow Phase 4 riêng

Khuyến nghị khi không muốn thay đổi gate Phase 3 hiện tại:

- tạo workflow riêng, ví dụ `phase4-edit-workspace.yml`;
- trigger trên `push`/`pull_request` đúng các path `src`, `tests`, `migrations`, `Cargo.*` và workflow;
- dùng MariaDB service hoặc database provisioned riêng;
- đặt tên job phản ánh rõ `Phase 4 edit workspace and publication gate`;
- chạy các target dưới đây theo serial, không chạy Cargo build/test cạnh tranh;
- lưu redacted diagnostics chỉ khi failure.

Không sửa workflow bằng cách xóa test, bỏ `#[ignore]`, bypass JWT, bỏ migration, hạ assertion hoặc thay production path bằng fixture giả.

---

## 4. P0 — Coverage bắt buộc của Remote CI

Remote workflow được coi là đủ coverage khi chứng minh được các lệnh hoặc target tương đương sau:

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

Nếu CI chia matrix, report phải map từng target vào job cụ thể. Một `cargo test --all-targets` không tự chứng minh:

- schema/fixture root cleanup;
- worker subprocess cleanup;
- journal/receipt retention;
- ignored-test reason;
- per-target exit code;
- production publication evidence.

Các mục đó cần log/report hoặc artifact redacted riêng. Nếu workflow không thể cung cấp, ghi `remote coverage incomplete`, không gọi là remote Phase 4 acceptance đầy đủ.

---

## 5. P0 — Database, migration và cleanup trong CI

Remote job phải:

- chờ MariaDB readiness trước migration;
- chạy đúng migration production;
- dùng database identity riêng cho run hoặc isolation được chứng minh;
- không reuse queue/index/publication/journal state từ run khác;
- ghi migration success/failure và schema cleanup result;
- dọn project roots qua `FileService` teardown path nơi test yêu cầu;
- kiểm tra server/worker subprocess đã dừng;
- không để journal, receipt, temp root hoặc database artifact ngoài scope.

Nếu CI chỉ dùng database `forgerust_test` cố định trong một job duy nhất, ghi rõ đây là service-database isolation chứ chưa phải bằng chứng disposable-schema ownership như local Revision 12.

Failure ở migration, grants, URL encoding, MariaDB readiness hoặc cleanup phải được phân loại là CI infrastructure/environment failure, không ghi là code PASS.

---

## 6. P0 — Thu thập và redact remote evidence

Sau run đúng SHA, ghi vào `report.md`:

```text
Status: <COMPLETED / ACCEPTED | LOCAL ACCEPTED — chờ Remote CI | PARTIAL | BLOCKED>
Commit SHA: <exact SHA>
Workflow: <name>
Run ID / URL: <exact values>
Conclusion: <success/failure/cancelled/...>
Required jobs: <pass/fail/skipped>
Coverage: <commands and targets actually run>
Passed/failed/ignored: <counts by target>
Database/migration: <result>
Process/fixture/schema cleanup: <result>
Artifacts: <redacted URLs or unavailable>
Limitations: <remaining gaps>
```

Chỉ upload log đã redact. Không đưa vào report hoặc artifact:

- database URL/password;
- JWT secret/token;
- staged bytes, patch/diff hoặc source content không cần thiết;
- absolute secret paths;
- raw sensitive response body.

Một run đang queued/running, cancelled, timed out, neutral hoặc của SHA khác không phải remote PASS.

---

## 7. Quyết định acceptance theo kết quả remote

### Remote success đúng SHA và đủ coverage

- Append revision mới vào `report.md` với exact run URL/ID/SHA.
- Đối chiếu remote counts với owned-disposable Revision 12.
- Liệt kê ignored/skipped riêng.
- Xác nhận required jobs, migration và cleanup đều success.
- Chỉ khi mọi policy khác cũng thỏa mới chuyển sang `COMPLETED / ACCEPTED`.

### Remote success nhưng coverage thiếu

- Giữ **LOCAL ACCEPTED — chờ Remote CI** hoặc ghi rõ `remote coverage incomplete`.
- Không suy ra Phase 4 remote acceptance từ Phase 3 workflow PASS.
- Nêu chính xác target/journal/publication/cleanup evidence còn chỉ có local.

### Remote fail

- Chuyển về **PARTIAL**.
- Ghi exact job/step/target, SHA, run URL, exit code hoặc failure summary.
- Phân loại source regression, test fixture, database, toolchain hay workflow infrastructure.
- Sau sửa, commit/push SHA mới và chạy lại; không sửa report lịch sử thành PASS.

### Remote blocked hoặc không trigger

- Ghi **BLOCKED / NOT VERIFIED**.
- Nêu prerequisite thiếu: secret, grant, trigger path, runner, MariaDB, timeout hoặc workflow coverage.
- Không coi việc không có run là acceptance.

---

## 8. Definition of Done Remote CI

Phase 4 chỉ được chuyển từ **LOCAL ACCEPTED — chờ Remote CI** sang **COMPLETED / ACCEPTED** khi có evidence cho tất cả:

1. Exact SHA remote chứa source đã được owned-disposable validation.
2. GitHub Actions run đúng SHA hoàn tất với conclusion `success`.
3. Required jobs không fail, cancel hoặc skip ngoài policy đã phê duyệt.
4. Coverage gồm các Phase 4 regression targets, targeted suites và full serial all-target, hoặc report có mapping chứng minh tương đương.
5. Passed/failed/ignored counts được tách rõ.
6. MariaDB migration, fixture roots, worker/server process, schema và journal/receipt cleanup không có failure chưa phân loại.
7. Ordinary clippy exit 0; strict clippy được ghi đúng repository policy, không broad suppression.
8. Remote logs/artifacts đã redact.
9. `report.md` ghi exact SHA, workflow, run ID, URL, conclusion và mọi giới hạn coverage.

Cho tới khi các điều kiện trên được chứng minh, giữ trạng thái **LOCAL ACCEPTED — chờ Remote CI**.
