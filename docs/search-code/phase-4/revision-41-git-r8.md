# Revision 41 Git — R8
## Hướng dẫn code và nghiệm thu sau R7

> Ngày: 2026-12-03
>
> Phạm vi: xác minh R7 và tiếp tục hoàn thiện deterministic database-upsert fault injection cho `forgerust git install`.

## 1. Kết luận hiện tại

Không tìm thấy báo cáo:

```text
docs/search-code/phase-4/revision-41-git-r7-rp.md
```

Vì vậy chưa thể nghiệm thu R7 và chưa có evidence cho việc R7 đã code/test fault-injection. Không được suy ra PASS từ các report cũ hoặc từ compile-only evidence.

Evidence gần nhất đã biết:

```text
database-upsert deterministic fault injection: PARTIAL / not implemented
Git metadata integrity R3: PARTIAL
```

Do đó R8 phải được xem là **code + test**, không chỉ kiểm tra thủ công.

## 2. Mục tiêu R8

Codex cần triển khai và chứng minh:

```text
production GitService/install path chạy thật;
metadata persistence có dependency boundary inject được trong test;
failing metadata store gây database-upsert failure deterministic;
Git operation đã thành công trước khi failure xảy ra;
trả GitError::Persistence hoặc typed equivalent;
không success giả;
.git/remote không bị xóa hoặc overwrite;
không ghi metadata success;
project khác không bị ảnh hưởng;
output/error không chứa secret.
```

## 3. Không chạy trên project thật

Dùng temporary registered project theo fixture convention:

```text
temporary root riêng;
project_id riêng;
không source quan trọng;
không remote GitHub thật;
không credential/network;
không commit/push.
```

Không chọn một project bất kỳ để tạo `.git` chỉ nhằm nghiệm thu fault injection. Test phải cô lập và reproducible.

## 4. Audit trước khi code

Đọc:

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

Nếu có implementation của R4–R7, đọc thêm:

```text
tests/git_persistence_failure.rs
```

Kiểm tra:

```text
CLI production mặc định dùng SQLx repository thật;
fault injector chỉ được truyền từ test;
không global mutable flag;
không env var làm thay đổi production behavior;
GitService thật được gọi;
project_id được giữ suốt workflow;
```

Tuân thủ `forgerust-coder`:

```text
module summary song ngữ trước imports;
doc comment song ngữ trước function/method/helper/test chạm tới;
project-scoped query/mutation;
không bypass canonical root/FileService boundary;
```

## 5. Code cần bổ sung nếu R7 chưa làm

Tạo abstraction hẹp cho persistence, phù hợp convention hiện tại:

```rust
#[async_trait]
pub trait GitMetadataStore: Send + Sync {
    async fn upsert_for_project(
        &self,
        project_id: u64,
        metadata: &ProjectGitIntegration,
    ) -> Result<(), GitMetadataStoreError>;
}
```

Cấu trúc mong muốn:

```text
SqlxGitMetadataStore -> production adapter gọi repository thật
FailingGitMetadataStore -> test adapter trả lỗi deterministic
GitService/installation service -> nhận store qua dependency boundary
CLI production -> khởi tạo SqlxGitMetadataStore
```

Có thể dùng generic hoặc injectable dependency khác nếu codebase không dùng trait, nhưng phải giữ các nguyên tắc:

```text
production path không đổi behavior mặc định;
seam chỉ thay metadata persistence;
không mock toàn bộ GitService;
không thêm test-only branch vào CLI production;
không dùng environment flag;
```

Nếu fault-injection seam đã tồn tại, không tạo bản thứ hai. Audit, sửa hoặc hoàn thiện seam hiện tại.

## 6. Test integration bắt buộc

Tạo hoặc mở rộng test, ví dụ:

```text
tests/git_persistence_failure.rs
```

Test phải gọi production GitService/install path:

```text
1. tạo temporary registered project;
2. resolve/authorize project;
3. xác minh canonical root;
4. bảo đảm `.git` chưa tồn tại;
5. inject failing metadata store cho đúng project_id;
6. gọi install với confirmation hợp lệ;
7. chạy `git init` thật;
8. verify `git rev-parse --show-toplevel` đúng root;
9. failing store trả lỗi tại metadata upsert;
10. assert typed Persistence error;
11. assert result không thành công;
12. assert `.git` vẫn tồn tại;
13. assert root verification vẫn đúng;
14. assert không có integration row success;
15. assert project khác không thay đổi;
16. assert output/error đã redact;
17. cleanup qua project-scoped fixture.
```

Nếu cần remote, dùng local temporary bare repository. Không dùng network, GitHub, SSH agent, token hoặc private key.

## 7. Assertions bắt buộc

### Error

```text
result.is_err() == true;
variant Persistence hoặc typed equivalent;
project_id/operation/stage có trong context;
stderr/output bounded;
```

### Filesystem

```text
`.git` không bị xóa;
`.git` nằm trong canonical root;
`git rev-parse --show-toplevel` đúng root;
parent/sibling không bị mutate.
```

### Database

```text
không có initialized-success metadata row;
không có remote success metadata khi upsert fail;
không duplicate row;
project khác không thay đổi.
```

### Security

```text
không password/token/PAT/OAuth/refresh token/private key;
không raw subprocess environment;
không credential URL;
không source content nhạy cảm.
```

Gọi đúng trạng thái:

```text
partial filesystem/database divergence reported
```

Không gọi là automatic rollback.

## 8. Giữ regression và legacy behavior

Không được làm hỏng các test đã có:

```text
git init thật;
dry-run không mutate;
confirmation bắt buộc;
second install idempotent;
.git worktree pointer không overwrite;
.git symlink reject;
remote conflict không overwrite;
unsafe/credential URL reject;
project-scoped metadata;
foreign-key cascade;
legacy URL reconciliation;
project isolation;
secret schema/output guard.
```

Giữ nguyên:

```text
projects.git_repository_url
```

Không backfill tự động trong migration. Không mở commit/push/authentication.

## 9. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu test file chưa tồn tại, phải code test trước; không bỏ qua command rồi claim PASS.

Report phải tách:

```text
passed
failed
ignored
blocked
pre-existing warnings
fault-injection evidence
local full validation
remote CI exact SHA hoặc NOT RUN
```

## 10. Acceptance R8

### PASS local

Chỉ báo:

```text
Git metadata fault injection: PASS local
Git metadata integrity R8: PASS local
```

khi:

```text
fault injection xảy ra sau Git filesystem success;
typed Persistence error được assert;
không success giả;
.git/remote không bị xóa/overwrite;
metadata success không được ghi;
project isolation và redaction PASS;
R1–R7 regression PASS;
validation output đầy đủ.
```

### PARTIAL

```text
seam đã code nhưng test chưa chạy;
test thiếu database/filesystem/error assertion;
full validation chưa chạy;
```

### BLOCKED

```text
DB environment không hoạt động;
fixture không tạo được;
production path không nhận seam;
test bị ignored thay vì chạy.
```

Không đổi PARTIAL/BLOCKED thành PASS vì compile thành công.

## 11. Deliverable

Sau khi thực sự code và chạy test, tạo report:

```text
docs/search-code/phase-4/revision-41-git-r8-rp.md
```

Report cần ghi:

```text
R7 report có tồn tại hay không;
files changed;
fault-injection design;
exact test commands;
filesystem evidence;
database evidence;
error/redaction evidence;
R1–R7 regression;
passed/failed/ignored/blocked;
local validation;
remote CI exact SHA hoặc NOT RUN;
known limitations;
final status PASS/PARTIAL/BLOCKED.
```

Không sửa report lịch sử để tạo PASS giả.
