# Security Audit Remediation Report

Ngày thực hiện: 2026-12-03

## Đã sửa và có evidence production-path

### HIGH — HTTP refresh-token reuse

- `AuthService::refresh()` không còn gọi `validate()` trước `rotate()`.
- `rotate()` giữ kiểm tra, lock, family reuse detection và tạo token mới trong transaction repository.
- Kết quả rotation trả `user_id` từ token đã rotate.
- Test HTTP `http_refresh_token_reuse_revokes_family` chứng minh reuse token cũ trả `401`, toàn bộ family bị revoke và token kế tiếp không refresh được.

### MEDIUM — inactive user refresh

- Refresh rotation kiểm tra `users.is_active` trong transaction trước khi tạo token mới.
- `UserRepository::update_active_status(..., false)` revoke refresh tokens trong cùng transaction.
- Test HTTP `http_refresh_rejects_inactive_user` chứng minh user inactive không thể refresh và không còn active refresh token.

### MEDIUM — JWT validation consistency

- Authentication middleware dùng chung `token::verify_access_token()`.
- Middleware hiện dùng cùng HS256, issuer, audience, leeway bằng 0, subject/JTI/iat/exp validation với verifier chung.

### Password input bounds

- Login và register từ chối password dài hơn 1024 bytes.
- Register yêu cầu tối thiểu 12 bytes.
- Đây là input bound; chưa phải rate limiting hoặc Argon2 concurrency control.

## Chưa hoàn tất — không claim PASS

| Finding | Trạng thái |
|---|---|
| Argon2 offload/concurrency cap/rate limit | Chưa triển khai |
| Username timing mitigation | Chưa triển khai |
| Logout revoke access JWT tức thời | Chưa triển khai; access token vẫn stateless tới expiry |
| Password-change session revocation | Chưa triển khai |
| Fixed admin password hash/username-based provisioning | Chưa thay đổi migration; cần provisioning contract riêng |

Các mục này cần requirement/hạ tầng/contract riêng và chưa được đánh dấu đã sửa.

## Validation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test db010_auth --no-fail-fast -- --test-threads=1: 23 passed
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full serial suite có các ignored test đã tồn tại:

```text
graph_reconciliation isolated migration: requires isolated database fixture
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Không chạy remote CI trong remediation này; local PASS không được gọi là remote evidence.

## Kết luận

Remediation đã đóng các finding có reproduction HTTP/production path rõ ràng: refresh reuse, inactive refresh, JWT verifier consistency và password length bounds.

Security audit overall vẫn **PARTIAL** vì Argon2 abuse control, timing mitigation, immediate access-token revocation và admin provisioning còn lại chưa được triển khai.
