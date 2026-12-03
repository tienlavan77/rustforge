# Revision 37 — Review security audit của Codex theo ForgeRust skills

Ngày thực hiện: 2026-12-03

## 1. Phạm vi

Đã đọc và đối chiếu:

```text
docs/search-code/phase-4/revision-36-rp.md
```

Đã kiểm tra thay đổi skill/audit:

```text
docs/audits/security.md
.agents/skills/forgerust-coder/SKILL.md
.agents/skills/forgerust-coder/references/forgerust-invariants.md
.agents/skills/forgerust-coder/references/review-rubric.md
.agents/skills/rust-best-practices/SKILL.md
.agents/skills/rust-review/SKILL.md
```

Đã đối chiếu với các skill hiện hành:

```text
.agents/skills/forgerust-coder/SKILL.md
.agents/skills/forgerust-coder/references/forgerust-invariants.md
.agents/skills/forgerust-coder/references/review-rubric.md
.agents/skills/rust-best-practices/SKILL.md
.agents/skills/rust-review/SKILL.md
```

Thay đổi được kiểm tra là skill/documentation-only. Không có production Rust, test, migration, worker, parser, search hoặc MCP code mới được sửa trong working tree của lần review này.

## 2. Audit của Codex có phù hợp với skill không?

### 2.1 `rust-review` — PASS

`docs/audits/security.md` phù hợp với workflow review ở các điểm chính:

- xác định rõ phạm vi user/authentication, token, middleware, migration và test liên quan;
- ghi trạng thái `audit read-only`, không giả vờ đã remediation;
- phân loại severity `HIGH` và `MEDIUM`;
- mỗi finding có vị trí file/line cụ thể;
- mô tả failure scenario theo chuỗi input/state và consequence;
- đưa ra remediation nhỏ nhất ở mức thiết kế/code/test;
- phân biệt test service trực tiếp với HTTP integration test cần thiết;
- có danh sách điểm đang làm đúng;
- có thứ tự remediation và validation commands;
- không claim rằng finding đã được sửa.

Các điểm này phù hợp với yêu cầu của `rust-review` về location, failure scenario, rule impact, minimal fix và report thay vì rewrite.

### 2.2 `forgerust-coder` và ForgeRust invariants — PASS trong phạm vi audit

Tài liệu giữ được các nguyên tắc phù hợp:

- không đưa SQL injection claim nếu không có query evidence; tài liệu ghi rõ auth queries dùng parameter binding;
- giữ transaction/row-lock concern trong refresh rotation;
- không đề xuất bypass project/authorization boundary;
- không đưa secret hoặc raw password vào report;
- nhận diện đúng sự khác nhau giữa request handler, service, repository, middleware và migration;
- yêu cầu HTTP integration test thay vì chỉ dựa vào unit/service fixture khi bug nằm ở adapter flow;
- validation được ghi là việc cần chạy sau remediation, không phải kết quả đã chạy.

Tuy nhiên, các ForgeRust graph/index invariants không phải trọng tâm của auth audit này; không cần ép thêm relation/publication nội dung không liên quan.

### 2.3 `rust-best-practices` — phù hợp một phần nhưng không phải skill chính

Audit có các điểm phù hợp với Rust best practices:

- error/transaction flow được mô tả theo behavior;
- concurrency và blocking Argon2 được nhận diện;
- validation và test behavior được nêu rõ;
- không yêu cầu generic abstraction hoặc thay đổi speculative.

Nhưng đây là security audit tài liệu, không phải Rust implementation review. Vì vậy chưa thể kết luận về ownership, borrow, panic, async lock guard hoặc API idiom của code thật chỉ từ tài liệu này.

## 3. Findings về tài liệu Codex

### Không có Must fix trong tài liệu audit

Không phát hiện secret leakage, direct relation SQL, project-scope bypass, claim production fix giả hoặc thay đổi production code trá hình.

### Không có Should fix bắt buộc

Tài liệu đã có đủ:

```text
severity
location
failure scenario
impact
remediation
validation follow-up
```

### Consider — cần xác minh findings bằng code trước remediation

```text
docs/audits/security.md:11-20
```

Tài liệu đang ghi các vấn đề ở mức audit finding, nhưng lần kiểm tra này chưa mở toàn bộ source auth để independently reproduce từng finding. Vì vậy trạng thái chính xác là:

```text
security findings: recorded for remediation
security findings: not marked fixed
security findings: source-level reproduction still required before implementation
```

Không được dùng tài liệu audit này làm bằng chứng rằng refresh-token reuse, Argon2 DoS, inactive refresh, logout invalidation hoặc admin provisioning đã được sửa.

## 4. Hướng dẫn code tiếp sau audit

R37 không nên sửa production auth code ngay chỉ dựa vào audit document. Trước mỗi remediation, làm theo thứ tự:

### Bước 1 — Reproduce HIGH findings

#### Refresh-token reuse

Đọc và kiểm tra production path:

```text
src/modules/auth/service.rs
src/modules/auth/refresh_service.rs
src/modules/auth/repository.rs
src/modules/auth/handlers/routes liên quan
```

Acceptance bắt buộc:

```text
rotate R1 -> R2
reuse R1 qua POST /api/auth/refresh
response = 401
family của R1/R2 bị revoke
R2 không refresh được
```

Không chỉ gọi `RefreshTokenService::rotate()` trực tiếp nếu bug nằm ở HTTP flow. Trước khi sửa, thêm reproduction test qua adapter hiện tại nếu test harness hỗ trợ.

#### Argon2 resource exhaustion

Xác minh:

```text
hash/verify có chạy trên async executor không
có semaphore/concurrency cap không
request body/password length có bound không
login/register/refresh có rate limit hoặc abuse control không
```

Không thêm `spawn_blocking` đơn độc mà không giới hạn concurrency; nếu không có cap, attacker vẫn có thể tạo quá nhiều blocking jobs.

### Bước 2 — Reproduce MEDIUM findings

Kiểm tra bằng source và integration test:

```text
inactive user không thể refresh
logout contract đối với access JWT cũ
middleware dùng cùng verifier và leeway policy
username-not-found và wrong-password timing behavior
admin bootstrap không phụ thuộc username public
```

Đặc biệt phải phân biệt:

```text
refresh token revoke
access token revoke
access token hết hạn tự nhiên
```

Không gọi logout “immediate invalidation” nếu contract sản phẩm chưa yêu cầu cơ chế denylist hoặc `tokens_valid_after`.

### Bước 3 — Implement theo production boundary

Khi đã có reproduction được xác nhận:

- giữ transaction và `SELECT ... FOR UPDATE` cho refresh rotation;
- gộp validate/rotate/reuse detection trong một flow atomic phù hợp;
- kiểm tra `users.is_active` trong refresh transaction;
- revoke session phù hợp khi deactivate/password change nếu contract yêu cầu;
- dùng một verifier JWT chung thay vì copy validation logic;
- đặt password length bounds và concurrency/rate limits ở boundary phù hợp;
- không log raw credentials;
- không đưa admin password hash cố định vào migration mới;
- không thay đổi auth semantics âm thầm nếu chưa có acceptance test.

### Bước 4 — Validation sau code change

Nếu Codex sửa auth production code, bắt buộc chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test db010_auth --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Và phải thêm/chạy test tương ứng cho:

```text
HTTP refresh-token reuse và family revocation
inactive user refresh rejection
logout/access-token contract
JWT expiration leeway
password length limits
Argon2 concurrency/rate limiting
username timing mitigation nếu policy yêu cầu
admin bootstrap không phụ thuộc username public
```

Không ghi PASS nếu test bị `ignored`, chỉ chạy service fixture, hoặc chưa chạy HTTP/production path cần thiết.

## 5. Validation và giới hạn evidence

Skill frontmatter và layout đã được kiểm tra thủ công. Validator chuyên biệt của skill-creator chưa chạy được vì môi trường Python thiếu module `yaml`; đây là giới hạn công cụ, không phải bằng chứng skill không hợp lệ.

Không chạy Rust suite cho R37 vì revision chỉ cập nhật skill/documentation và không sửa code/test/migration. Không claim remote CI mới.

## 6. Kết quả nghiệm thu

```text
Codex security audit document quality: PASS
rust-review alignment: PASS
ForgeRust boundary alignment: PASS
rust-best-practices applicability: PARTIAL / not primary scope
Production remediation: NONE
Security findings independently reproduced in this review: NOT CLAIMED
```

## 7. Quyết định

```text
R37: ACCEPTED — AUDIT DOCUMENT PASS, REMEDIATION FOLLOW-UP REQUIRED
```

Skill đã được áp dụng phù hợp cho việc review tài liệu audit. Tuy nhiên không được hiểu `ACCEPTED` là các lỗ hổng auth đã được sửa.

Phase 4 search/index release contract không thay đổi:

```text
Verified in-process/domain release scope: PASS
Phase 4 broader overall: PARTIAL
```

Các boundary Phase 4 vẫn giữ nguyên:

```text
failure-injection rollback: PARTIAL/BLOCKED
subprocess watcher relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
rename graph publication: DEFERRED
MCP: OUT OF SCOPE
```
