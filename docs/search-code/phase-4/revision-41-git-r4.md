# Revision 41 Git — R4
## Hướng dẫn kiểm thử fault-injection và nghiệm thu sau `revision-41-git-r3-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: hoàn tất phần còn thiếu của R3 — deterministic database-upsert fault injection sau khi Git filesystem operation đã thành công.

## 1. Kết luận từ R3

R3 đã có evidence tốt cho:

```text
persistence ordering/error typing: PASS
legacy reconciliation: PASS local database integration
project isolation and secret guard: PASS
R1/R2 regression: PASS
full local validation: PASS
```

Nhưng R3 vẫn chỉ là:

```text
Git metadata integrity R3: PARTIAL
```

Lý do duy nhất còn mở:

```text
database-upsert deterministic fault injection: PARTIAL / not implemented
```

Vì vậy hiện tại **chưa thể nghiệm thu đầy đủ** behavior sau đây:

```text
Git init/remote operation thành công
-> database upsert thất bại có chủ ý
-> service trả GitError::Persistence
-> không trả success giả
-> không xóa .git/remote
-> report filesystem/database divergence an toàn
```

Các test hiện có chứng minh lỗi Git operation và reconciliation, nhưng chưa chứng minh database failure xảy ra sau filesystem success qua production path.

## 2. Mục tiêu R4

R4 phải bổ sung một test seam deterministic, nhỏ và có thể kiểm soát để kiểm thử chính xác database failure path mà không làm yếu production path.

Acceptance mục tiêu:

```text
fault injection có thể bật trong test;
production mặc định vẫn dùng repository SQLx thật;
Git operation chạy qua GitService thật;
database failure xảy ra sau Git verification;
lỗi được giữ typed và bounded;
filesystem không bị rollback giả;
không lưu metadata success;
không lộ secret;
test có thể chạy lặp lại và không phụ thuộc network remote.
```

## 3. Phạm vi không thay đổi

Không triển khai trong R4:

```text
forgerust git commit
forgerust git push
force push
HTTPS credential acquisition
SSH agent authentication
SSH config/known_hosts inspection
remote network verification
GitHub OAuth/device/account verification
system Git package installation
multiple remote UI
search Phase 4 parts 3/4
embedding/LLM/cross-language semantic search
```

Không dùng remote thật để test fault injection. Dùng local temporary Git repository hoặc remote URL đã validate nhưng không push/fetch.

## 4. Audit trước khi sửa

Đọc production path và test hiện tại:

```text
src/cli/commands/git.rs
src/modules/git/service.rs
src/modules/git/repository.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/mod.rs
tests/git_service.rs
tests/git_metadata.rs
```

Xác định chính xác điểm gọi:

```text
GitService install workflow
-> Git init/remote verification
-> metadata repository upsert
```

Seam phải đặt tại boundary metadata persistence, không đặt sau khi CLI đã biến lỗi thành output và không thay thế toàn bộ GitService bằng mock.

Tuân thủ ForgeRust coder skill:

```text
module summary và doc comments song ngữ cho code Rust chạm tới;
project_id bắt buộc trong mọi persistence call;
không bypass canonical project root;
không direct SQL trong CLI test để giả lập production success;
```

## 5. Thiết kế fault-injection seam

Ưu tiên một abstraction hẹp cho metadata store, theo convention hiện có. Ví dụ:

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

Cần có:

```text
ProductionGitMetadataStore -> gọi repository SQLx thật
FailingGitMetadataStore -> chỉ dùng trong test, trả lỗi deterministic
GitService nhận store qua dependency boundary rõ ràng
CLI production khởi tạo store SQLx thật
```

Nếu codebase không dùng trait, có thể dùng generic service/context hoặc injectable closure theo convention hiện tại. Không tạo global mutable flag và không đọc environment variable tùy ý để làm production behavior khác đi.

Fault injector cần ghi nhận tối thiểu:

```text
project_id
operation = upsert_for_project
stage = metadata_persistence
```

Không ghi raw SQL, credential, environment hoặc source content vào test output.

## 6. Test workflow bắt buộc

Test phải gọi production GitService/install path với store fault-injection, không gọi helper nội bộ để giả lập kết quả:

```text
1. tạo temporary registered project theo fixture convention;
2. xác minh project root canonical;
3. bảo đảm ban đầu chưa có .git;
4. tạo failing metadata store cho đúng project_id;
5. gọi GitService install với --yes hoặc equivalent confirmation;
6. để Git init chạy thật trong temporary root;
7. xác minh GitService hoàn tất filesystem operation;
8. metadata upsert trả lỗi injected;
9. assert kết quả là GitError::Persistence;
10. assert process không trả success;
11. assert .git vẫn tồn tại và rev-parse root đúng;
12. assert không có integration row success;
13. assert không có remote bị overwrite hoặc tạo ngoài yêu cầu;
14. assert output/error không chứa secret;
15. cleanup fixture qua project-scoped convention.
```

Nếu test dùng remote option, dùng local temporary bare repository hoặc chỉ test init không remote. Không gọi network GitHub và không yêu cầu credential.

## 7. Assertions bắt buộc

### Error semantics

```text
result.is_err() == true;
error variant là Persistence hoặc typed equivalent;
project_id được giữ trong context;
stage/operation được nêu rõ;
stderr/output bounded và redacted;
```

### Filesystem semantics

```text
.git không bị xóa để giả rollback;
.git thuộc canonical project root;
git rev-parse --show-toplevel trả đúng root;
không mutate sibling/parent path;
```

### Database semantics

```text
không có row được báo là initialized success;
không có remote metadata success nếu upsert fail;
không có duplicate row;
project khác không bị thay đổi;
```

### Security semantics

```text
không password/token/PAT/OAuth/refresh token/private key trong lỗi;
không raw subprocess environment;
không raw credential URL;
không log source content nhạy cảm;
```

Không gọi behavior này là rollback. Tên đúng là:

```text
partial filesystem/database divergence reported
```

## 8. Test retry và idempotency

Sau injected failure, nếu production contract cho phép retry metadata:

```text
retry upsert với cùng project_id không tạo duplicate;
retry không chạy lại remote add nếu remote đã tồn tại;
retry thành công chỉ persist state đã verify;
```

Nếu chưa có retry API rõ ràng, không tự thêm retry trong R4. Chỉ assert lỗi được trả ra và user có remediation rõ ràng.

## 9. Kiểm tra legacy reconciliation không regression

Giữ nguyên test R3:

```text
legacy URL hợp lệ -> needs_reconciliation;
legacy URL credential -> reject;
integration verified khác legacy -> conflict;
null/rỗng -> không tạo row;
chạy hai lần -> không duplicate;
project isolation -> PASS;
```

Không backfill tự động trong migration và không xóa `projects.git_repository_url`.

## 10. Validation bắt buộc

Sau khi implement seam và tests, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu có thêm test riêng:

```bash
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
```

Report phải phân biệt:

```text
fault-injection test: PASS/FAIL
R1 regression: PASS/FAIL
R2 regression: PASS/FAIL
legacy reconciliation: PASS/DEFERRED/FAIL
passed
failed
ignored
warnings pre-existing
local full validation
remote CI exact SHA hoặc NOT RUN
```

Nếu test seam không chạy do database environment:

```text
ghi BLOCKED hoặc PARTIAL;
không claim R4 PASS;
không tính ignored là passed.
```

## 11. Acceptance R4

R4 chỉ được báo `PASS` khi có evidence cho toàn bộ:

```text
production GitService path chạy thật;
fault-injection seam chỉ thay metadata store trong test;
database upsert failure xảy ra sau filesystem success;
GitError::Persistence được trả đúng;
không success giả;
.git/remote không bị rollback hoặc overwrite trái policy;
không metadata success sau injected failure;
project isolation và secret redaction vẫn PASS;
R1/R2/R3 regression không fail;
full local validation được report trung thực.
```

Nếu seam đã code nhưng test chưa chạy được:

```text
Git metadata fault injection: BLOCKED
Git metadata integrity R4: PARTIAL
```

Nếu test chạy và pass nhưng chưa remote CI:

```text
Git metadata fault injection: PASS local
remote CI: NOT RUN
```

Remote CI không bắt buộc để kết luận local test behavior, nhưng không được gọi toàn bộ capability là remote-verified.

## 12. Deliverable

Sau khi code và test xong, tạo report riêng:

```text
docs/search-code/phase-4/revision-41-git-r4-rp.md
```

Report cần ghi:

```text
files changed
fault-injection design
exact test command
filesystem evidence
database evidence
error/redaction evidence
passed/failed/ignored
local validation
remote CI exact SHA hoặc NOT RUN
known limitations
final status PASS/PARTIAL/BLOCKED
```

R4 không sửa ngược `revision-41-git-r3-rp.md`; R3 giữ nguyên evidence lịch sử và R4 ghi evidence mới.
