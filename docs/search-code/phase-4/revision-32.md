# Giai đoạn 4 — Revision 32
## Hướng dẫn code tiếp sau báo cáo Revision 31

> Ngày: 2026-12-03
>
> Phạm vi: **chốt release evidence cho Phase 4 theo verified in-process/domain scope**. R31 đã PASS toàn bộ regression chính và error propagation; R32 tập trung commit/push đúng scope, xác nhận remote CI exact SHA và ghi release boundary cuối. Không mở thêm feature.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R31

### Đã PASS

```text
R29 in-process tests-relation mutation matrix
domain current/stale/delete guards
CLI/HTTP relation=tests parity
auth/project scope parity
happy-path idempotency
lock-contention retry
error propagation không complete job giả
serial deterministic local validation
```

Validation R31:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets tuần tự: PASS
phase3 validation: PASS
```

### Giới hạn đã chốt

```text
failure-injection rollback atomicity: PARTIAL/BLOCKED — chưa có convention
subprocess watcher relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
rename graph publication: DEFERRED
```

`ignored` duy nhất là subprocess relation test đã được phân loại ngoài release scope; không chuyển thành PASS.

## 2. Gap duy nhất cần đóng trong R32

R31 ghi rõ:

```text
Remote CI exact SHA: chưa xác nhận vì chưa commit/push R31
```

R32 phải hoàn tất release evidence:

```text
working tree scope audit
 -> local validation trên commit cuối
 -> commit riêng R32/R31 release scope
 -> push branch riêng
 -> remote workflow chạy đúng headSha
 -> verify job/conclusion/log gates
 -> revision-32-rp.md
```

Không claim remote CI PASS từ local output.

## 3. Scope audit trước commit

Kiểm tra diff và loại mọi thay đổi ngoài release scope:

### Được phép trong R32

```text
release documentation/reports
validation/CI metadata nếu thực sự cần
error propagation regression đã có
R29/R30/R31 test changes cần thiết cho verified scope
```

### Không được thêm

```text
MCP code/dependency/test
subprocess watcher workaround giả
failure-injection hook speculative
rename implementation không có requirement
search guard nới lỏng
secret/credential diagnostics
```

Đối chiếu các file có thay đổi:

```text
src/modules/code_index/*
src/modules/tools/code_search.rs
src/worker/*
tests/worker_watcher.rs
tests/search_code.rs
tests/search_api.rs
docs/search-code/phase-4/*
```

Nếu working tree chứa migration/R12–R17 changes chưa được commit chung, phải ghi rõ commit scope hoặc tách commit; không xóa thay đổi người dùng.

## 4. Local release validation

Chạy trên đúng working tree sẽ commit:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Ghi chính xác:

```text
pass/fail/ignored count
ignored subprocess test và lý do
MariaDB readiness
validation script conclusion
```

Không gọi ignored test là PASS capability.

## 5. Commit và branch policy

Không push trực tiếp `main`. Dùng branch riêng đã được user ủy quyền cho workflow này.

Trước commit:

```bash
git status --short
git diff --check
git diff --stat
```

Commit message phải kết thúc bằng:

```text
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

Commit body phải nêu rõ release scope:

```text
in-process/domain search and tests-relation lifecycle
CLI/HTTP parity
retry/error propagation
subprocess/rename/failure-injection limitations
```

Không đưa token, URL credential hoặc secret vào commit/report.

## 6. Remote CI exact-SHA verification

Sau push branch riêng:

```text
lấy commit SHA vừa push
xác nhận workflow run headSha == SHA đó
kiểm tra run conclusion
kiểm tra job validation
kiểm tra MariaDB service/readiness
kiểm tra fmt/check/test/phase3 gates
```

Remote evidence hợp lệ phải có:

```text
commit SHA
run ID/URL
job ID/URL
conclusion success
workflow event/ref
```

Nếu workflow chưa chạy hoặc `headSha` khác:

```text
remote CI: NOT VERIFIED
không claim release PASS remote
```

Nếu GitHub token/manual dispatch bị hạn chế, dùng push-triggered workflow theo branch riêng; không ghi token vào report.

## 7. Release boundary phải ghi rõ

R32 report không được nói chung chung `Phase 4 PASS`. Phải dùng wording:

```text
Verified in-process/domain release scope: PASS nếu local + remote CI đúng SHA
Phase 4 broader overall: PARTIAL
```

Bảng boundary:

| Capability | Final status |
|---|---|
| In-process tests relation lifecycle | PASS |
| Current/stale/delete semantics | PASS |
| CLI/HTTP parity | PASS |
| Auth/project isolation | PASS |
| Happy-path idempotency | PASS |
| Lock-contention retry | PASS |
| Error propagation | PASS |
| Failure-injection rollback | PARTIAL/BLOCKED |
| Subprocess watcher relation | BLOCKED/out of current scope |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |
| Remote CI | PASS only with exact SHA evidence |

## 8. Không mở lại các gap đã chốt

R32 không làm:

```text
bỏ #[ignore] subprocess test
claim subprocess từ in-process result
thêm fault injection không có convention
mở rename graph publication
lặp lại R29 mutation matrix nếu không có regression
nới stale/current/publication guard
thêm MCP
```

Nếu remote CI phát hiện regression thật:

```text
sửa đúng regression
chạy lại local
push commit mới
xác nhận exact SHA mới
```

Nếu không có regression, không tạo code speculative.

## 9. Acceptance R32

### Release PASS theo verified scope

```text
R31 local regression vẫn PASS
R29/R30 capability matrix không regress
remote CI exact headSha PASS
MariaDB readiness PASS
ignored subprocess test được ghi rõ ngoài scope
failure-injection limitation được ghi rõ
subprocess/rename boundary không bị claim vượt evidence
```

### Release PARTIAL

```text
local verified scope PASS
remote CI chưa chạy hoặc headSha chưa xác nhận
```

Khi đó không ghi release remote PASS; chỉ ghi local release candidate.

### BLOCKED

```text
local regression failure
CLI/HTTP parity regression
project scope/auth leak
stale/deleted relation current
retry/error propagation regression
remote CI fail exact SHA
secret xuất hiện trong diagnostics
MCP bị trộn vào R32
```

## 10. Deliverable `revision-32-rp.md`

Report phải ghi:

```text
R31 local evidence
scope audit/result
commit SHA
remote run ID/URL
remote job ID/URL
headSha match
MariaDB/readiness gates
ignored tests
final acceptance matrix
broader Phase 4 limitations
```

Không ghi:

```text
DATABASE_URL
GitHub token
JWT/password
credential URI
full source content
```

## 11. Thứ tự thực hiện R32

```text
1. Audit working tree và diff scope.
2. Chạy local release validation tuần tự.
3. Kiểm tra ignored test không bị tính PASS.
4. Commit release scope với attribution.
5. Push branch riêng, không push main.
6. Xác nhận remote workflow đúng exact headSha.
7. Đọc conclusion/job gates và ghi evidence.
8. Nếu CI fail, sửa regression và lặp validation.
9. Viết revision-32-rp.md với release boundary chính xác.
10. Chốt verified scope PASS hoặc local-only PARTIAL.
```

## 12. Kết luận

R31 đã đóng phần code/test chính. R32 không tiếp tục mở rộng capability; nó biến kết quả thành release evidence có thể kiểm chứng:

```text
local deterministic validation
 -> commit scope
 -> remote CI exact SHA
 -> explicit release boundary
```

Kết quả cao nhất hợp lệ là:

```text
Verified in-process/domain scope: PASS
Phase 4 broader overall: PARTIAL
```

trừ khi có evidence mới cho subprocess, failure-injection rollback và rename publication. Không claim vượt quá evidence, không để remote CI chưa xác nhận thành PASS, và không mở MCP.
