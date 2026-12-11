# `code_grep` Phase 4 — Revision 12: Xác nhận owned-disposable acceptance và chốt evidence cuối

> Ngày: 2026-12-11
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 11, `revision-11.md`, `revision-10.md`
> Trạng thái trước revision: **PARTIAL — bốn target regression đã pass và full local all-target đã exit 0; owned-disposable-schema evidence, strict clippy policy và remote CI cho source cuối vẫn chưa hoàn tất**

---

## 1. Tóm tắt report hiện tại

### Đã đạt sau Revision 11

Revision 11 đã sửa đúng bốn target fail được phát hiện ở full regression Revision 10:

- `mcp_cli_tools_local_mutation`: expectation đã theo catalog builtin 15 tool hiện tại, đồng thời giữ global denial, project binding, HTTP hiding và caller override rejection.
- `projects_api`: child `forgerust-server` nhận đúng biến môi trường JWT prefixed, nên lifecycle authentication dùng cùng secret/issuer/audience với test signer.
- `search_api`: fixture tạo và dọn project root qua `FileService`, không bypass `workspace_read_guard`.
- `search_benchmark`: fixture dùng absolute project-owned root, tạo/dọn qua `FileService`, và exercise được successful search samples cùng production imports relation.

Evidence Revision 11:

- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `git diff --check`: **PASS**.
- `cargo clippy --lib --tests`: **exit 0**, chỉ còn repository warnings theo policy thường.
- Regression targets: `mcp_cli_tools_local_mutation` **13 passed**, `projects_api` **5 passed**, `search_api` **5 passed**, `search_benchmark` **1 passed**; **0 failed**.
- Full local `cargo test --all-targets --no-fail-fast -- --test-threads=1`: **exit 0**; có một test được ghi nhận là `ignored`, không tính là pass.
- `code_search` sau edit đã xác nhận refreshed symbols cho các fixture và `start_server` đã thay đổi.

### Vì sao Phase 4 vẫn PARTIAL

Revision 11 tự ghi rõ full all-target run chưa được thực hiện trong một **owned disposable MariaDB schema mới được tạo và ghi nhận trong cùng evidence**. Vì vậy local exit 0 là evidence tốt nhưng chưa thay thế acceptance gate của Phase 4.

Các gap còn lại:

1. Chạy lại full serial all-target trên owned disposable schema mới, ghi rõ schema creation/migration/drop và fixture cleanup.
2. Xác nhận đầy đủ pass/failed/ignored counts dưới schema đó; ignored test phải tách riêng, không tính là capability pass.
3. Phân loại ba Phase 4 clippy diagnostics và quyết định policy cuối; ordinary clippy đã exit 0 nhưng strict `-D warnings` vẫn noisy toàn repo.
4. Re-check production boundaries và source/report consistency sau các fixture/auth changes; không hạ auth, root confinement, workspace journal hoặc publication guard.
5. Remote CI chỉ được cập nhật sau commit/push và phải ghi exact SHA/run; hiện chưa có remote evidence cho worktree này.

Revision 12 chỉ là acceptance-closure và evidence revision. Không mở thêm tính năng edit/search, không thay đổi semantics để làm test xanh, không mở rộng `code_read` thành range/file reading và không coi local full PASS là owned-disposable PASS.

---

## 2. P0 — Fresh owned-disposable full regression

### 2.1. Chuẩn bị schema và process isolation

- Dừng mọi Cargo build/test cạnh tranh trước khi chạy.
- Dùng một MariaDB schema disposable mới, do harness sở hữu; không reuse schema đã có queue jobs, receipts, journals, publication rows hoặc index state từ các run trước.
- Áp dụng migrations bằng production/harness path hiện hành; ghi schema identity đã redacted phù hợp, thời điểm tạo, migration result và cleanup result.
- Giữ toàn bộ root/fixture project trong boundary mà `FileService` chấp nhận. Không tạo project root bằng direct `mkdir`, không dọn bằng direct filesystem để che leak.
- Không ghi credential, JWT secret, raw staged bytes, patch/diff, absolute secret path hoặc nội dung source vào report/log.
- Nếu target không tồn tại trong worktree hoặc không thể chạy do môi trường, ghi `not present`/`BLOCKED` chính xác; không thay bằng target khác rồi claim đã pass.

### 2.2. Chạy validation theo thứ tự

Sau khi artifacts đã build ổn định, chạy tuần tự:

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

Báo riêng mỗi command:

- exact command và exit code;
- passed / failed / ignored counts;
- local in-process, subprocess/server, worker và MariaDB evidence;
- schema setup, migration, root fixture creation, teardown và schema drop;
- process cleanup, journal/receipt cleanup và mọi target `not present`/`BLOCKED`.

Nếu full run bị timeout, interrupted, MariaDB unavailable hoặc Cargo contention, ghi `NOT VERIFIED/BLOCKED`; không suy ra exit 0 từ targeted PASS hay từ local run trước đó.

### 2.3. Tiêu chí pass

Fresh owned-disposable acceptance chỉ đạt khi:

- bốn target đã fail ở Revision 10 tiếp tục pass;
- toàn bộ targeted Phase 4 suites pass sau source cuối;
- full `cargo test --all-targets --no-fail-fast -- --test-threads=1` exit 0;
- không có failed test; ignored test được liệt kê riêng;
- schema và fixture roots được cleanup qua boundary đúng; không còn journal/receipt test artifact ngoài scope.

---

## 3. P0 — Re-check bốn regression fixes, không làm yếu boundary

### 3.1. MCP catalog và isolation

- Xác nhận catalog 15 tool hiện tại là contract chủ định: 6 tool nền/skills cộng 9 edit tools project-bound.
- Giữ các assertion rằng edit tools không xuất hiện trong global/unbound session hoặc HTTP projection nếu đó là policy hiện hành.
- Giữ caller-supplied `project_id`, root, workspace ID và transaction ID bị từ chối.
- Giữ bootstrap replay idempotency và project isolation; không chỉ sửa mảng tên/count để làm test pass.
- Nếu registry contract đã thay đổi lần nữa, sửa source/test theo một catalog contract duy nhất và ghi lý do, không thêm special case riêng cho test.

### 3.2. Search API và benchmark fixtures

- Giữ `code_search::search -> workspace_read_guard` và fail-closed semantics cho missing root, active journal, publishing state hoặc recovery-required state.
- Fixture phải gọi production `FileService::create_project_root` trước search và `remove_project_root` sau test.
- Search API vẫn phải kiểm tra authentication, bounded request, project isolation và shared domain response; không thêm SQL riêng cho HTTP adapter.
- Benchmark phải tiếp tục có successful samples cho exact, Vietnamese, path, language, empty và related queries; related result phải đến từ production parser/index/worker path thay vì direct relation insertion.
- Không dùng sleep đơn độc để biến queue/index/publication thành evidence; dùng trạng thái/version/checksum thực nếu fixture cần polling.

### 3.3. Project lifecycle authentication

- Giữ JWT validation đầy đủ: signature, issuer, audience, expiry và trusted user/project authorization.
- Child server và test signer phải dùng cùng source cấu hình được kiểm chứng; không bypass middleware, hardcode token acceptance hoặc hạ status code expectation.
- Kiểm tra subprocess cleanup và project/worker isolation sau lifecycle tests.
- Log chỉ được ghi metadata cần thiết đã redacted; không ghi JWT, secret, absolute root hoặc response content nhạy cảm.

---

## 4. P1 — Clippy policy và source hygiene

### 4.1. Ordinary policy

- `cargo clippy --lib --tests` phải tiếp tục exit 0.
- Ghi rõ warning nào là pre-existing và warning nào thuộc file Phase 4 đã sửa/thêm.
- Không dùng `#[allow]` rộng để che lint mới, không xóa test và không đổi semantics chỉ để giảm warning.

### 4.2. Strict diagnostic review

Chạy thêm:

```text
cargo clippy --lib --tests -- -D warnings
```

Phân loại exact diagnostics:

1. `FileService` conditional lint.
2. `EditWorkspace` excessive-argument lint.
3. `edit_patch` complex-type lint.
4. Diagnostics pre-existing ngoài Phase 4 hoặc ngoài target acceptance.

Nếu repository policy yêu cầu strict exit 0, sửa ba lint Phase 4 theo hướng nhỏ nhất, có bilingual documentation phù hợp, rồi rerun format/check/affected tests. Nếu policy chỉ yêu cầu ordinary clippy, ghi strict command là diagnostic fail với số lượng và phạm vi chính xác; không gọi nó là PASS.

Sau mọi source edit, bắt buộc dùng lại `code_search -> code_read` với checksum mới cho symbol/file bị sửa. Nếu index stale, ghi nhận và chờ refresh trước khi dùng làm evidence.

---

## 5. P1 — Audit production publication và recovery evidence

Trước khi chuyển trạng thái Phase 4, đối chiếu lại rằng source và tests vẫn giữ chuỗi:

```text
staged overlay
  -> durable FileService commit
  -> CodeCache invalidation
  -> durable receipt/queue obligation
  -> worker claim
  -> current FileService read/checksum validation
  -> index transaction commit
  -> reconciliation/graph publication
  -> code_search visibility
  -> per-path acknowledgement
  -> terminal journal cleanup
```

Bắt buộc không biến các mốc sau thành một assertion duy nhất:

- queue row không phải worker publication;
- file/index row không phải graph publication;
- worker completion không phải search visibility;
- queue completion không phải acknowledgement nếu current checksum/publication chưa đạt contract.

Tiếp tục giữ các guard đã được nghiệm thu ở Revision 8–11:

- stale worker revision không ghi đè revision mới;
- delete loại bỏ disk file, indexed symbol và stale relation sau publication;
- journal `Prepared`/`Publishing`/`RecoveryRequired` không bị cleanup xóa;
- external checksum/inode conflict fail closed;
- journal artifacts không đi vào `code_grep`, `code_read`, watcher hoặc worker source traversal;
- CodeCache không được dùng làm channel cho staged `code_grep` và không được đọc staged bytes từ committed index.

Nếu production publication target nào không có evidence trực tiếp trong repository, ghi `not present` hoặc `PARTIAL`; không thay bằng unit fixture hoặc direct SQL insert.

---

## 6. Báo cáo và trạng thái acceptance

Append vào `docs/code-grep/phase-4/report.md` sau khi fresh run hoàn tất, tách rõ:

- source changes thật của Revision 12;
- final targeted evidence;
- fresh owned-disposable all-target evidence;
- clippy ordinary và strict policy result;
- ignored tests;
- cleanup/schema/process evidence;
- local versus remote CI evidence;
- blocked/not-present scope.

Không ghi `COMPLETED` chỉ vì full local command đã exit 0. Có thể ghi:

- **LOCAL ACCEPTED — chờ Remote CI** nếu fresh owned-disposable run đạt toàn bộ gate nhưng chưa có remote run;
- **COMPLETED / ACCEPTED** chỉ khi repository policy và remote CI requirement đều thỏa;
- **PARTIAL** nếu owned-disposable run chưa được chứng minh, strict policy chưa được giải quyết theo policy, hoặc còn target failed/blocked.

### Definition of Done Revision 12

Phase 4 chỉ được đóng khi có evidence sau source cuối cho tất cả mục sau:

1. Fresh owned disposable MariaDB schema được tạo, migrate, sử dụng và drop thành công.
2. Bốn regression target của Revision 10 pass.
3. Toàn bộ Phase 4 targeted suites pass.
4. Full serial all-target command exit 0; failed count bằng 0; ignored count được tách riêng.
5. Ordinary clippy exit 0; strict result được xử lý đúng repository policy và ba lint Phase 4 không bị che bằng suppress rộng.
6. Search fixtures dùng FileService root lifecycle; auth lifecycle không bypass JWT; MCP catalog/isolation assertions còn nguyên.
7. Queue/worker/index/publication/acknowledgement và journal cleanup không bị mô tả sai mốc hoặc dùng evidence cũ.
8. Report ghi exact commands, exit codes, schema/process cleanup và phân biệt local, owned-disposable, historical và remote evidence.
9. Remote CI có exact SHA/run sau commit/push, hoặc trạng thái `LOCAL ACCEPTED — chờ Remote CI` được ghi rõ nếu remote là gate bên ngoài worktree.

Cho tới khi các mục trên được chứng minh, giữ Phase 4 **PARTIAL**.
