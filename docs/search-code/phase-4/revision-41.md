# Giai đoạn 4 — Revision 41
## Hướng dẫn code `forgerust git install` cho project được ForgeRust quản lý

> Ngày: 2026-12-03
>
> Phạm vi: cho phép project đã được ForgeRust đăng ký nhưng chưa có `.git` được khởi tạo Git metadata để người dùng có thể commit và push về repository sau đó.
>
> Đây là hướng dẫn implementation. R41 chưa claim capability đã code hoặc đã nghiệm thu.

## 1. Mục tiêu và cách hiểu command

Thêm CLI command user-facing:

```bash
forgerust git install
```

Có thể hỗ trợ project explicit:

```bash
forgerust git install --project-id <id>
```

Command này chỉ làm nhiệm vụ **khởi tạo Git cho project root**:

```text
project đã đăng ký trong ForgeRust
-> xác minh project root
-> kiểm tra git executable
-> kiểm tra .git hiện tại
-> chạy git init an toàn trong project root
-> cấu hình remote/branch tùy option đã được user chỉ định
-> trả status/evidence
```

`git install` **không tự động**:

```text
git add -A
git commit
git push
git clone
git pull
git reset --hard
git clean
git checkout
xóa hoặc ghi đè .git hiện có
```

Commit và push phải là các command riêng, có confirmation và acceptance riêng. `git install` không được gửi credential hoặc gọi remote network nếu user không yêu cầu.

## 2. CLI contract đề xuất

### 2.1 Command shape

Có thể mở rộng `CliCommand` bằng group `Git`:

```rust
Git {
    command: GitCommand,
}
```

và:

```rust
pub enum GitCommand {
    Install {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long = "remote")]
        remote: Option<String>,
        #[arg(long, default_value = "origin")]
        remote_name: String,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        inspect_user_ssh: bool,
        #[arg(long)]
        verify_remote: bool,
        #[arg(long = "user-name")]
        user_name: Option<String>,
        #[arg(long = "user-email")]
        user_email: Option<String>,
    },
}
```

Tên option có thể điều chỉnh theo convention hiện tại, nhưng phải giữ semantics:

```text
project_id: chọn project đã đăng ký
remote: optional; chỉ HTTPS hoặc SSH theo allowlist
remote_name: bounded và validate
branch: optional; chỉ set khi user chỉ định
json: output machine-readable
dry_run: không mutate filesystem
ys: xác nhận thao tác tạo/cấu hình .git nếu policy yêu cầu
inspect_user_ssh: explicit consent để đọc tối thiểu $HOME/.ssh/config và known_hosts
verify_remote: chạy read-only remote verification, không commit/push
user_name: Git commit identity local của project
user_email: Git commit identity local của project
```

Trong code phải đặt tên field là `yes`, không dùng typo `ys`; dòng trên chỉ mô tả shorthand không được dùng trong API. Không dùng bool positional hoặc option mơ hồ cho các mode khác nhau. Nếu command sau này có nhiều policy, dùng enum/subcommand thay vì thêm nhiều boolean không giải thích được.

### 2.2 Wizard nhập và kiểm tra dữ liệu

`forgerust git install` phải hoạt động như một preflight wizard, không chạy tiếp khi một bước bắt buộc thất bại:

```text
user nhập dữ liệu
-> ForgeRust validate dữ liệu
-> kiểm tra thành công mới sang bước tiếp
-> lỗi thì báo nguyên nhân + hướng dẫn sửa
-> dừng, không chạy bước sau
```

Dữ liệu interactive tối thiểu:

```text
project/current project
remote URL: HTTPS hoặc SSH
remote name: mặc định origin
Git commit user.name
Git commit user.email
branch: optional
```

Các bước kiểm tra:

```text
1. resolve project và canonical root
2. kiểm tra git executable
3. parse/validate remote URL
4. nếu SSH và user đã consent: kiểm tra tối thiểu ~/.ssh/config, ~/.ssh/known_hosts và ssh-agent
5. nếu HTTPS: kiểm tra credential provider/read-only verification khi user yêu cầu
6. kiểm tra Git user.name/user.email
7. verify remote read-only nếu --verify-remote
8. hỏi confirmation cuối cùng
9. git init/configure local .git
10. verify final state
```

Host SSH config nằm ngoài project root, vì vậy chỉ được đọc qua một `HostIntegrationService` read-only và phải có opt-in:

```text
--inspect-user-ssh
```

Không dùng `FileService` project để truy cập ngược ra `$HOME`. Không đọc private key, không sửa `~/.ssh/config`, `~/.ssh/known_hosts`, global git config hoặc system files. Không yêu cầu system password cho inspection; nếu user config không đọc được thì trả `permission_denied` và dừng.

Remote URL được hỗ trợ:

```text
HTTPS: https://github.com/owner/repository.git
SSH: git@github.com:owner/repository.git
SSH: ssh://git@github.com/owner/repository.git
```

Không chấp nhận mặc định:

```text
https://user:token@github.com/owner/repository.git
file://...
local arbitrary path
unsupported scheme/host
```

Git `user.name` và `user.email` là commit metadata, không phải bằng chứng GitHub username/email. Nếu product yêu cầu GitHub verification, phải dùng authenticated GitHub/OAuth/device/GitHub CLI flow riêng; không yêu cầu user nhập password, PAT, OAuth token hoặc private key vào ForgeRust.

Khi lỗi, output phải có:

```text
step
status
nguyên nhân
hướng dẫn khắc phục
next action: command stopped
```

Ví dụ:

```text
[FAILED] Git executable not found.
Install Git manually with the package manager for your OS, then run this command again.
No project files were changed.
```

```text
[FAILED] SSH authentication was not verified.
Check ~/.ssh/config, load the approved key into ssh-agent, verify known_hosts, then retry.
ForgeRust did not read or modify the private key.
Command stopped.
```

`git install` không tự động `git add`, `commit`, `push`, không tự cài system Git và không tự nâng quyền bằng `sudo`.

### 2.3 UX bắt buộc

Khi project root chưa có `.git`:

```text
Project: <id/name>
Root: <canonical root>
Git status: not initialized
Action: initialize repository metadata only
```

Nếu không có `--yes` và command chạy interactive, hỏi confirmation trước khi tạo `.git`. Nếu non-interactive mà thiếu `--yes`, trả lỗi rõ ràng và không mutate.

Nếu đã có `.git`:

```text
không chạy git init lần nữa
không ghi đè
trả status already_initialized
exit success nếu trạng thái hợp lệ
```

Nếu `.git` là file git worktree pointer, phải nhận diện riêng và không coi là thư mục chưa init. Không tự sửa worktree.

JSON response nên có:

```json
{
  "project_id": 1,
  "root": "/verified/project/root",
  "status": "initialized",
  "git_dir": ".git",
  "remote_configured": false,
  "remote_name": null,
  "branch": null,
  "mutated": true
}
```

Không đưa credential, access token, password, SSH private key, environment secret hoặc raw command line có secret vào output/log.

## 3. Project và filesystem boundary

### 3.1 Resolve project

Dùng cùng logic đã có của project CLI:

```text
--project-id -> database project row
không có project-id -> current directory -> canonical root -> project row
```

Bắt buộc:

- project tồn tại;
- project active/authorized theo CLI policy hiện tại;
- root path canonical và tồn tại;
- current directory nếu dùng implicit selection phải nằm đúng project root contract;
- không cho input path override database `root_path`;
- mọi database query bind `project_id` hoặc project identity đã resolve.

Không nhận một arbitrary `--path` để init Git ngoài project root. Nếu product cần path option sau này, đó phải là command contract mới với root-confinement test.

### 3.2 Dùng FileService làm boundary

Git metadata là filesystem mutation đặc biệt, nhưng vẫn phải đi qua một service boundary rõ ràng, không để CLI tự ghép path và chạy command tùy ý.

Đề xuất thêm domain service:

```text
src/modules/git/service.rs
src/modules/git/error.rs
src/modules/git/model.rs
```

Service nhận verified project scope/root:

```rust
GitService::install(project_scope, options)
```

Không truyền raw path từ CLI xuống subprocess mà chưa được resolve từ project record.

`FileService`/path policy phải cung cấp hoặc được dùng để bảo đảm:

```text
root = canonical project root
.git candidate = root.join(".git")
.git không phải path traversal/symlink escape
không mutate parent hoặc sibling directory
```

Không theo symlink ra ngoài root. Nếu root itself là symlink, dùng canonical root đã được project validation chấp nhận và ghi rõ policy.

### 3.3 Không ghi metadata ForgeRust sai thời điểm

`git init` thành công không có nghĩa index/worker đã cập nhật. Nếu project metadata có `git_repository_url`, chỉ cập nhật database khi remote thực sự được cấu hình thành công; không ghi remote URL chỉ vì user truyền option.

Nếu `.git` được tạo nhưng bước remote/branch sau đó thất bại:

```text
không báo toàn bộ command thành công
trả partial/error evidence
không xóa .git tự động để rollback giả
ghi rõ user cần chạy status hoặc hoàn tất cấu hình
```

Không dùng transaction database để giả vờ rollback filesystem. Nếu cần atomic multi-step workflow, ghi state/result rõ ràng và thiết kế compensation riêng.

### 3.4 Nơi lưu dữ liệu Git của project

Dữ liệu Git phải được chia theo ownership và độ nhạy cảm:

#### A. Git repository metadata — trong project root

```text
/project/root/.git/
```

Đây là nơi Git lưu:

```text
HEAD
config
objects/
refs/
index
hooks/
logs/
```

ForgeRust phải để Git tự quản lý `.git`. Không tự parse/ghi các file nội bộ nếu không có production contract rõ ràng. `git init` và các lệnh Git phải chạy với:

```text
current_dir = canonical verified project root
```

`.git/config` có thể chứa:

```text
remote URL không có credential
local branch configuration
project-local user.name/user.email nếu user yêu cầu
```

Không được để `.git/config` chứa token/password/embedded credential URL. Nếu phát hiện remote URL có secret, phải redact hoặc từ chối.

#### B. ForgeRust project metadata — database ForgeRust

Các metadata không bí mật liên quan đến Git có thể lưu trong database theo `project_id`, ví dụ:

```text
project_id
git_repository_url canonical, không credential
git_remote_name
git_transport: https|ssh
git_default_branch nếu đã được user xác nhận
git_install_status
git_last_verified_at
git_authentication_status không chứa credential
git_identity_status
github_account_id/login nếu user đã authorize và policy cho phép
github_email_verification_status
git_config_schema_version
```

Mọi SELECT/INSERT/UPDATE/DELETE phải bind `project_id`. Không dùng repository URL làm authorization grant. Không lưu:

```text
system password
GitHub password
PAT/OAuth/refresh token
SSH private key
credential helper secret
raw subprocess environment
```

Nếu chưa có schema/contract cho các field này, R41 chỉ được ghi metadata vào local `.git/config` theo Git behavior hiện tại; không tự thêm migration speculative.

#### C. Host user configuration — ngoài project, không thuộc project data

Git/SSH có thể sử dụng cấu hình của user tại:

```text
$HOME/.gitconfig
$HOME/.config/git/config
$HOME/.ssh/config
$HOME/.ssh/known_hosts
SSH agent
credential provider
```

Các file này vẫn thuộc host user, không được copy vào project hoặc database. ForgeRust chỉ đọc tối thiểu, read-only và có explicit consent khi cần inspect SSH. Không đọc private key và không sửa global Git/SSH config trong `git install`.

Nếu project được chuyển sang máy khác:

```text
.project files + .git -> đi cùng project nếu user copy/clone
host SSH keys/config -> không đi theo project
ForgeRust DB metadata -> không chứa credential
```

Vì vậy project có thể được commit/push an toàn mà không đóng gói private key hoặc system credential vào repository.

## 4. Git executable boundary

### 4.1 Kiểm tra Git

Resolve executable an toàn:

```text
kiểm tra git có trong PATH
chạy git --version bằng Command::new("git")
không dùng shell = true
không dùng sh -c / bash -c
không nối input user vào một command string
```

Nếu Git không được cài trên host:

```text
trả lỗi git_not_available
nêu cách cài Git theo OS/documentation
không tự sudo apt/yum/brew
không tải và chạy installer từ network
```

`forgerust git install` có nghĩa là cài Git metadata vào project, không phải tự ý cài system package Git. Nếu product muốn bootstrap system Git, đó là capability khác cần privilege/security design riêng.

### 4.2 Chạy subprocess

Dùng `std::process::Command` hoặc async equivalent với args tách biệt:

```rust
Command::new("git")
    .current_dir(verified_root)
    .args(["init", "--quiet"])
```

Bắt buộc:

- `current_dir` là canonical project root;
- không truyền password/token trong args;
- không log toàn bộ environment;
- capture stdout/stderr bounded;
- timeout subprocess;
- không để child process sống vô hạn;
- map exit code/non-zero stderr thành typed error;
- log command name/subcommand và project_id, không log secret/raw source.

Nếu hỗ trợ remote URL, validate format trước khi gọi Git. Không coi URL là trusted chỉ vì bắt đầu bằng `https://`; cần policy cho HTTPS/SSH/file URL và phải chặn local path/`file://` nếu không được product cho phép.

Remote URL không được dùng để thực thi hook, credential helper hoặc arbitrary shell. Git có thể gọi external helpers theo môi trường; cần chốt policy:

```text
không nhận custom GIT_EXEC_PATH/GIT_SSH_COMMAND từ request
không ghi secret vào remote URL
không chạy push trong install
```

## 5. `git init` workflow

### 5.1 Preflight

Trước mutation:

```text
resolve project
verify root
check git executable
inspect root/.git with lstat/metadata
validate remote_name/branch/remote URL options
check dry_run/confirmation
```

Nếu `.git` đã tồn tại:

```text
status = already_initialized
không mutate
```

Nếu `.git` không tồn tại:

```text
status = ready_to_initialize
```

Không follow một `.git` symlink đến ngoài root. Tùy policy, từ chối symlink `.git` với lỗi explicit.

### 5.2 Initialize

Chỉ chạy:

```text
git init --quiet
```

với `current_dir = verified_root`.

Sau khi command thành công, verify bằng Git, không chỉ kiểm tra exit code:

```text
git rev-parse --show-toplevel

git rev-parse --git-dir
```

Kết quả phải chứng minh:

```text
show-toplevel == canonical project root
.git directory/pointer thuộc project root contract
```

Nếu verify thất bại, status là failed/partial; không claim initialized hoàn chỉnh.

### 5.3 Remote tùy chọn

Nếu user truyền `--remote`:

1. validate remote URL và remote name;
2. chạy `git remote add <name> <url>` bằng args tách biệt;
3. verify `git remote get-url <name>`;
4. chỉ sau verify mới trả `remote_configured=true`;
5. không push.

Nếu remote name đã tồn tại:

```text
không tự overwrite
trả conflict
yêu cầu command riêng có confirmation nếu muốn đổi remote
```

Nếu remote add thất bại sau khi init thành công, trả:

```text
initialized=true
remote_configured=false
status=partial
```

Không xóa `.git` để che lỗi remote.

### 5.4 Branch tùy chọn

Nếu user truyền `--branch`, validate branch name và cấu hình init branch chỉ qua Git args/policy hỗ trợ. Không checkout remote hoặc fetch trong install.

Không dùng branch name raw trong shell. Nếu Git version không hỗ trợ option cần thiết, trả typed unsupported/version error.

## 6. Commit và push — tách command, không gộp vào install

Sau `git install`, người dùng có thể dùng Git trực tiếp hoặc command ForgeRust riêng trong tương lai:

```text
forgerust git status
forgerust git commit --message "..."
forgerust git push --remote origin --branch main
```

R41 chỉ thiết kế `git install`; không tự thêm commit/push nếu chưa có product contract.

Nếu sau này triển khai commit/push:

### Commit

- phải hiển thị staged/unstaged/untracked summary;
- không tự `git add -A` nếu không có explicit `--all` và confirmation;
- message phải bounded, không chứa secret theo validation policy;
- commit chỉ chạy khi user xác nhận;
- verify commit SHA sau khi thành công;
- không log diff/source content mặc định.

### Push

- remote và branch phải explicit hoặc resolve từ verified local config;
- không nhận token/password trên command line;
- dùng credential manager/SSH agent/OS credential provider;
- hiển thị remote host/repo đã redact, không hiển thị credential;
- yêu cầu confirmation vì đây là external side effect;
- timeout và bounded output;
- không force push mặc định;
- `--force`, `--force-with-lease`, delete branch là commands/policies riêng;
- verify exit status và ghi commit/ref evidence.

## 7. Error model

Tạo typed errors, không trả một chuỗi chung chung:

```text
GitNotAvailable
ProjectNotFound
ProjectRootMissing
ProjectRootNotCanonical
GitMetadataAlreadyExists
GitMetadataSymlinkRejected
GitExecutableFailed { operation, code, stderr_redacted }
GitExecutableTimedOut { operation }
InvalidRemoteName
InvalidRemoteUrl
RemoteAlreadyExists
GitInitializationPartiallyCompleted
ConfirmationRequired
PermissionDenied
```

Error phải có context:

```text
project_id
operation
root nếu không nhạy cảm
exit code
stderr đã redact
```

Không đưa token/password/credential helper output vào error. Không nuốt lỗi `git init` hoặc remote add để trả success.

## 8. Database metadata và authorization

Nếu cập nhật `projects.git_repository_url`:

- mọi update bind `project_id`;
- chỉ update sau khi `git remote add` và verify thành công;
- không ghi credential vào database;
- không tự cấp quyền push;
- không coi repository URL là authorization grant;
- không cho một project đọc/sửa `.git` của project khác;
- ghi audit event nếu application đã có audit convention.

Nếu project inactive hoặc caller không có quyền quản lý project:

```text
reject trước filesystem mutation
```

CLI local vẫn phải giữ project scope; không dùng `--project-id` để vượt quyền hoặc root contract.

## 9. Tests bắt buộc

### 9.1 Unit/service tests

```text
Git executable missing -> typed error, no filesystem mutation
.git absent + dry_run -> no mutation
.git absent + confirmation -> init success
.git directory exists -> already_initialized, idempotent
.git file worktree pointer -> detected, no overwrite
.git symlink outside root -> rejected
root missing -> rejected
path traversal/project mismatch -> rejected
invalid remote name/URL -> rejected before subprocess
remote exists -> conflict, no overwrite
remote add fails after init -> partial result, no fake success
non-zero git init -> failed result, stderr redacted/bounded
timeout -> typed timeout, child handled
project A cannot operate on project B root
```

### 9.2 Integration tests với real Git

Chỉ chạy nếu `git --version` available:

```text
temporary project root registered through normal project service
no .git initially
forgerust git install --project-id ... --yes
assert .git exists under verified root
assert git rev-parse --show-toplevel matches root
assert second install is idempotent
assert remote add and get-url are correct when remote option provided
assert no commit/push occurred automatically
```

Không dùng direct filesystem path ngoài `FileService`/approved Git service boundary để bypass root policy.

### 9.3 CLI tests

```text
parse forgerust git install
parse --project-id
parse --remote/--remote-name/--branch
parse --dry-run/--yes/--json
unknown/unsafe option rejected
```

Test output:

```text
text output stable
JSON output schema stable
secret-free
```

## 10. Validation

Vì đây là CLI/filesystem/subprocess change, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu command dùng project database/FileService:

```bash
cargo test --test projects_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
```

Nếu thay đổi ảnh hưởng code-index watcher/indexing thì chạy thêm:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
./scripts/validate-search-phase3.sh
```

Phải report riêng:

```text
passed
failed
ignored
local validation
remote CI exact SHA nếu release evidence yêu cầu
```

## 11. Review gates theo ForgeRust skills

### Must fix

- chạy Git từ arbitrary current directory thay vì verified project root;
- shell command injection qua remote/branch/message/path;
- follow `.git` symlink ra ngoài project root;
- project A thao tác `.git` của project B;
- credential/token/password trong args, logs, JSON, database hoặc error;
- tự động push/force push trong `git install`;
- overwrite remote hoặc `.git` hiện có không có explicit confirmation;
- báo success khi `git init`/remote add thất bại;
- update database metadata trước khi filesystem/Git operation verify thành công;
- unbounded subprocess output/timeout;
- bypass authorization/project scope.

### Should fix

- không idempotent khi `.git` đã tồn tại;
- không verify `git rev-parse` sau init;
- không tách partial initialization state;
- không có dry-run/confirmation cho filesystem mutation;
- không có test real Git khi environment support;
- error thiếu operation/project/stage context.

### Consider

- JSON schema chưa ổn định;
- thiếu audit event theo convention hiện tại;
- branch/remote validation policy chưa document đầy đủ;
- command quá rộng, gộp install/commit/push thay vì tách lifecycle.

## 12. Deliverables đề xuất

```text
src/cli/command.rs
  -> Git/GitCommand::Install CLI contract

src/cli/dispatcher.rs
  -> dispatch Git command

src/cli/commands/git.rs
  -> CLI adapter, project resolution, output

src/modules/git/mod.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/service.rs
  -> verified root, subprocess, init/remote status

tests/git_cli.rs
  -> parser and CLI behavior

tests/git_service.rs
  -> real Git temp-root integration and security boundaries
```

Tên module có thể điều chỉnh theo codebase, nhưng không nhúng Git subprocess logic trực tiếp vào `src/cli/commands/project.rs` quá mức khiến boundary khó test.

## 13. Acceptance decision cho R41

R41 là code guidance, chưa phải implementation report:

```text
Git install design: READY FOR IMPLEMENTATION
forgerust git install: NOT IMPLEMENTED IN R41
commit/push automation: OUT OF R41 SCOPE
system Git package installation: OUT OF SCOPE
search-code Phase 4 parts 3/4: unchanged
semantic Phase 4 part 5: deferred
```

Chỉ claim `git install PASS` sau khi production path, real Git integration tests, root/authorization guards, idempotency, redaction và exact validation evidence đều có.

## 14. Quyết định đã được phê duyệt — database Git metadata

> Ngày phê duyệt: 2026-12-03
>
> Quyết định này là implementation instruction cho Codex.

Đã chấp thuận thiết kế sau:

```text
Tạo migration mới.
Tạo bảng riêng project_git_integrations.
Không sửa trực tiếp database.
Không sửa migration cũ đã có.
Giữ projects.git_repository_url để backward compatibility trong giai đoạn chuyển tiếp.
Không lưu credential hoặc secret.
```

### 14.1 Vì sao không thêm toàn bộ field vào `projects`

`projects.git_repository_url` hiện tại phải được giữ vì project model/repository/API đang sử dụng nó. Tuy nhiên Git integration có lifecycle riêng: transport, remote, trạng thái khởi tạo, xác minh và identity. Không thêm hàng loạt cột Git vào `projects`.

Bảng riêng giúp:

```text
project scope rõ ràng;
foreign key và cascade rõ ràng;
mở rộng nhiều remote sau này;
không trộn project metadata với Git lifecycle;
không đưa credential vào project record.
```

### 14.2 Migration bắt buộc

Tạo migration timestamp mới, không sửa migration đã chạy, ví dụ:

```text
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
```

Tên timestamp phải kiểm tra không trùng migration hiện có trước khi tạo file.

Migration `up` phải tạo bảng project-scoped với các field không bí mật tối thiểu:

```text
project_id BIGINT UNSIGNED PRIMARY KEY
remote_name VARCHAR(64) NOT NULL DEFAULT 'origin'
repository_url VARCHAR(500) NULL
transport VARCHAR(16) NULL
default_branch VARCHAR(255) NULL
install_status VARCHAR(32) NOT NULL DEFAULT 'not_initialized'
authentication_status VARCHAR(32) NOT NULL DEFAULT 'not_checked'
identity_status VARCHAR(32) NOT NULL DEFAULT 'not_checked'
github_account_id VARCHAR(128) NULL
github_username VARCHAR(255) NULL
github_email_verification_status VARCHAR(32) NOT NULL DEFAULT 'not_checked'
last_verified_at TIMESTAMP(6) NULL
created_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6)
updated_at TIMESTAMP(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6)
```

Yêu cầu schema:

```text
PRIMARY KEY (project_id)
FOREIGN KEY project_id REFERENCES projects(id) ON DELETE CASCADE
transport chỉ NULL/https/ssh theo khả năng MariaDB version
repository_url chỉ canonical URL không credential
không có password/token/PAT/OAuth/refresh token/private key/credential secret
```

Nếu MariaDB/CI không hỗ trợ `CHECK` theo cách đang dùng trong repository, enforce allowlist ở Rust và dùng migration tương thích với DB version; không claim DB constraint nếu chưa kiểm chứng.

Migration `down` chỉ drop bảng mới. Không drop hoặc thay đổi `projects.git_repository_url` trong migration đầu tiên.

### 14.3 Tương thích `projects.git_repository_url`

Trong implementation đầu tiên:

```text
đọc legacy URL nếu bảng integration chưa có row;
ghi row integration sau khi Git remote add + verify thành công;
không ghi URL user nhập vào database trước khi operation thành công;
không xóa legacy column;
```

Không cần data backfill tự động trong cùng migration nếu chưa có migration/repository contract rõ ràng. Nếu Codex triển khai backfill, phải là migration riêng, idempotent, chỉ copy URL hợp lệ đã redact và phải có test.

## 15. Handoff implementation cho Codex

Codex được phép triển khai production code theo R41/R42 và quyết định database ở mục 14.

Phạm vi implementation tối thiểu:

```text
1. migration up/down cho project_git_integrations;
2. src/modules/git/{mod,model,repository,error,service}.rs theo convention hiện tại;
3. CliCommand::Git và GitCommand::Install;
4. dispatcher và CLI adapter riêng, không nhúng Git logic vào project.rs quá mức;
5. project resolution theo project_id/current canonical root hiện có;
6. typed remote parser cho HTTPS/SSH GitHub allowlist;
7. git init/remote add/verify bằng Command::new, không shell;
8. local identity validation, không suy ra GitHub verification;
9. persist non-secret metadata sau operation thành công;
10. unit, CLI và real-Git integration tests;
11. report validation, phân biệt passed/failed/ignored.
```

Không triển khai trong task này:

```text
commit
push
force push
OAuth/device flow/GitHub token storage
system Git installation
SSH private-key reading/generation/upload
embedding/LLM/cross-language semantic search
Phase 4 parts 3/4 search cursor/cache
```

### 15.1 Quy tắc persistence

`project_git_integrations` chỉ được cập nhật theo thứ tự:

```text
resolve + authorize project
-> validate root and Git input
-> git init/remote/config operation
-> verify final Git state
-> persist non-secret status/metadata
```

Nếu filesystem operation thành công một phần:

```text
status = partial
không rollback giả bằng cách xóa .git
không ghi success đầy đủ vào database
báo rõ bước remediation cho user
```

Mọi query/mutation Git repository phải nhận `project_id`; không dùng repository URL làm scope hoặc authorization.

### 15.2 Acceptance bắt buộc trước khi báo hoàn tất

```text
migration up/down kiểm tra được;
project không thể đọc/sửa Git metadata của project khác;
remote HTTPS hợp lệ được chấp nhận;
SSH scp-like và ssh:// hợp lệ được chấp nhận;
embedded credential/file:///host không cho phép bị từ chối;
.git thiếu thì init trong đúng canonical root;
.git directory/file/symlink được phân loại an toàn;
remote hiện có không bị overwrite;
remote add lỗi trả partial/error, không fake success;
identity local thiếu/invalid trả status rõ ràng;
không commit/push trong git install;
không secret trong output/log/error/database;
second install idempotent;
CLI output text/JSON ổn định;
cargo fmt --check;
cargo check --all-targets;
cargo test --all-targets --no-fail-fast -- --test-threads=1;
```

Chỉ sau khi các acceptance trên có evidence mới cập nhật mục 13 từ `NOT IMPLEMENTED` thành trạng thái đã triển khai. R41/R42 là design contract; test PASS không được suy ra chỉ từ việc code compile.
