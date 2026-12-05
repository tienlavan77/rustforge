# Giai đoạn 4 — Revision 42
## Bổ sung thiết kế Git URL HTTPS/SSH và xác minh Git identity

> Ngày: 2026-12-03
>
> R42 bổ sung cho `revision-41.md`. Phạm vi là lựa chọn remote URL HTTPS/SSH và xác minh Git identity trước khi cho phép commit/push qua workflow ForgeRust.

## 1. Phân biệt ba loại identity

Không được gộp các khái niệm sau:

```text
Git commit identity
  user.name + user.email trong git config

Remote authentication
  HTTPS credential/token hoặc SSH key/agent

GitHub account identity
  username/account và email đã xác minh trong GitHub
```

`git config user.email` chỉ là metadata được ghi vào commit. Nó không chứng minh người dùng sở hữu email hoặc GitHub account. Muốn xác minh GitHub account/email phải có GitHub authentication/API hoặc một flow OAuth/device authorization được product chấp nhận.

`git install` có thể khởi tạo `.git`, nhưng không được tự xem local `user.email` là GitHub verification và không được tự push.

## 2. Remote URL được hỗ trợ

Hỗ trợ hai dạng chính:

### HTTPS

Ví dụ:

```text
https://github.com/owner/repository.git
```

Đặc điểm:

```text
cần credential helper, GitHub CLI credential hoặc token/provider được hệ điều hành quản lý
không nhận password/token trực tiếp trong command argument
không lưu token vào projects.git_repository_url
không log URL có userinfo/credential
```

Không chấp nhận mặc định URL có embedded credential:

```text
https://username:token@github.com/owner/repository.git
```

Nếu product bắt buộc hỗ trợ, phải parse, redact, không persist secret, và yêu cầu security approval riêng. Khuyến nghị từ chối.

### SSH

Ví dụ:

```text
git@github.com:owner/repository.git
ssh://git@github.com/owner/repository.git
```

Đặc điểm:

```text
sử dụng SSH agent hoặc key đã được người dùng cấu hình
không đọc/hiển thị private key
không nhận private key qua CLI
không tự tạo key hoặc upload key lên GitHub trong git install
host key verification phải giữ theo known_hosts/policy của hệ thống
```

Không cho phép `file://`, arbitrary local path, custom shell URL hoặc scheme không nằm trong allowlist nếu product chỉ quản lý GitHub remote.

## 3. URL parsing và repository scope

Tạo typed remote configuration, không truyền URL raw xuyên suốt hệ thống:

```rust
pub enum GitTransport {
    Https,
    Ssh,
}

pub struct GitRemote {
    pub name: String,
    pub transport: GitTransport,
    pub host: String,
    pub owner: String,
    pub repository: String,
    pub canonical_url: String,
}
```

Parser phải:

- giới hạn remote name;
- chấp nhận đúng HTTPS GitHub URL hoặc SSH GitHub URL theo policy;
- canonicalize host (`github.com` nếu chỉ hỗ trợ GitHub);
- validate owner/repository path;
- loại bỏ query/fragment không cần thiết;
- loại bỏ embedded credentials;
- không cho path traversal hoặc shell metacharacter có ý nghĩa ngoài URL parser;
- lưu canonical URL không có secret.

Nếu product cần GitLab/self-hosted Git sau này, mở provider enum/contract riêng; không silently treat mọi host như GitHub.

## 4. Xác minh transport/authentication

### 4.1 HTTPS

`git install` chỉ cấu hình remote, không bắt buộc network authentication nếu command không push. Khi có command `git verify` hoặc trước `git push`, dùng một flow explicit:

```text
validate canonical remote
-> kiểm tra credential provider đã cấu hình
-> chạy read-only verification phù hợp
-> map result thành authenticated/unauthenticated
```

Không gửi token qua log hoặc environment dump. Không kiểm tra bằng cách đưa token vào URL.

Nếu dùng GitHub CLI đã đăng nhập, có thể gọi credential/provider theo integration contract được chấp nhận; không đọc token từ file config để in ra hoặc lưu vào database.

### 4.2 SSH

Kiểm tra read-only bằng Git/SSH policy đã cấu hình:

```text
ssh-agent/key provider tồn tại
known_hosts/host verification hợp lệ
remote host đúng github.com
```

Không dùng:

```text
-o StrictHostKeyChecking=no
-o UserKnownHostsFile=/dev/null
```

trong production workflow để né host verification.

Không nhận `GIT_SSH_COMMAND` tùy ý từ user request. Nếu cần custom SSH command, phải có allowlist/configuration riêng và không cho shell injection.

### 4.3 Kết quả auth

Dùng status rõ ràng:

```text
transport_valid
transport_unsupported
credentials_not_configured
authenticated
unauthenticated
repository_not_found
permission_denied
host_verification_failed
verification_not_run
```

`remote configured` không đồng nghĩa `authenticated`; `authenticated` không đồng nghĩa `push permission` nếu chưa thử operation read-only phù hợp.

## 5. Git identity bắt buộc

Trước commit, ForgeRust phải kiểm tra identity effective trong đúng project:

```bash
git config --get user.name
git config --get user.email
```

Không chỉ đọc global config; phải xác định effective precedence:

```text
local .git/config
-> user config
-> system config
```

Không dùng `git config --global` từ command của project nếu chưa có explicit user-level command/confirmation.

Validation:

```text
user.name không rỗng
user.email không rỗng
email đúng format policy
email không chứa control characters
độ dài bounded
```

Nếu thiếu:

```text
identity_missing
```

và không cho commit/push workflow tiếp tục.

`git install` có thể chỉ báo identity missing, hoặc nhận explicit options/configure command:

```bash
forgerust git install --user-name "..." --user-email "..."
```

Nhưng nếu set identity, phải:

- hỏi confirmation trước khi ghi `.git/config`;
- mặc định dùng local config của project, không sửa global config;
- báo rõ giá trị sẽ được ghi (email không phải secret nhưng vẫn là user data);
- không tự xác nhận đó là GitHub account email.

## 6. GitHub username và email verification

### 6.1 Không suy ra từ local config

Không được kết luận:

```text
git user.name == GitHub username
user.email == GitHub account email
```

Hai giá trị có thể hoàn toàn khác nhau.

### 6.2 Flow xác minh được khuyến nghị

Nếu product bắt buộc xác minh GitHub account trước commit/push, dùng explicit GitHub authorization flow:

```text
user chọn GitHub provider
-> OAuth/device authorization hoặc GitHub CLI authenticated session
-> lấy account login/user id
-> lấy email qua provider scope phù hợp
-> user chọn email muốn dùng cho commit
-> kiểm tra email đã verified theo provider response
-> bind verified account/identity với project authorization
-> chỉ cho commit/push nếu policy đạt
```

Không yêu cầu người dùng paste GitHub password, personal access token hoặc private key vào CLI prompt.

### 6.3 Email policy

GitHub account có thể không expose email chính hoặc email có thể private. Policy phải hỗ trợ:

```text
verified public email
hoặc verified GitHub noreply email thuộc account
```

GitHub noreply email thường có dạng account-specific. Không hardcode pattern để tự suy ra verified ownership; phải lấy từ authenticated GitHub API/provider response.

Nếu không lấy được email verified:

```text
github_identity_verified = true
commit_email_verified = false
```

Không gộp thành một boolean duy nhất.

### 6.4 Commit identity verification status

Lưu/hiển thị metadata không chứa token:

```text
github_account_id hoặc login nếu policy cho phép
github_username
verified_email hoặc redacted email
email_verified_at
provider=github
verification_method=oauth|device|cli-session
```

Không lưu:

```text
OAuth token
PAT
refresh token
SSH private key
credential helper secret
```

Nếu lưu GitHub identity trong database, mọi record phải bind project/user authorization; không để project A đọc identity binding của project B.

## 7. Commit/push policy sau verification

### Install

`forgerust git install` chỉ:

```text
validate project root
initialize .git if absent
configure canonical remote if requested
optionally configure local Git identity
report identity/auth verification status
```

Không commit hoặc push.

### Commit

`forgerust git commit` chỉ được chạy nếu:

```text
project authorized
.git verified
user.name/user.email valid
identity policy đạt hoặc policy cho phép unverified local identity
message valid
user confirmation
```

Nếu product policy yêu cầu GitHub verification, phải kiểm tra verified binding trước commit. Nếu policy chỉ yêu cầu commit local, có thể cho commit với status cảnh báo và chặn push.

### Push

`forgerust git push` chỉ được chạy nếu:

```text
remote transport supported
remote authentication verified
GitHub account/repository authorization phù hợp
commit identity policy đạt
branch/remote explicit hoặc verified config
user confirmation
no force push mặc định
```

Push là external side effect; phải yêu cầu confirmation và report remote host/repository đã redact.

## 8. CLI contract bổ sung

Có thể tách command:

```bash
forgerust git install --remote <https-or-ssh-url> --yes
forgerust git identity status
forgerust git identity set --name "..." --email "..."
forgerust git github verify
forgerust git status
forgerust git commit --message "..."
forgerust git push --remote origin --branch main
```

Không nhất thiết triển khai tất cả cùng một revision. Tối thiểu R41/R42 nên triển khai:

```text
git install
identity status
```

`github verify`, `commit`, `push` cần plan/acceptance riêng vì liên quan credential và external side effects.

JSON status nên tách field:

```json
{
  "remote": {
    "transport": "ssh",
    "host": "github.com",
    "repository": "owner/repository",
    "configured": true,
    "authentication": "verification_not_run"
  },
  "git_identity": {
    "name_configured": true,
    "email_configured": true,
    "email_verified_with_github": false
  },
  "github_identity": {
    "verified": false,
    "username": null
  },
  "commit_allowed": false,
  "push_allowed": false
}
```

Không trả raw URL có credential hoặc token.

## 9. Tests bắt buộc

### URL/transport

```text
HTTPS GitHub URL accepted
SSH scp-like GitHub URL accepted
ssh:// GitHub URL accepted
embedded credential rejected
file:// rejected
unsupported host/scheme rejected
remote name validation
canonical owner/repository validation
```

### Identity

```text
missing local name/email
local identity configured
local config overrides global config correctly
invalid email rejected
identity set does not modify global config
GitHub verified email accepted
unverified/private/unavailable email handled explicitly
GitHub username is not inferred from user.name
```

### Authentication

```text
HTTPS credential unavailable
HTTPS auth success without token leakage
SSH agent unavailable
SSH host verification failure
SSH auth success
remote configured != authenticated
```

### Security/isolation

```text
project A cannot read/set project B identity binding
no token/password/private key in logs/output/errors/database
install never commits/pushes
push requires explicit confirmation
force push rejected by default
```

## 10. Kết luận R42

```text
HTTPS remote: hỗ trợ theo credential provider an toàn
SSH remote: hỗ trợ theo ssh-agent/known_hosts an toàn
Git user.name/email: bắt buộc kiểm tra trước commit policy
GitHub username/email verification: phải dùng authenticated GitHub/provider flow
local git config không phải bằng chứng GitHub verification
forgerust git install: init/config/status, không commit/push
```

R42 bổ sung cho R41 và chưa phải implementation report:

```text
Git HTTPS/SSH design: READY FOR IMPLEMENTATION
Git identity verification design: READY FOR IMPLEMENTATION
GitHub account verification: SEPARATE AUTHENTICATED FLOW REQUIRED
commit/push: separate external-side-effect commands
```
