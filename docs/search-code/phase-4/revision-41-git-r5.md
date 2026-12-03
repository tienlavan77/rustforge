# Revision 41 Git — R5
## Hướng dẫn kiểm tra và nghiệm thu sau R4

> Ngày: 2026-12-03
>
> Phạm vi: xác minh kết quả implementation/test của R4, đặc biệt deterministic database-upsert fault injection.

## 1. Trạng thái đầu vào

Không tìm thấy báo cáo:

```text
docs/search-code/phase-4/revision-41-git-r5-rp.md
```

Vì vậy chưa thể đọc report R5 để kết luận implementation đã được nghiệm thu hay chưa. Theo evidence hiện có từ R3, trạng thái gần nhất vẫn là:

```text
database-upsert deterministic fault injection: PARTIAL / not implemented
Git metadata integrity R3: PARTIAL
```

Không được suy ra R4/R5 PASS chỉ từ việc có file code hoặc code compile. Codex cần thực hiện và ghi report R5 sau khi chạy đúng các test dưới đây.

## 2. Mục tiêu R5

R5 phải xác minh end-to-end behavior:

```text
production GitService install path
-> Git init/remote operation thành công
-> metadata upsert bị fault-inject có chủ ý
-> trả GitError::Persistence hoặc typed equivalent
-> không trả success giả
-> không xóa .git hoặc remote
-> không ghi metadata success
-> không lộ secret
```

R5 là revision kiểm tra/nghiệm thu, không mở thêm capability Git mới.

## 3. Audit trước khi test

Đọc các file implementation thực tế:

```text
src/cli/commands/git.rs
src/modules/git/service.rs
src/modules/git/repository.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/mod.rs
tests/git_service.rs
tests/git_metadata.rs
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Nếu R4 đã thêm file riêng, đọc thêm:

```text
tests/git_persistence_failure.rs
```

Kiểm tra seam:

```text
production mặc định vẫn dùng SQLx repository thật;
fault injector chỉ được truyền từ test;
không có global mutable flag;
không có environment flag làm thay đổi production behavior;
GitService thật vẫn được gọi;
project_id vẫn được truyền qua mọi persistence call.
```

## 4. Test nghiệm thu bắt buộc

### 4.1 Database-upsert failure

Test phải tạo project temporary theo fixture convention và gọi production service path:

```text
1. tạo project đã đăng ký;
2. xác minh canonical root;
3. bảo đảm root chưa có .git;
4. inject metadata store trả lỗi tại upsert_for_project;
5. gọi git install với confirmation hợp lệ;
6. để git init chạy thật;
7. xác minh Git verification đã thành công;
8. để metadata upsert thất bại;
9. assert kết quả là typed persistence error;
10. assert CLI/service không trả success;
11. assert .git vẫn tồn tại;
12. assert git rev-parse --show-toplevel đúng canonical root;
13. assert không có integration row success;
14. assert project khác không bị thay đổi;
15. cleanup theo project-scoped fixture convention.
```

Không dùng direct SQL để giả lập thành công của `git init` hoặc bỏ qua GitService.

### 4.2 Nếu test có remote

Chỉ dùng local temporary bare repository hoặc remote fixture không cần network:

```text
không gọi GitHub;
không yêu cầu HTTPS credential;
không đọc SSH private key;
không push/fetch;
```

Nếu không cần remote để chứng minh failure path, ưu tiên test `git init` không remote để giảm side effect.

### 4.3 Assertions

#### Error

```text
result.is_err() == true;
variant là Persistence hoặc typed equivalent;
context có project_id, operation và stage;
stderr/output bounded và redacted;
```

#### Filesystem

```text
.git không bị xóa;
.git nằm trong canonical project root;
rev-parse trả đúng root;
không mutate parent/sibling path;
```

#### Database

```text
không có row initialized success sau injected failure;
không có remote metadata success nếu upsert fail;
không tạo duplicate row;
project khác không bị thay đổi;
```

#### Security

```text
không password/token/PAT/OAuth/refresh token/private key;
không raw subprocess environment;
không credential URL;
không source content nhạy cảm trong output/error.
```

Tên đúng của state là:

```text
partial filesystem/database divergence reported
```

Không gọi đây là rollback tự động.

## 5. Kiểm tra R1–R4 regression

Phải giữ và chạy lại:

```text
git init thật;
dry-run không mutate;
confirmation bắt buộc;
second install idempotent;
.git worktree pointer không overwrite;
.git symlink bị reject;
remote name conflict không overwrite;
unsafe/credential URL bị reject;
project-scoped metadata;
foreign-key cascade;
legacy URL reconciliation;
project isolation;
secret schema/output guard.
```

Nếu R4 chưa có fault-injection test, không đánh dấu regression suite là PASS đầy đủ; ghi rõ `NOT IMPLEMENTED` hoặc `BLOCKED`.

## 6. Validation commands

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu có test riêng:

```bash
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
```

Report phải phân biệt:

```text
passed
failed
ignored
blocked
pre-existing warnings
local full validation
remote CI exact SHA hoặc NOT RUN
```

Ignored test không được tính là PASS. Targeted test không được gọi là full workspace PASS. Chưa có exact SHA/run thì ghi `remote CI: NOT RUN`.

## 7. Acceptance decision

### PASS

Chỉ ghi:

```text
Git metadata fault injection: PASS local
Git metadata integrity R5: PASS local
```

khi đã chứng minh toàn bộ:

```text
fault injection xảy ra sau filesystem success;
typed Persistence error được trả;
không success giả;
.git/remote không bị xóa hoặc overwrite;
metadata success không được ghi;
project isolation và redaction PASS;
R1–R4 regression PASS;
validation report đầy đủ.
```

### PARTIAL

Dùng khi:

```text
seam đã code nhưng test chưa chạy;
hoặc test fault path pass nhưng còn thiếu full validation;
hoặc còn failure-path chưa có evidence.
```

### BLOCKED

Dùng khi:

```text
database environment không khởi động được;
test fixture không thể tạo;
hoặc fault-injection seam không thể exercise production path.
```

Không đổi `BLOCKED`/`PARTIAL` thành PASS dựa trên compile-only evidence.

## 8. Deliverable

Sau khi thực sự chạy test, tạo report:

```text
docs/search-code/phase-4/revision-41-git-r5-rp.md
```

Report phải ghi:

```text
files changed
fault-injection design
exact test commands
filesystem evidence
database evidence
error/redaction evidence
R1–R4 regression results
passed/failed/ignored/blocked
local validation
remote CI exact SHA hoặc NOT RUN
known limitations
final status PASS/PARTIAL/BLOCKED
```

Không sửa ngược các report lịch sử. R5 phải ghi evidence của chính R5 và giữ nguyên distinction giữa local evidence, remote CI evidence và capability acceptance.
