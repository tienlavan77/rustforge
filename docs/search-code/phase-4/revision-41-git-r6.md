# Revision 41 Git — R6
## Hướng dẫn kiểm tra và nghiệm thu sau R5

> Ngày: 2026-12-03
>
> Phạm vi: xác minh implementation và test evidence của R5 cho deterministic database-upsert fault injection.

## 1. Kết luận hiện tại

Không tìm thấy báo cáo:

```text
docs/search-code/phase-4/revision-41-git-r6-rp.md
```

Vì vậy chưa thể đọc report R6 để kết luận đã nghiệm thu. Đồng thời cũng chưa có `revision-41-git-r6-rp.md` để xác minh R5 đã được triển khai và kiểm thử.

Evidence gần nhất trong `revision-41-git-r3-rp.md` ghi rõ:

```text
database-upsert deterministic fault injection: PARTIAL / not implemented
Git metadata integrity R3: PARTIAL
```

Do thiếu report implementation R4/R5, không được suy ra fault-injection đã PASS từ việc code compile hoặc các test cũ PASS.

## 2. Mục tiêu R6

R6 là revision nghiệm thu evidence, không tự mở capability mới. Codex cần cung cấp report và test output chứng minh:

```text
production GitService/install path chạy thật;
metadata store fault-injection chỉ được dùng trong test;
Git init/remote operation thành công trước khi inject database failure;
upsert metadata thất bại deterministic;
trả GitError::Persistence hoặc typed equivalent;
không success giả;
.git và remote không bị xóa/overwrite;
không ghi metadata success;
project khác không bị ảnh hưởng;
output/error không lộ secret;
```

## 3. Trạng thái có thể nghiệm thu

### Có thể báo PASS local khi report chứng minh đầy đủ

```text
fault-injection test đã chạy và pass;
assertions filesystem/database/error/redaction đều pass;
R1–R3 regression pass;
full local validation pass hoặc đã ghi rõ các test ignored/blocked;
```

Khi đó chỉ ghi:

```text
Git metadata fault injection: PASS local
```

Không ghi remote-verified nếu chưa có CI exact SHA.

### Phải báo PARTIAL khi

```text
seam đã code nhưng chưa chạy test;
test chỉ chứng minh error mapping, chưa chứng minh filesystem success trước failure;
thiếu database assertion;
thiếu secret/redaction assertion;
thiếu regression hoặc full validation evidence.
```

### Phải báo BLOCKED khi

```text
database environment không khởi động được;
temporary project fixture không tạo được;
production path không thể nhận fault-injection store;
test bị bỏ qua/ignored thay vì thực sự chạy.
```

## 4. Audit bắt buộc trước nghiệm thu

Đọc các file implementation và report thực tế:

```text
docs/search-code/phase-4/revision-41-git-r4.md
docs/search-code/phase-4/revision-41-git-r5.md
docs/search-code/phase-4/revision-41-git-r5-rp.md
src/cli/commands/git.rs
src/modules/git/service.rs
src/modules/git/repository.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/mod.rs
tests/git_service.rs
tests/git_metadata.rs
```

Nếu R4/R5 đã thêm test file, đọc thêm:

```text
tests/git_persistence_failure.rs
```

Kiểm tra các điểm sau:

```text
production CLI mặc định dùng SQLx metadata repository thật;
fault injector chỉ được inject từ test;
không có global mutable switch;
không có env var để giả lập failure trong production;
GitService thật được gọi, không phải mock toàn bộ;
project_id được bind trong persistence;
```

## 5. Test nghiệm thu bắt buộc

### 5.1 Fault-injection end-to-end

Test phải thực hiện:

```text
1. tạo temporary project đã đăng ký;
2. resolve và authorize project;
3. canonicalize project root;
4. bảo đảm `.git` chưa tồn tại;
5. cấu hình failing metadata store cho project_id đó;
6. gọi production GitService/install path với confirmation hợp lệ;
7. chạy `git init` thật;
8. verify `git rev-parse --show-toplevel` đúng root;
9. inject lỗi tại metadata upsert;
10. assert typed Persistence error;
11. assert command/service không trả success;
12. assert `.git` vẫn tồn tại;
13. assert không có integration row success;
14. assert project khác không thay đổi;
15. cleanup theo project-scoped fixture convention.
```

Nếu dùng remote option, chỉ dùng local temporary bare repository. Không dùng GitHub, network credential, SSH key hoặc push/fetch.

### 5.2 Assertions phải có

#### Error

```text
result.is_err() == true;
variant Persistence hoặc typed equivalent;
context có project_id, operation và stage;
output/error bounded và redacted;
```

#### Filesystem

```text
`.git` không bị xóa;
`.git` nằm trong canonical root;
`git rev-parse --show-toplevel` trả đúng root;
parent/sibling không bị mutate.
```

#### Database

```text
không có initialized-success row sau injected failure;
không có remote metadata success khi upsert fail;
không có duplicate row;
project khác không bị đổi.
```

#### Security

```text
không password/token/PAT/OAuth/refresh token/private key;
không raw subprocess environment;
không credential URL;
không source content nhạy cảm.
```

Đây là trạng thái:

```text
partial filesystem/database divergence reported
```

Không gọi là automatic rollback.

## 6. Kiểm tra regression

Phải chạy và ghi evidence cho:

```text
git init thật
dry-run không mutate
confirmation bắt buộc
second install idempotent
.git worktree pointer không overwrite
.git symlink bị reject
remote conflict không overwrite
unsafe/credential URL bị reject
project-scoped metadata
foreign-key cascade
legacy URL reconciliation
project isolation
secret schema/output guard
```

Không tính ignored test là PASS.

## 7. Lệnh validation tối thiểu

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

Report cần tách:

```text
passed
failed
ignored
blocked
pre-existing warnings
local full validation
remote CI exact SHA hoặc NOT RUN
```

## 8. Security gates

R6 không được chấp nhận nếu có bất kỳ điều nào sau đây:

```text
DB failure bị nuốt và trả success;
service tự xóa `.git`/remote để giả rollback;
fault-injection bypass production GitService;
global mutable/env switch làm thay đổi production behavior;
project_id bị bỏ khỏi persistence query;
secret nằm trong output/error/log/database;
remote bị overwrite;
commit/push tự động;
full validation report đánh dấu ignored là PASS.
```

## 9. Deliverable

Sau khi có implementation/test evidence, tạo hoặc cập nhật report:

```text
docs/search-code/phase-4/revision-41-git-r6-rp.md
```

Report phải ghi rõ:

```text
R5 report có tồn tại hay không;
files changed;
fault-injection seam;
exact test command;
filesystem evidence;
database evidence;
error/redaction evidence;
R1–R5 regression;
passed/failed/ignored/blocked;
local validation;
remote CI exact SHA hoặc NOT RUN;
known limitations;
final status PASS/PARTIAL/BLOCKED.
```

Không sửa report lịch sử để tạo PASS giả. Nếu chưa có R5 report hoặc test chưa chạy, ghi đúng:

```text
Git metadata fault injection: NOT VERIFIED
Git metadata integrity R6: PARTIAL hoặc BLOCKED
```
