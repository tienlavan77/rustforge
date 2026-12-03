# Revision 41 Git — R9
## Hướng dẫn nghiệm thu remote và chốt release sau `revision-41-git-r8-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: xác minh R8 đã chạy test local thành công và hoàn thiện evidence remote CI exact SHA. Không mở rộng capability Git.

## 1. Kết luận R8

Theo `revision-41-git-r8-rp.md`, R8 đã có evidence local cho fault-injection:

```text
Git metadata fault injection: PASS local
Git metadata integrity R8: PASS local
R1–R6 regression: PASS
full local validation: PASS
```

Test quan trọng đã chạy:

```text
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
=> 1 passed
```

Evidence đã chứng minh:

```text
git init chạy thật;
metadata store fail sau filesystem success;
GitError::Persistence được assert;
.git vẫn tồn tại;
rev-parse đúng canonical root;
không success giả;
project_id đúng;
error không chứa token/password.
```

Vì vậy R8 **có thể nghiệm thu ở phạm vi local test**.

Tuy nhiên chưa được gọi là remote-verified hoặc release-complete vì:

```text
remote CI: NOT RUN
2 test bị ignored;
worker subprocess tests-relation vẫn BLOCKED / OUT OF CURRENT RELEASE SCOPE.
```

## 2. Mục tiêu R9

R9 chỉ cần hoàn thiện evidence và kiểm tra không regression:

```text
1. xác định commit SHA chứa implementation R8;
2. chạy remote CI đúng exact SHA;
3. xác nhận các Git test và full validation trên CI;
4. kiểm tra ignored tests có phải blocker của Git capability hay không;
5. giữ nguyên distinction local PASS / remote PASS / blocked;
6. tạo report R9 sau khi có kết quả.
```

Không code thêm commit/push, authentication, SSH inspection, OAuth hoặc GitHub verification trong R9.

## 3. Audit trước khi chạy

Kiểm tra diff và commit chứa các file:

```text
src/cli/commands/git.rs
src/modules/git/service.rs
src/modules/git/repository.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/mod.rs
tests/git_service.rs
tests/git_metadata.rs
tests/git_persistence_failure.rs
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Xác nhận không có thay đổi ngoài phạm vi:

```text
không tự động commit/push;
không credential/token/private key;
không network authentication;
không sửa legacy column trái contract;
không bỏ project_id scope;
```

Nếu working tree hoặc commit SHA đã thay đổi sau R8, phải chạy lại local validation và không dùng report R8 làm evidence cho SHA mới.

## 4. Remote CI validation

Chạy workflow CI của repository trên **đúng commit SHA chứa R8**. Không claim remote PASS từ branch name hoặc một SHA khác.

Remote report phải ghi:

```text
commit SHA
workflow/run ID
runner/environment
migration/database setup result
Git test result
full test result
ignored tests
warnings
```

Các test tối thiểu cần có trong remote evidence:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu remote CI cần database URL hoặc migration service:

```text
ghi rõ fixture/database setup;
ghi rõ secret được cung cấp qua CI secret manager;
không in secret vào log;
ghi failure nếu migration không chạy được.
```

## 5. Xử lý ignored và blocked tests

Hai test ignored trong R8 phải được phân loại chính xác:

```text
graph_reconciliation isolated migration: requires R6_ISOLATED_DATABASE_URL
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

R9 cần xác nhận:

```text
chúng không liên quan đến Git metadata capability;
không làm sai kết luận Git metadata fault injection;
không được đổi ignored thành PASS;
không được tự bỏ #[ignore] chỉ để làm CI xanh.
```

Nếu CI project policy yêu cầu zero ignored/blocked cho release, trạng thái release phải là `PARTIAL` hoặc `BLOCKED`, nhưng Git local capability vẫn có thể giữ `PASS local`.

## 6. Acceptance matrix

### Local

R8 đã đạt:

```text
Git metadata fault injection: PASS local
Git metadata integrity: PASS local
```

### Remote

Chỉ ghi:

```text
Git metadata fault injection: PASS remote
```

khi exact SHA CI đã chạy pass các test liên quan.

### Release

Chỉ ghi release-level PASS khi policy repository không yêu cầu các ignored/blocked test đang còn tồn tại, hoặc các test đó đã được xử lý bởi revision riêng.

Nếu remote chưa chạy:

```text
Git metadata integrity: PASS local
remote verification: NOT RUN
release acceptance: PARTIAL
```

Nếu remote fail:

```text
Git metadata integrity: PASS local / remote FAILED
release acceptance: BLOCKED hoặc PARTIAL tùy failure
```

## 7. Không cần code thêm nếu

Không cần production code mới nếu audit xác nhận:

```text
R8 implementation đúng;
fault-injection test đã pass;
R1–R6 regression pass;
working tree không thay đổi;
chỉ còn thiếu remote CI evidence.
```

Khi đó R9 là validation/report-only.

Chỉ code thêm nếu remote/local audit phát hiện:

```text
fault-injection test không thật sự gọi production GitService;
metadata store không được inject đúng boundary;
project_id bị mất;
secret leakage;
filesystem state không được assert;
remote CI failure do bug thực sự.
```

## 8. Deliverable

Sau khi chạy remote CI hoặc xác định blocker, tạo:

```text
docs/search-code/phase-4/revision-41-git-r9-rp.md
```

Report phải ghi:

```text
R8 local acceptance result
exact commit SHA
remote workflow/run ID
remote test results
ignored/blocked classification
security/isolation result
local vs remote vs release status
known limitations
final PASS/PARTIAL/BLOCKED
```

Không sửa `revision-41-git-r8-rp.md`; R8 giữ nguyên local evidence lịch sử.
