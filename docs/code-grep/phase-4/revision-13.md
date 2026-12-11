# `code_grep` Phase 4 — Revision 13: Hướng dẫn xác nhận Remote CI và đóng acceptance

> Ngày: 2026-12-11
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 12
> Trạng thái hiện tại: **LOCAL ACCEPTED — chờ Remote CI**

---

## 1. Tóm tắt trạng thái hiện tại

Revision 12 đã hoàn tất fresh owned-disposable acceptance trên MariaDB:

- schema mới được tạo, migrate và drop thành công;
- full `cargo test --all-targets --no-fail-fast -- --test-threads=1` đạt exit 0;
- các target regression và Phase 4 targeted suites đều pass;
- một test `ignored` vẫn được ghi riêng và không tính là pass;
- ordinary clippy exit 0;
- strict clippy vẫn là diagnostic failure repository-wide và không được gọi là PASS;
- chưa có GitHub Actions run cho source cuối vì worktree chưa commit/push.

Vì vậy trạng thái đúng là **LOCAL ACCEPTED — chờ Remote CI**, chưa phải `COMPLETED / ACCEPTED`.

---

## 2. P0 — Chuẩn bị commit và push có kiểm soát

Trước khi gửi code lên remote:

1. Kiểm tra worktree và xác định chính xác các file thuộc Phase 4.
2. Không đưa credential, password MariaDB, JWT secret, token, raw staged bytes, patch/diff nhạy cảm hoặc absolute secret path vào commit.
3. Kiểm tra migration mới có cả `up.sql` và `down.sql`, tên migration đúng thứ tự và không chứa dữ liệu môi trường local.
4. Chạy lại tối thiểu:

```text
cargo fmt --all --check
cargo check --all-targets
git diff --check
cargo clippy --lib --tests
```

5. Nếu source đã thay đổi sau fresh owned-disposable run, không dùng run cũ làm evidence cho commit mới; phải chạy lại các targeted/full gate bị ảnh hưởng.
6. Commit phải trỏ đúng source đã được kiểm thử. Ghi commit SHA sau commit và không trộn thay đổi ngoài scope nếu chúng chưa được validate.
7. Push đúng branch/remote đã dùng cho workflow; không claim remote evidence trước khi GitHub Actions tạo run cho đúng SHA.

Remote CI phải kiểm tra chính xác commit được push, không chỉ branch name hoặc một SHA baseline cũ.

---

## 3. P0 — Kiểm tra workflow và trigger

Trước hoặc ngay sau push, xác nhận workflow hiện hành trong `.github/workflows/`:

- workflow nào chạy format/check/clippy/test;
- branch hoặc event nào kích hoạt workflow (`push`, `pull_request`, manual dispatch);
- secret/variable nào cần có cho MariaDB, migration và subprocess tests;
- runner có service MariaDB hoặc container database tương thích không;
- có test nào yêu cầu `R6_ISOLATED_DATABASE_URL` hoặc secret riêng nên bị `ignored` nếu chưa được cấu hình;
- timeout, test-thread setting và cleanup behavior của workflow.

Không sửa workflow chỉ để bỏ qua test fail, xóa `#[ignore]`, hạ authentication, bỏ migration hoặc chuyển acceptance sang fixture giả. Nếu workflow thiếu database prerequisite, sửa CI setup minh bạch và rerun đúng commit; phải ghi rõ đó là CI infrastructure change.

Nếu workflow chỉ chạy Phase 3 search gate và không bao phủ Phase 4 edit/journal/worker suites, phải ghi `remote coverage incomplete`; local acceptance không tự động trở thành remote acceptance.

---

## 4. P0 — Chạy và thu thập Remote CI evidence

Sau push, theo dõi run của **đúng commit SHA** và ghi lại:

- repository/branch hoặc pull request;
- exact commit SHA;
- workflow name và run ID;
- run URL;
- start/end hoặc completion timestamp;
- runner/toolchain nếu workflow hiển thị;
- database setup/migration result nếu có;
- từng job/step: PASS, FAIL, SKIPPED hoặc CANCELLED;
- test passed / failed / ignored counts;
- artifact/log URL cần thiết để audit;
- cleanup result và mọi warning về leaked process/schema/artifact.

Chỉ ghi remote PASS khi run đã hoàn tất với conclusion `success` và các job bắt buộc đều pass. Một job pass riêng lẻ, workflow đang chạy, cancelled run, neutral result hoặc run của SHA khác không đủ làm evidence acceptance.

Không copy raw logs chứa secret, token, password, staged content hoặc absolute sensitive paths vào `report.md`; chỉ ghi metadata đã redacted và failure summary cần thiết.

---

## 5. P0 — Đối chiếu coverage Remote CI với Phase 4 gate

Remote CI phải được đối chiếu riêng với các gate local/owned-disposable đã pass:

### Bắt buộc xác nhận nếu workflow có coverage

- `cargo fmt --all --check`;
- `cargo check --all-targets`;
- `cargo clippy --lib --tests`;
- `workspace_transaction`;
- `code_grep`;
- `mcp_stdio`;
- `edit_workspace`;
- `worker_watcher`;
- `search_code`;
- `mcp_cli_tools_local_mutation`;
- `projects_api`;
- `search_api`;
- `search_benchmark`;
- full `cargo test --all-targets --no-fail-fast -- --test-threads=1` hoặc một matrix tương đương có coverage được chứng minh.

### Nếu remote workflow không chạy toàn bộ

Ghi rõ từng target là:

- `PASS — remote covered`;
- `PASS — local owned-disposable only`;
- `NOT PRESENT`;
- `SKIPPED/IGNORED`;
- `BLOCKED`;
- `FAIL`.

Không dùng một remote workflow PASS cho Phase 3 để suy ra Phase 4 remote PASS nếu workflow không chạy các target edit workspace, durable journal, receipt, worker/publication và lifecycle đã nêu trên.

Đặc biệt, test `graph_reconciliation::migration_up_down_and_atomic_retry` đang `ignored` khi thiếu `R6_ISOLATED_DATABASE_URL`; phải ghi đúng trạng thái remote và lý do, không tính là capability pass nếu CI cũng ignore test đó.

---

## 6. Xử lý các kết quả Remote CI

### 6.1. Remote PASS đầy đủ

Nếu đúng SHA có workflow bắt buộc hoàn tất thành công và coverage đầy đủ:

- cập nhật `report.md` bằng một revision mới;
- ghi exact run URL, run ID, SHA, conclusion và test counts;
- đối chiếu local owned-disposable với remote result;
- xác nhận không có failed/blocked required job;
- cập nhật trạng thái thành **COMPLETED / ACCEPTED** chỉ khi policy repository cho phép và mọi gate khác đã thỏa.

### 6.2. Remote FAIL

Nếu bất kỳ required job nào fail:

- giữ Phase 4 **PARTIAL**;
- ghi target/job/step fail, exit code hoặc failure summary và exact run URL;
- phân loại lỗi là source regression, fixture, environment, database/migration, toolchain hoặc CI configuration;
- không sửa test để che failure và không gọi local PASS là remote PASS;
- sau source/config fix, tạo commit mới và rerun CI trên đúng SHA mới.

### 6.3. Remote BLOCKED, CANCELLED hoặc thiếu prerequisite

Nếu run bị cancelled, timeout, queue timeout, database unavailable, permission denied, missing secret hoặc workflow không được trigger:

- ghi **BLOCKED / NOT VERIFIED**;
- nêu prerequisite còn thiếu và bước sửa cần thiết;
- không chuyển Phase 4 sang completed;
- rerun hoặc tạo workflow/config commit minh bạch sau khi prerequisite được đáp ứng.

### 6.4. Không có remote workflow phù hợp

Nếu repository hiện không có workflow bao phủ Phase 4:

- giữ **LOCAL ACCEPTED — chờ Remote CI** nếu owned-disposable local gate vẫn còn hợp lệ;
- ghi `remote coverage unavailable/incomplete` thay vì dựng claim PASS;
- chỉ mở rộng workflow khi có yêu cầu và review phù hợp, không thay đổi production guard để đáp ứng CI.

---

## 7. Quy tắc cập nhật `report.md`

Sau khi có remote result, append một revision mới vào `docs/code-grep/phase-4/report.md`, không sửa lịch sử Revision 12. Revision remote phải có:

```text
Status: <LOCAL ACCEPTED — chờ Remote CI | COMPLETED / ACCEPTED | PARTIAL | BLOCKED>
Commit SHA: <exact SHA>
Workflow: <name>
Run: <ID and URL>
Conclusion: <success/failure/cancelled/...>
Required jobs: <pass/fail/skipped>
Coverage: <targets and commands actually run>
Ignored: <test names and reasons>
Cleanup: <schema/process/artifact result>
Remote limitations: <if any>
```

Tách riêng các nguồn evidence:

- historical baseline CI;
- local targeted run;
- fresh owned-disposable MariaDB run;
- remote CI run cho exact SHA;
- blocked/not-present coverage.

Không ghi `remote PASS` nếu chỉ có link tới baseline SHA hoặc run trước khi Revision 11/12 source changes được commit.

---

## 8. Definition of Done cho Remote CI

Remote CI closure chỉ đạt khi tất cả điều kiện sau được chứng minh:

1. Có commit SHA exact chứa source đã được fresh owned-disposable validation.
2. Có GitHub Actions run hoàn tất cho đúng SHA.
3. Required workflow jobs kết thúc `success`.
4. Coverage bao gồm các Phase 4 target bắt buộc, hoặc report ghi rõ phần nào chỉ được xác nhận local và policy chấp thuận điều đó.
5. Không có required test fail; ignored/skipped được liệt kê riêng và không tính là pass.
6. Database/migration/subprocess cleanup không báo leak hoặc failure chưa phân loại.
7. Strict clippy result được ghi đúng policy; không có broad suppression hoặc test removal để làm xanh.
8. Remote logs/evidence đã được redacted trước khi đưa vào report.
9. Report ghi exact run URL, run ID, SHA, conclusion và giới hạn coverage.

Cho tới khi remote evidence đúng SHA và đúng coverage được xác nhận, giữ trạng thái **LOCAL ACCEPTED — chờ Remote CI**; nếu remote fail hoặc blocked, chuyển về **PARTIAL** hoặc **BLOCKED** tương ứng.
