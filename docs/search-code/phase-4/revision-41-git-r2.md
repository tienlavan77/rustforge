# Revision 41 Git — R2
## Hướng dẫn tiếp theo sau báo cáo `revision-41-git-r1-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: củng cố Git metadata persistence sau khi R1 đã có migration, repository và local database integration PASS.
>
> Nguồn: `revision-41-git-r1-rp.md`, `revision-41-git-r1.md`, `revision-41.md` và `revision-42.md`.

## 1. Trạng thái R1 cần giữ nguyên

Theo R1 report:

```text
Git metadata migration: PASS theo local database integration
project-scoped persistence: PASS
legacy column preserved: PASS
secret schema guard: PASS
R41 local Git behavior: PASS theo targeted regression
Git metadata persistence: PASS local
remote CI: chưa chạy
```

Không được hạ thấp hoặc mở rộng các claim trên:

```text
local PASS không phải remote CI PASS;
targeted PASS không phải full workspace PASS;
remote configured không phải authenticated;
local user.name/user.email không phải GitHub verification.
```

R2 phải tập trung vào **integrity của workflow, compatibility và failure handling**. Không mở rộng sang commit/push hoặc credential acquisition.

## 2. Mục tiêu R2

R2 cần kiểm tra và hoàn thiện các điểm sau:

```text
1. persistence chỉ xảy ra sau Git operation đã verify;
2. partial filesystem state không bị ghi thành success;
3. idempotent install không overwrite remote/metadata sai;
4. legacy projects.git_repository_url vẫn tương thích;
5. mọi query/mutation đều project-scoped;
6. output/error không làm lộ secret;
7. CLI, service và repository dùng cùng status semantics;
8. migration/repository behavior tương thích MariaDB/CI thực tế;
9. tests chứng minh các failure path, không chỉ happy path.
```

## 3. Audit production path trước khi sửa

Đọc lại các file thực tế trước khi chỉnh sửa:

```text
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
src/modules/git/model.rs
src/modules/git/repository.rs
src/modules/git/service.rs
src/modules/git/error.rs
src/modules/git/mod.rs
src/cli/commands/git.rs
src/cli/dispatcher.rs
tests/git_service.rs
tests/git_metadata.rs
```

Theo ForgeRust coder skill:

```text
mỗi file Rust mới/sửa phải có module summary song ngữ trước imports;
mỗi function/method/helper/test chạm tới phải có doc comment song ngữ;
mọi database operation phải bind project_id;
không đưa Git subprocess logic vào HTTP/CLI adapter ngoài boundary service;
```

Không giả định report R1 thay thế việc kiểm tra code hiện tại.

## 4. Persistence contract bắt buộc

Workflow production phải có thứ tự rõ ràng:

```text
resolve + authorize project
-> canonicalize/validate root
-> validate Git options
-> inspect existing .git
-> execute git init/remote operation
-> verify final Git state
-> begin database persistence
-> upsert project_git_integrations by project_id
-> return result
```

### 4.1 Không ghi success trước verification

Chỉ lưu:

```text
install_status = initialized
```

sau khi `git rev-parse --show-toplevel` chứng minh đúng canonical root.

Chỉ lưu remote metadata khi:

```text
remote add thành công
-> git remote get-url thành công
-> URL trả về canonical credential-free URL
-> remote name/transport validation vẫn hợp lệ
```

Nếu remote verification thất bại:

```text
không lưu remote_configured success;
không lưu URL chưa verify;
trả partial/error rõ ràng;
```

### 4.2 Database failure sau filesystem success

Nếu `.git` hoặc remote đã được tạo nhưng database upsert thất bại:

```text
không báo workflow thành công hoàn toàn;
trả typed persistence error;
report filesystem/database state divergence;
không xóa .git hoặc remote tự động;
không giả rollback bằng database transaction.
```

Kết quả cần đủ thông tin remediation nhưng không chứa credential/raw environment.

### 4.3 Dry-run

`--dry-run` phải:

```text
không chạy mutation Git;
không tạo .git;
không add remote;
không upsert database;
chỉ trả preflight result.
```

Test phải assert cả filesystem và database đều không đổi.

## 5. Idempotency và conflict semantics

### 5.1 `.git` đã tồn tại

Nếu `.git` là repository hợp lệ:

```text
không chạy init lần nữa;
verify root;
đọc remote hiện có theo Git command an toàn;
không overwrite remote;
upsert metadata chỉ từ state đã verify.
```

Nếu `.git` là worktree pointer:

```text
phân loại riêng;
không sửa pointer;
không coi là repository mới;
trả status rõ ràng.
```

Nếu `.git` là symlink hoặc trỏ ra ngoài root:

```text
reject;
không mutate;
không persist initialized success.
```

### 5.2 Remote conflict

Nếu remote name đã tồn tại:

```text
không chạy remote set-url;
không overwrite;
không cập nhật database theo URL mới;
trả RemoteAlreadyExists/conflict;
hướng dẫn dùng command riêng có confirmation nếu product hỗ trợ sau này.
```

Nếu remote hiện có khác với legacy `projects.git_repository_url`:

```text
không tự chọn im lặng;
report conflict hoặc status cần reconciliation;
không xóa legacy column trong R2.
```

### 5.3 Repeated install

Chạy hai lần với cùng project phải:

```text
không tạo duplicate row;
không overwrite remote;
không thay đổi status sai;
trả already_initialized hoặc equivalent stable status;
```

Test thêm trường hợp bảng integration đã có row và `.git` đã tồn tại.

## 6. Backward compatibility và legacy URL

Giữ nguyên:

```text
projects.git_repository_url
```

Quy tắc đọc:

```text
ưu tiên project_git_integrations row hợp lệ;
nếu chưa có row, fallback legacy URL chỉ để compatibility;
legacy fallback vẫn phải qua URL parser/canonicalization;
không dùng URL làm authorization scope.
```

Quy tắc ghi:

```text
integration row chỉ ghi sau remote verification;
không ghi embedded credential vào integration hoặc legacy column;
không tự động backfill toàn bộ legacy data trong R2;
```

Nếu cần đồng bộ hai nơi, phải viết compatibility helper có test rõ ràng; không thực hiện hai UPDATE độc lập có thể tạo trạng thái mâu thuẫn mà không report.

## 7. Status model và typed errors

Audit các string status hiện có và thống nhất semantics. Tối thiểu cần phân biệt:

```text
not_initialized
ready_to_initialize
initialized
already_initialized
partial
not_checked
transport_valid
transport_unsupported
remote_conflict
persistence_failed
```

Không gộp các trạng thái sau thành một boolean:

```text
remote configured
authentication verified
Git identity valid
GitHub identity verified
push permitted
```

R2 không triển khai authentication, nhưng phải bảo đảm status mặc định không nói quá evidence:

```text
authentication_status = not_checked
identity_status = not_checked nếu chưa validate local identity
GitHub verification = not_checked
```

Typed errors cần giữ context:

```text
project_id
operation
stage
exit code nếu có
stderr đã redact và bounded
```

Không trả token/password/private key/credential helper output.

## 8. Database migration/repository audit

Kiểm tra migration theo MariaDB version dùng trong CI:

```text
up tạo được bảng;
down chỉ drop bảng mới;
foreign key tới projects(id) đúng type/signature;
ON DELETE CASCADE hoạt động;
PRIMARY KEY project_id enforce one integration row mỗi project;
timestamp mapping đúng với SQLx model;
VARCHAR lengths phù hợp với domain validation;
```

Kiểm tra repository:

```text
PROJECT_GIT_COLUMNS hoặc tương đương deterministic;
SELECT ... WHERE project_id = ?;
INSERT/UPDATE bind project_id;
upsert conflict target là project_id;
không dùng URL làm WHERE/authorization;
```

Nếu query cần transaction, transaction phải được truyền xuyên suốt và không che lỗi commit. Không dùng database transaction để giả rollback filesystem.

## 9. Tests bắt buộc cho R2

### 9.1 Failure-path tests

Bổ sung hoặc mở rộng tests:

```text
remote add thất bại -> không lưu remote success;
remote get-url verify thất bại -> không lưu URL;
git rev-parse sai root -> không lưu initialized success;
DB upsert fail sau git init -> typed persistence error, không xóa .git;
dry-run -> filesystem/database unchanged;
.git symlink -> reject, no persistence;
.git worktree file -> classified, no overwrite;
remote name conflict -> no overwrite/no new metadata;
project A không đọc/sửa row project B;
malformed/credential URL -> reject trước persistence;
subprocess timeout/non-zero -> bounded redacted error;
```

### 9.2 Compatibility tests

```text
legacy URL được đọc khi integration row chưa tồn tại;
integration row được ưu tiên khi cả hai tồn tại;
legacy column không bị xóa;
legacy URL chứa credential không được migrate/persist;
project delete cascade xóa integration row;
repeated install không duplicate/overwrite.
```

### 9.3 Regression tests

Giữ các test R1/R41:

```text
git executable check
git init thật
dry-run/confirmation
idempotency
unsafe remote rejection
CLI parser
```

Không tạo fake PASS bằng cách bỏ qua test integration database hoặc đánh dấu ignored test là passed.

## 10. Không triển khai trong R2

```text
forgerust git commit
forgerust git push
force push
credential provider acquisition
SSH agent authentication
SSH config/known_hosts inspection
OAuth/device authorization
GitHub account/email verification
system Git package installation
multiple remote UI
search Phase 4 parts 3/4
embedding/LLM/cross-language semantic search
```

Các capability này cần revision/design/security acceptance riêng.

## 11. Validation và report

Codex phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu production path hoặc migration thay đổi, cần thêm database/API suites liên quan theo môi trường repository.

Report R2 phải tách:

```text
files changed
migration evidence
happy-path evidence
failure-path evidence
isolation/security evidence
passed
failed
ignored
warnings pre-existing
local validation
remote CI exact SHA hoặc ghi rõ chưa chạy
```

Không claim `full workspace PASS` từ targeted tests. Không claim remote CI nếu chưa có exact SHA/run.

## 12. Acceptance decision

R2 chỉ được báo `PASS` khi:

```text
persistence ordering được chứng minh;
partial/error không thành success;
idempotency/conflict semantics được test;
legacy compatibility được test;
project isolation được test;
secret-free schema/output/error được test;
R1 regression không fail;
full validation được report trung thực.
```

Nếu code đã cập nhật nhưng thiếu failure-path hoặc database evidence:

```text
Git metadata integrity: PARTIAL
```

Nếu chỉ audit/design chưa code:

```text
Git metadata integrity: NOT IMPLEMENTED
```

Không sửa `revision-41-git-r1-rp.md` thành PASS cho R2. Tạo implementation report riêng sau khi hoàn tất, ví dụ:

```text
docs/search-code/phase-4/revision-41-git-r2-rp.md
```
