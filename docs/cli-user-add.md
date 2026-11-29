# CLI User Registration Plan

## Mục tiêu

Thêm chức năng tạo tài khoản người dùng bằng CLI ForgeRust. Tài khoản được tạo trong MariaDB, mật khẩu được hash bằng Argon2id và tự động nhận role mặc định `user`.

## Cách sử dụng dự kiến

```bash
forgerust user create
```

Có thể truyền username và email qua tham số:

```bash
forgerust user create \
  --username tien.lavan \
  --email tien@example.com
```

Nếu không truyền hai giá trị này, CLI sẽ hỏi tương tác. Mật khẩu luôn được nhập bằng prompt ẩn:

```text
Password:
Confirm password:
```

Không truyền mật khẩu trực tiếp trên command line để tránh lộ trong shell history hoặc process list.

## Luồng xử lý

1. Parse command bằng `clap`.
2. Đọc cấu hình từ `.env`.
3. Tạo connection pool tới MariaDB.
4. Chạy các migration còn thiếu.
5. Lấy username và email từ argument hoặc prompt.
6. Nhập password và password confirmation bằng `rpassword`.
7. Kiểm tra dữ liệu không rỗng và hai password khớp nhau.
8. Hash password bằng `hash_password` với Argon2id.
9. Tạo user trong bảng `users`.
10. Tìm role mặc định có `role_key = 'user'`.
11. Gán role cho user trong bảng `user_roles`.
12. Commit transaction và in thông tin an toàn.

Password và password hash không được in ra màn hình.

## Phân quyền mặc định

User tạo từ CLI chỉ nhận role `user`. CLI không tự động cấp role `admin`.

Việc cấp quyền admin phải là thao tác riêng, được kiểm soát rõ ràng qua migration hoặc công cụ quản trị.

## Xử lý lỗi

- Username hoặc email rỗng: báo lỗi validation và không ghi database.
- Password rỗng: báo lỗi validation.
- Password confirmation không khớp: báo lỗi và không ghi database.
- Username hoặc email đã tồn tại: trả lỗi conflict.
- Không tìm thấy role `user`: rollback transaction và báo lỗi.
- Lỗi khi gán role: rollback cả user và role assignment.
- Không kết nối được MariaDB: báo lỗi và thoát với exit code `1`.

## File sẽ sửa

### `src/cli/command.rs`

Thêm nhóm command `user` và subcommand `create`:

```text
forgerust user create
```

Các option dự kiến:

- `--username <USERNAME>`
- `--email <EMAIL>`

Password không nằm trong option.

### `src/cli/dispatcher.rs`

Thêm nhánh dispatch cho `user create`, chuyển việc xử lý sang module CLI user.

### `src/cli/commands/mod.rs`

Khai báo module mới:

```rust
pub mod user;
```

### `src/modules/users/repository.rs`

Thêm thao tác transaction tạo user và gán role mặc định. Transaction phải đảm bảo cả hai thao tác cùng thành công hoặc cùng rollback.

### `src/modules/users/service.rs`

Thêm method nghiệp vụ tạo user với role mặc định. Service chịu trách nhiệm validation và chuyển lỗi SQLx thành `AppError`.

## File sẽ thêm

### `src/cli/commands/user.rs`

File này xử lý CLI flow:

- Nhận argument hoặc hỏi username/email.
- Nhập password ẩn.
- Hash password.
- Khởi tạo database pool.
- Gọi service tạo user và gán role.
- In ID, username, email và role sau khi thành công.
- Đóng connection pool.

### `tests/cli_user_create.rs`

Test dự kiến:

- Parser nhận đúng `user create`.
- Tạo user thành công.
- User mới có role `user`.
- Từ chối username/email trùng.
- Từ chối password confirmation không khớp.
- Transaction rollback khi gán role thất bại.

## Các file không cần sửa

Không cần thay đổi các module sau:

```text
src/modules/auth/
src/modules/appsettings/
src/modules/health/
src/server/router.rs
src/shared/security/password.rs
```

Hàm `hash_password` hiện có trong `src/shared/security/password.rs` đã đủ để dùng cho CLI.

## Kết quả thành công dự kiến

```text
User created successfully.
ID: 52
Username: tien.lavan
Email: tien@example.com
Role: user
```

Không hiển thị password hoặc password hash trong output.
