# Security Audit — User và Authentication

> Ngày audit: 2026-12-03
>
> Phạm vi: user, đăng ký, đăng nhập, password hashing, JWT access token, refresh token, logout, role/RBAC, middleware, migration và test liên quan.
>
> Trạng thái: remediation một phần đã triển khai và được kiểm thử qua production HTTP path; các giới hạn còn lại được ghi rõ bên dưới.

## 1. Tóm tắt

Audit phát hiện các vấn đề sau:

| Mức độ | Vấn đề | Trạng thái |
|---|---|---|
| **HIGH** | Refresh-token reuse detection bị bypass trong HTTP refresh flow | Đã sửa và có HTTP test |
| **HIGH** | Login/register có nguy cơ DoS và brute-force do Argon2 không được giới hạn/offload | Chưa sửa đầy đủ |
| **MEDIUM** | User bị deactivate vẫn có thể rotate refresh token và tạo access token mới | Đã sửa và có HTTP test |
| **MEDIUM** | Logout chỉ revoke refresh token; access token cũ vẫn còn hiệu lực; middleware có validation không nhất quán | Middleware đã dùng verifier chung; access-token revoke tức thời chưa triển khai |
| **MEDIUM** | Có thể enumerate username qua timing của Argon2 | Chưa sửa |
| **MEDIUM** | Migration chứa admin password hash cố định và cấp admin theo username | Chưa thay đổi provisioning |

Không phát hiện SQL injection trực tiếp trong luồng auth. Các query auth được bind parameterized.

## 2. HIGH — Refresh-token reuse detection bị bypass

### Vị trí

- `src/modules/auth/service.rs:116-143`
- `src/modules/auth/refresh_service.rs:87-110`
- `src/modules/auth/repository.rs:109-131`

### Mô tả

Trước remediation, `AuthService::refresh()` gọi `validate()` trước `rotate()`. Flow hiện tại gọi atomic `rotate()` trực tiếp:

```rust
let new_refresh_token = refresh_service.rotate(&request.refresh_token).await?;
let user_id = new_refresh_token.user_id;
```

Trong `validate()`, token đã có `revoked_at` bị từ chối ngay. Trong khi đó logic phát hiện reuse và revoke toàn bộ token family lại nằm trong `rotate()`.

Repository rotation khóa token cũ trong transaction; token revoked được nhận diện và toàn bộ family bị revoke trước khi trả lỗi.

### Kịch bản ảnh hưởng

1. Refresh token `R1` được rotate thành `R2` và `R1` bị revoke.
2. Attacker sử dụng lại `R1`.
3. API trả `401` nhưng không revoke token family.
4. Một token còn hoạt động trong family, chẳng hạn `R2`, vẫn có thể tiếp tục được sử dụng.

### Trạng thái remediation

- HTTP flow không còn gọi `validate()` riêng; `rotate()` trả `user_id` sau transaction atomic.
- Reuse vẫn revoke toàn bộ family.
- Đã thêm HTTP integration test:
  - rotate `R1` thành `R2`;
  - gọi lại endpoint bằng `R1`;
  - assert `401`;
  - assert toàn bộ family bị revoke;
  - assert `R2` không còn refresh được.

Test gọi `RefreshTokenService::rotate()` trực tiếp không đủ để phát hiện lỗi adapter này; cần test qua `POST /api/auth/refresh`.

## 3. HIGH — DoS và brute-force qua login/register

### Vị trí

- `src/modules/auth/service.rs:42-86`
- `src/modules/auth/service.rs:206-237`
- `src/shared/security/password.rs:8-48`
- `src/modules/auth/mod.rs:17-24`

### Mô tả

Các endpoint auth public hiện gồm:

```text
POST /api/auth/register
POST /api/auth/login
POST /api/auth/refresh
```

Password hashing và verification bằng Argon2 được thực hiện trực tiếp trong request handler. Chưa có concurrency cap riêng cho Argon2, rate limit theo IP/account, login backoff hoặc lockout.

Registration chỉ kiểm tra password không rỗng; chưa có maximum length và minimum length rõ ràng.

### Kịch bản ảnh hưởng

Một attacker có thể gửi nhiều request login/register đồng thời để:

- chiếm CPU và memory của runtime;
- làm chậm hoặc chặn các request khác;
- gây memory pressure khi nhiều Argon2 operation chạy đồng thời;
- brute-force hoặc credential stuffing không giới hạn;
- tạo số lượng lớn tài khoản qua registration.

### Khắc phục đề xuất

1. Chạy Argon2 trong `tokio::task::spawn_blocking`.
2. Dùng `tokio::sync::Semaphore` hoặc cơ chế tương đương để giới hạn số Argon2 operation đồng thời.
3. Đặt giới hạn password, ví dụ minimum và maximum bytes phù hợp với policy sản phẩm.
4. Áp dụng rate limit theo IP và theo username/account cho login.
5. Áp dụng rate limit hoặc abuse control cho register và refresh.
6. Thêm request-body limit riêng cho auth routes.
7. Cân nhắc exponential backoff hoặc temporary lock sau nhiều lần login thất bại.

## 4. MEDIUM — User bị deactivate vẫn refresh được token

### Vị trí

- `src/modules/auth/service.rs:116-154`
- `src/modules/auth/refresh_service.rs:87-111`, `180-230`
- `src/modules/auth/repository.rs:80-207`
- `src/modules/users/service.rs:84-94`

### Mô tả

Login mới và access-token middleware có kiểm tra `users.is_active`. Tuy nhiên refresh flow chỉ kiểm tra refresh token tồn tại, chưa revoked và chưa hết hạn. Rotation không kiểm tra trạng thái active của user.

`update_active_status(id, false)` hiện cập nhật user và revoke refresh tokens trong cùng transaction. Repository rotation cũng kiểm tra active user trước khi tạo token mới.

### Kịch bản ảnh hưởng

1. User đăng nhập và nhận refresh token.
2. Admin deactivate user.
3. Attacker vẫn giữ refresh token.
4. Attacker gọi `/api/auth/refresh`.
5. Server tiếp tục cấp access token và refresh token mới.

### Trạng thái remediation

- Đã kiểm tra `users.is_active` trong transaction refresh rotation.
- Đã revoke toàn bộ refresh token khi deactivate qua `UserService`/repository transaction.
- Đã thêm HTTP test chứng minh inactive user không thể refresh.
- Password-change session revocation vẫn là follow-up chưa triển khai.

## 5. MEDIUM — Logout không vô hiệu hóa access token ngay

### Vị trí

- `src/modules/auth/service.rs:158-202`
- `src/modules/auth/middleware.rs:79-93`
- `src/modules/auth/token.rs:92-156`

### Mô tả

`logout()` và `logout_all()` chỉ revoke refresh tokens. Access token là JWT stateless nên token cũ vẫn hợp lệ cho tới khi hết hạn.

Với cấu hình mặc định hiện tại, access token có thể còn hiệu lực khoảng 15 phút sau logout. Đây có thể là behavior chấp nhận được nếu được ghi rõ trong contract, nhưng không phải logout tức thời.

Trước remediation, middleware tự decode JWT thay vì dùng chung `verify_access_token()`:

- `token.rs` đặt `validation.leeway = 0`;
- middleware không đặt `leeway = 0`;
- middleware không thực hiện đầy đủ kiểm tra `jti`, `iat` và quan hệ `exp > iat` như helper trong `token.rs`.

Do đó validation trước remediation giữa các code path không nhất quán và middleware có thể chấp nhận token hết hạn trong leeway mặc định của thư viện. Hiện middleware đã chuyển sang verifier chung; logout access-token immediate revocation vẫn chưa triển khai.

### Trạng thái remediation

- Middleware hiện dùng chung `token::verify_access_token()` với leeway bằng 0 và kiểm tra claims đầy đủ.
- Đặt và kiểm thử rõ ràng expiration leeway.
- Nếu logout phải vô hiệu hóa access token ngay, thêm một cơ chế như:
  - `users.tokens_valid_after` và kiểm tra với `claims.iat`; hoặc
  - denylist theo `jti` cho tới khi token hết hạn.
- Thêm test logout/logout-all với access token cũ.

## 6. MEDIUM — Username enumeration qua timing

### Vị trí

- `src/modules/auth/service.rs:53-86`

### Mô tả

Nếu username không tồn tại, login trả về ngay. Nếu username tồn tại và active, server chạy Argon2 để verify password.

Sự khác biệt thời gian này có thể cho phép attacker phân biệt username tồn tại, đặc biệt khi đo nhiều request trong điều kiện ổn định.

### Khắc phục đề xuất

- Chuẩn bị một dummy Argon2 hash cố định an toàn.
- Khi user không tồn tại hoặc inactive, vẫn thực hiện verification với dummy hash.
- Sau đó trả cùng một `Unauthorized` response.
- Không log password hoặc credential raw.

## 7. MEDIUM — Admin password hash và privilege bootstrap trong migration

### Vị trí

- `migrations/20261127000100_grant_admin_to_tien_lavan.up.sql:4-15`
- `migrations/20261127000200_reset_tien_lavan_password.up.sql:4-7`

### Mô tả

Migration reset password chứa một Argon2 password hash cố định của tài khoản admin. Hash không phải plaintext nhưng có thể bị đem đi crack offline nếu repository hoặc git history bị lộ.

Migration cấp admin dựa trên username cố định. Nếu registration public được mở trước khi migration provisioning chạy, hoặc deployment order không an toàn, tài khoản đăng ký trước với username đó có thể bị nâng quyền.

Đây là rủi ro provisioning có điều kiện, không phải mọi deployment đều khai thác được.

### Khắc phục đề xuất

- Rotate ngay credential admin nếu hash này từng tương ứng với password thật.
- Không reset password bằng hash cố định trong migration version-control.
- Không bootstrap admin bằng username public.
- Dùng một flow riêng, ví dụ one-time CLI bootstrap hoặc secret-managed initialization.
- Cấp admin theo immutable user ID trong bootstrap transaction sau khi account đã được xác định.
- Đảm bảo registration không thể tạo hoặc chiếm tài khoản bootstrap admin.

## 8. Các điểm đang làm đúng

- Password được hash bằng Argon2id.
- Refresh token sử dụng entropy 256-bit từ OS RNG.
- Database lưu hash của refresh token thay vì raw token.
- Refresh rotation có transaction và `SELECT ... FOR UPDATE`.
- JWT chỉ chấp nhận HS256 trong các verifier hiện có.
- JWT kiểm tra issuer và audience.
- User inactive không thể login mới.
- Role được đọc từ database, không tin role do client gửi.
- Registration mặc định chỉ gán role `user`.
- Registration response không trả `password_hash`.
- Query auth dùng bind parameters.

## 9. Trạng thái remediation còn lại

### Đã hoàn tất

1. Sửa refresh rotation flow để HTTP reuse detection hoạt động.
2. Thêm HTTP integration test cho refresh-token reuse và inactive refresh.
3. Kiểm tra middleware bằng verifier JWT chung.
4. Thêm password minimum/maximum length validation.

### Còn lại — chưa claim PASS

1. Offload Argon2 và giới hạn concurrency.
2. Rate limiting login/register/refresh.
3. Timing mitigation cho username enumeration.
4. Access-token immediate revocation contract.
5. Loại bỏ fixed admin password hash và username-based provisioning.
6. Revoke session khi password change.

Các mục còn lại cần requirement hoặc hạ tầng/contract riêng; không được dùng các test mới để claim chúng đã hoàn tất.

## 10. Validation cần chạy sau remediation

Nếu sửa code auth, tối thiểu chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test db010_auth --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nên bổ sung test cho:

```text
HTTP refresh-token reuse và family revocation
inactive user refresh rejection
logout access-token behavior
expired-token leeway
password length limits
Argon2 concurrency/rate-limit behavior
username timing mitigation
admin bootstrap không phụ thuộc username public
```

## 11. Scope và giới hạn của audit

Audit này tập trung vào code và migration auth/user hiện có. Chưa đánh giá:

- cấu hình reverse proxy/WAF/rate limiter bên ngoài ứng dụng;
- TLS termination và cookie policy ở deployment layer;
- secret rotation trong infrastructure;
- password recovery/email verification vì chưa thấy production flow tương ứng;
- multi-tenant membership ngoài role/project scope hiện có.

## 12. Validation sau remediation

Đã chạy:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test db010_auth --no-fail-fast -- --test-threads=1: 23 passed
```

Các test mới đi qua HTTP router production path:

```text
http_refresh_token_reuse_revokes_family: PASS
http_refresh_rejects_inactive_user: PASS
```

Chưa chạy full workspace/remote CI trong remediation này; không claim các gate đó là PASS.
