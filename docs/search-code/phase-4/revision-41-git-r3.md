# Revision 41 Git — R3
## Hướng dẫn tiếp theo sau báo cáo `revision-41-git-r2-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: hoàn thiện evidence cho Git metadata integrity sau R2, tập trung vào database-upsert failure, legacy URL reconciliation và full validation.
>
> Nguồn: `revision-41-git-r2-rp.md`, `revision-41-git-r2.md`, `revision-41-git-r1-rp.md`, R41 và R42.

## 1. Trạng thái R2 cần bảo toàn

Theo R2 report:

```text
persistence ordering: PASS theo production CLI sequence
partial/error không success giả: PASS ở Git operation errors
idempotency/conflict semantics: PASS
legacy compatibility: PASS — column preserved
project isolation: PASS
secret-free schema/output: PASS
R1 regression: PASS
Git metadata integrity: PASS local targeted scope
remote CI: chưa chạy
```

Không mở rộng các claim này thành:

```text
full workspace PASS
remote CI PASS
database failure compensation PASS
legacy URL reconciliation PASS
remote authentication PASS
GitHub identity verification PASS
```

R3 phải đóng các khoảng trống đã được R2 report nêu rõ:

```text
fault injection cho database-upsert failure
legacy URL backfill/reconciliation helper
full all-targets validation
```

## 2. Mục tiêu R3

R3 cần đạt evidence cho ba nhóm:

```text
A. Database failure sau filesystem success được kiểm thử qua seam deterministic.
B. Legacy projects.git_repository_url có reconciliation contract rõ ràng, không backfill mù.
C. Full validation được chạy và report trung thực, tách local/remote evidence.
```

Không triển khai trong R3:

```text
commit/push
credential provider acquisition
SSH config/known_hosts inspection
remote network authentication
GitHub OAuth/device/account verification
system Git package installation
search Phase 4 parts 3/4
embedding/LLM/cross-language semantic search
```

## 3. Audit trước khi code

Đọc production path và test seam trước khi chỉnh sửa:

```text
src/modules/git/error.rs
src/modules/git/model.rs
src/modules/git/repository.rs
src/modules/git/service.rs
src/cli/commands/git.rs
src/cli/dispatcher.rs
tests/git_service.rs
tests/git_metadata.rs
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Tuân thủ ForgeRust coder skill:

```text
module summary song ngữ trước imports;
doc comment song ngữ trước mọi function/method/helper/test chạm tới;
project_id bind trong mọi DB query/mutation;
Git subprocess chỉ trong Git service boundary;
không bypass FileService/root authorization;
```

## 4. Database-upsert failure seam

### 4.1 Mục đích

R2 đã map lỗi database thành `GitError::Persistence`, nhưng chưa có fault-injection seam để chứng minh behavior khi:

```text
git init/remote operation thành công
-> database upsert thất bại
```

R3 phải tạo seam testable, không làm yếu production behavior và không dùng database failure giả bằng cách bỏ qua production service.

### 4.2 Cách thiết kế seam

Ưu tiên dependency boundary nhỏ cho metadata persistence, ví dụ trait/service abstraction:

```rust
#[async_trait]
pub trait GitMetadataStore {
    async fn upsert_for_project(
        &self,
        project_id: u64,
        metadata: &ProjectGitIntegration,
    ) -> Result<(), GitMetadataStoreError>;
}
```

Production adapter gọi repository SQLx thật. Test adapter deterministic trả lỗi có chủ ý.

Nếu codebase không dùng trait cho repository, dùng một seam tương đương phù hợp với convention hiện tại; không thay đổi toàn bộ kiến trúc chỉ để test.

Yêu cầu:

```text
production path mặc định dùng SQLx repository thật;
test failure được inject trước khi test gọi GitService install;
không thêm test-only branch vào production CLI;
không nuốt lỗi persistence;
không xóa filesystem để giả compensation;
```

### 4.3 Acceptance behavior

Khi Git operation đã thành công nhưng metadata upsert thất bại:

```text
return GitError::Persistence với project_id/operation/stage;
không trả success;
không claim metadata persisted;
không xóa .git hoặc remote tự động;
không chứa token/password/private key/raw environment trong error;
message phải hướng dẫn user chạy status/retry/reconciliation phù hợp.
```

Nếu retry an toàn, phải chứng minh upsert idempotent theo `project_id`; không tự chạy lại Git remote add nếu remote đã tồn tại.

Test bắt buộc:

```text
filesystem state sau lỗi vẫn được xác minh là .git thuộc canonical root;
remote state không bị overwrite;
database không có row success nếu upsert fail;
CLI exit/error status khác success;
output text/JSON không chứa secret;
```

Không gọi behavior này là rollback. Đây là **partial filesystem / database divergence được report rõ ràng**.

## 5. Legacy URL reconciliation

### 5.1 Không backfill tự động trong schema migration

Không đưa logic đọc/ghi legacy URL vào SQL migration schema. Không chạy backfill tự động khi migrate nếu chưa có contract/user authorization.

R3 chỉ cần một helper/domain operation rõ ràng nếu production requirement đã có:

```text
reconcile_legacy_git_url(project_id)
```

Nếu chưa có requirement để reconcile, kết quả hợp lệ là:

```text
legacy reconciliation: DEFERRED
```

không tạo capability giả chỉ để làm report xanh.

### 5.2 Nếu triển khai reconciliation

Helper phải:

```text
nhận project_id;
đọc project row theo project_id;
đọc integration row theo project_id;
validate/canonicalize legacy URL bằng cùng remote parser;
reject embedded credential/file/local/unsupported URL;
không dùng URL làm authorization scope;
không overwrite integration row đã verified;
không xóa projects.git_repository_url;
idempotent;
transaction database chỉ bao phủ metadata rows;
```

Quy tắc conflict:

```text
integration row verified + legacy URL khác -> conflict, không tự chọn;
integration row chưa có + legacy URL hợp lệ -> có thể tạo metadata row với status cần reconciliation;
legacy URL null -> không tạo row chỉ vì helper được gọi;
legacy URL invalid/credential -> report invalid legacy data, không persist secret;
```

Không coi legacy URL là bằng chứng remote authentication hoặc GitHub account ownership.

### 5.3 Tests reconciliation

Nếu helper được triển khai:

```text
legacy URL hợp lệ được canonicalize;
legacy URL credential bị reject;
legacy URL file:///local/unsupported bị reject;
integration row đã verified không bị overwrite;
conflicting URL trả typed conflict;
null legacy URL không tạo row;
chạy hai lần không duplicate;
project A không đọc/sửa dữ liệu project B.
```

Nếu helper chưa được triển khai, ghi rõ `DEFERRED` trong R3 report và không gọi đây là failure.

## 6. Full validation

Sau khi code/test xong, chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu có test suite bị môi trường database/network chặn:

```text
ghi command chính xác;
ghi passed/failed/ignored;
ghi nguyên nhân blocked;
không đổi blocked/ignored thành PASS;
```

Nếu thay đổi shared project/database path, chạy thêm test suite liên quan theo repository convention. Không tự suy ra search/worker PASS nếu không chạy.

Remote CI:

```text
chỉ claim PASS khi run đúng commit SHA đã thay đổi;
nếu chưa chạy, ghi remote CI: NOT RUN;
```

## 7. Security và regression gates

R3 phải tiếp tục giữ:

```text
Command::new("git") với args tách biệt;
canonical project root;
project authorization trước mutation;
bounded subprocess output/timeout;
không shell interpolation;
không credential trong URL/args/log/error/JSON/database;
không overwrite .git/remote;
không commit/push;
status authentication/identity không nói quá evidence.
```

Bất kỳ regression nào dưới đây là blocker:

```text
DB failure bị nuốt và trả success;
DB failure khiến tự xóa .git hoặc remote ngoài policy;
reconciliation overwrite verified row;
legacy URL dùng để bypass project scope;
fault-injection seam chỉ chạy test branch không đại diện production;
secret xuất hiện trong error/output;
full validation report không tách ignored/failed/blocked.
```

## 8. Deliverables

Sau implementation, Codex phải tạo:

```text
docs/search-code/phase-4/revision-41-git-r3-rp.md
```

Report phải có:

```text
files changed
fault-injection seam và behavior evidence
legacy reconciliation: PASS/DEFERRED/BLOCKED
migration/repository evidence
passed/failed/ignored tests
full local validation
remote CI exact SHA hoặc NOT RUN
known limitations
```

## 9. Acceptance decision R3

R3 được báo `PASS` khi:

```text
DB-upsert failure có deterministic test seam và không trả success giả;
partial filesystem/database divergence được report an toàn;
legacy reconciliation có contract + tests hoặc được ghi DEFERRED có lý do;
R1/R2 regression không fail;
full local validation đã chạy và report trung thực;
secret-free/project isolation vẫn PASS.
```

Nếu chỉ hoàn thành fault-injection nhưng chưa full validation:

```text
Git metadata integrity R3: PARTIAL
```

Nếu chỉ có thiết kế:

```text
Git metadata integrity R3: NOT IMPLEMENTED
```

Không sửa report R2 thành PASS cho R3. R2 report giữ nguyên evidence của R2; R3 tạo report riêng sau implementation.
