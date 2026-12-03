# Revision 41 Git — R1
## Hướng dẫn tiếp theo sau báo cáo `revision-41-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: bổ sung persistence metadata cho `forgerust git install` sau khi local Git initialization đã được triển khai.
>
> Nguồn: `docs/search-code/phase-4/revision-41-rp.md`, R41 và R42.

## 1. Trạng thái hiện tại

Theo báo cáo R41:

```text
forgerust git install: IMPLEMENTED — local/project scope
real Git initialization: PASS
 dry-run/confirmation: PASS
idempotency: PASS
unsafe remote rejection: PASS
```

Production path hiện đã có:

```text
src/cli/commands/git.rs
src/modules/git/mod.rs
src/modules/git/error.rs
src/modules/git/model.rs
src/modules/git/service.rs
tests/git_service.rs
```

Các phần sau chưa được triển khai:

```text
ForgeRust database Git metadata migration
SSH config/known_hosts inspection
credential provider/remote network verification
commit/push automation
system Git package installation
```

R1 chỉ tiếp tục phần **database Git metadata migration và persistence**. Không mở rộng sang commit, push hoặc authentication network.

## 2. Quyết định schema đã được phê duyệt

Không sửa trực tiếp database và không sửa migration cũ đã chạy.

Tạo migration mới với bảng riêng:

```text
project_git_integrations
```

Giữ lại:

```text
projects.git_repository_url
```

Cột cũ được giữ để backward compatibility trong giai đoạn chuyển tiếp. Không xóa hoặc đổi nghĩa cột này trong R1.

### 2.1 Vì sao dùng bảng riêng

Không thêm hàng loạt field Git vào `projects`. Git integration có lifecycle độc lập với project metadata:

```text
remote và transport
trạng thái khởi tạo
trạng thái authentication
trạng thái identity
GitHub identity sau này nếu có authorization flow
thời điểm verify
```

Bảng riêng giúp giữ `project_id` scope rõ ràng, dùng foreign key/cascade, mở rộng nhiều remote sau này và tránh lưu secret trong project record.

## 3. Migration phải tạo

Tạo hai file migration timestamp mới, kiểm tra timestamp không trùng trước khi tạo:

```text
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Nếu timestamp trên đã được dùng trong repository, chọn timestamp mới hơn và dùng thống nhất cho up/down.

### 3.1 Schema tối thiểu

Migration `up` cần tạo bảng project-scoped tương đương:

```sql
CREATE TABLE project_git_integrations (
    project_id BIGINT UNSIGNED NOT NULL,
    remote_name VARCHAR(64) NOT NULL DEFAULT 'origin',
    repository_url VARCHAR(500) NULL,
    transport VARCHAR(16) NULL,
    default_branch VARCHAR(255) NULL,
    install_status VARCHAR(32) NOT NULL DEFAULT 'not_initialized',
    authentication_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    identity_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    github_account_id VARCHAR(128) NULL,
    github_username VARCHAR(255) NULL,
    github_email_verification_status VARCHAR(32) NOT NULL DEFAULT 'not_checked',
    last_verified_at TIMESTAMP(6) NULL,
    created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6)
        ON UPDATE CURRENT_TIMESTAMP(6),
    PRIMARY KEY (project_id),
    CONSTRAINT fk_project_git_integrations_project
        FOREIGN KEY (project_id) REFERENCES projects(id)
        ON DELETE CASCADE
) ENGINE=InnoDB
  DEFAULT CHARSET=utf8mb4
  COLLATE=utf8mb4_unicode_ci;
```

Yêu cầu:

```text
project_id là PRIMARY KEY trong R1
project_id tham chiếu projects(id)
ON DELETE CASCADE
transport chỉ nhận NULL, https hoặc ssh theo policy Rust/DB version
repository_url chỉ là canonical URL không credential
không có password/token/PAT/OAuth/refresh token/private key/credential-helper secret
```

Nếu MariaDB/CI hiện tại không bảo đảm hành vi `CHECK` constraint nhất quán, enforce allowlist trong Rust và không thêm constraint chưa được kiểm chứng. Không claim database-level validation nếu chưa có test trên DB version thực tế.

Migration `down` chỉ được drop bảng mới:

```sql
DROP TABLE project_git_integrations;
```

Không drop hoặc thay đổi `projects.git_repository_url`.

## 4. Cập nhật domain Git

Mở rộng module Git hiện có, không chuyển Git subprocess logic vào project CLI.

Có thể bổ sung:

```text
src/modules/git/repository.rs
```

và cập nhật:

```text
src/modules/git/model.rs
src/modules/git/service.rs
src/modules/git/error.rs
src/modules/git/mod.rs
```

Model cần biểu diễn metadata không bí mật:

```rust
pub struct ProjectGitIntegration {
    pub project_id: u64,
    pub remote_name: String,
    pub repository_url: Option<String>,
    pub transport: Option<String>,
    pub default_branch: Option<String>,
    pub install_status: String,
    pub authentication_status: String,
    pub identity_status: String,
    pub github_account_id: Option<String>,
    pub github_username: Option<String>,
    pub github_email_verification_status: String,
    pub last_verified_at: Option<NaiveDateTime>,
}
```

Tên enum/status có thể theo convention hiện tại của codebase, nhưng semantics phải giữ nguyên và không dùng một boolean duy nhất để gộp các trạng thái khác nhau.

Mọi repository function phải nhận `project_id`:

```text
find_by_project_id(..., project_id)
upsert_for_project(..., project_id, metadata)
update_status_for_project(..., project_id, status)
```

Không dùng repository URL làm authorization scope. Không tạo function update Git metadata chỉ nhận URL mà thiếu `project_id`.

## 5. Persistence workflow

Không ghi database chỉ vì user truyền `--remote`.

Thứ tự bắt buộc:

```text
resolve project
-> authorize project
-> canonicalize và validate project root
-> validate remote/branch/options
-> kiểm tra git executable
-> kiểm tra .git và confirmation/dry-run
-> git init hoặc nhận diện already_initialized
-> remote add nếu được yêu cầu
-> verify final Git state
-> persist metadata không bí mật
-> trả kết quả
```

### 5.1 Trạng thái thành công

Sau khi `git init` và verification thành công:

```text
install_status = initialized
```

Nếu remote được thêm và `git remote get-url` xác minh thành công:

```text
repository_url = canonical credential-free URL
remote_name = validated remote name
transport = https hoặc ssh
```

Nếu có branch được user chỉ định và đã verify theo implementation hiện tại:

```text
default_branch = validated branch
```

`authentication_status` trong R1 không được chuyển thành `authenticated` chỉ vì remote đã được cấu hình. Nếu chưa chạy remote verification:

```text
authentication_status = not_checked
```

`identity_status` chỉ mô tả local Git identity nếu implementation đã đọc/validate; không suy ra GitHub verification.

### 5.2 Dry-run và lỗi một phần

Với `--dry-run`:

```text
không mutate filesystem
không persist metadata như trạng thái initialized
```

Nếu `.git` đã được tạo nhưng remote add hoặc bước verify sau đó thất bại:

```text
install_status = partial
không xóa .git để giả rollback
không ghi success đầy đủ
không lưu remote như configured nếu remote verification thất bại
báo remediation cho user
```

Nếu database persistence thất bại sau khi filesystem operation thành công:

```text
không báo toàn bộ workflow thành công
trả lỗi persistence rõ ràng
ghi evidence rằng filesystem và database có thể đang ở trạng thái khác nhau
không tự xóa .git
```

Không dùng transaction database để giả vờ rollback filesystem.

### 5.3 Idempotency

Nếu project đã có `.git` hợp lệ:

```text
không chạy init lần nữa
không overwrite remote hiện có
đọc/verify trạng thái hiện tại
upsert metadata chỉ nếu dữ liệu đã xác minh
```

Nếu bảng integration chưa có row nhưng `.git` đã có remote hợp lệ, có thể tạo row sau khi đọc và canonicalize thành công. Không tự động copy dữ liệu không hợp lệ hoặc URL chứa credential.

## 6. Backward compatibility với `projects.git_repository_url`

R1 không xóa cột legacy.

Khi đọc:

```text
ưu tiên project_git_integrations nếu có row hợp lệ;
nếu chưa có row, có thể fallback đọc projects.git_repository_url;
không dùng fallback để bỏ qua validation hoặc authorization.
```

Khi ghi remote mới:

```text
ghi integration row sau khi git remote add + verify thành công;
giữ legacy column không đổi nếu chưa có compatibility contract đầy đủ;
không ghi URL credential vào cột cũ hoặc bảng mới.
```

Không thực hiện data backfill toàn bộ trong migration schema đầu tiên. Nếu cần backfill legacy URL sau này, tạo migration riêng, idempotent, có validation URL và test rollback/duplicate.

## 7. Bảo mật bắt buộc

Không lưu hoặc trả về:

```text
password
PAT
OAuth token
refresh token
SSH private key
credential-helper secret
raw subprocess environment
```

Giữ nguyên các guard đã PASS trong R41:

```text
Command::new("git")
args tách biệt
current_dir là canonical project root
không sh -c/bash -c
không custom shell command từ user
không overwrite .git/remote
không commit/push trong install
bounded subprocess output và timeout
```

`repository_url` trong database phải là canonical credential-free URL. Embedded credential phải bị từ chối trước persistence.

Mọi SELECT/INSERT/UPDATE/DELETE trên bảng mới phải bind `project_id` và kiểm tra project authorization trước filesystem mutation hoặc database mutation.

## 8. Tests bắt buộc cho R1

### Migration/database

```text
migration up tạo được bảng;
migration down xóa đúng bảng mới;
foreign key chặn project_id không tồn tại;
ON DELETE CASCADE hoạt động đúng;
project A không đọc/sửa row của project B;
transport/status allowlist được enforce;
secret fields không tồn tại trong schema.
```

### Repository/service

```text
upsert metadata theo project_id;
find theo project_id;
update status theo project_id;
row không tồn tại được tạo sau successful install;
remote failed không tạo remote_configured success;
dry-run không persist initialized state;
partial filesystem state được biểu diễn rõ;
legacy projects.git_repository_url không bị xóa;
```

### Real Git integration

Mở rộng `tests/git_service.rs` hoặc test riêng:

```text
install không remote tạo integration status initialized nếu database fixture hỗ trợ;
install với HTTPS canonical URL lưu đúng transport/url sau remote verify;
install với SSH canonical URL lưu đúng transport/url sau remote verify;
embedded credential bị reject và không persist;
remote add failure không lưu success;
second install không overwrite remote hoặc tạo duplicate row;
no commit/push side effect.
```

Không dùng direct SQL để giả lập thành công của Git install trong test acceptance. Có thể seed project fixture theo test convention, nhưng phải gọi production CLI/service path cho Git operation.

## 9. Validation cần thực hiện

Codex phải chạy và ghi riêng kết quả:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu migration/repository dùng database integration:

```bash
cargo test --test projects_api --no-fail-fast -- --test-threads=1
```

Report phải tách rõ:

```text
passed
failed
ignored
warnings đã tồn tại
migration evidence
local validation
remote CI exact SHA nếu có
```

Không biến targeted test thành claim full workspace PASS. Không claim remote CI nếu chưa chạy remote CI đúng commit SHA.

## 10. Không triển khai trong R1

```text
forgerust git commit
forgerust git push
force push
HTTPS credential acquisition
SSH agent authentication workflow
SSH config/known_hosts inspection
OAuth/device authorization
GitHub account/email verification flow
system Git installation
multiple remote UI
search Phase 4 parts 3/4
embedding/LLM/cross-language semantic search
```

Các phần trên cần contract, security review và acceptance riêng.

## 11. Acceptance decision cho R1

R1 chỉ được báo `PASS` khi có evidence cho toàn bộ nhóm sau:

```text
migration up/down chạy được;
metadata project-scoped được persistence sau successful Git operation;
legacy projects.git_repository_url vẫn tương thích;
partial/error state không bị ghi thành success;
project isolation được test;
không secret leakage;
R41 local Git behavior không bị regression;
unit/repository/real-Git tests pass;
validation output được ghi đầy đủ.
```

Nếu migration đã code nhưng chưa có integration evidence:

```text
Git metadata persistence: PARTIAL
```

Nếu chỉ có design mà chưa code:

```text
Git metadata persistence: NOT IMPLEMENTED
```

Không thay đổi `revision-41-rp.md` thành PASS cho phần migration cho đến khi Codex hoàn thành và tạo implementation report riêng.
