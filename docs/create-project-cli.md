# CLI Create Project Design

> Status: completed

## Mục tiêu

Thêm lệnh CLI để người dùng tạo project mới bằng cách nhập thông tin project, kiểm tra thư mục root có thể đọc và ghi, tạo project record trong MariaDB và tạo file JSON metadata trong chính thư mục project.

Worker subprocess chưa được khởi động trong command này. Worker sẽ được active bằng API hoặc command riêng ở Phase 2.

## Command

```bash
forgerust project create
```

Có thể truyền một phần thông tin qua option:

```bash
forgerust project create \
  --name "ForgeRust" \
  --root-path "/home/projects/forgerust" \
  --language rust
```

Nếu thiếu option, CLI sẽ hỏi tương tác:

```text
Project name:
Slug:
Git repository URL:
Description:
Language:
```

## Thông tin project

```text
name
slug
root_path
git_repository_url
description
language
```

Bắt buộc:

- `name`

`root_path` là tùy chọn. Nếu không truyền `--root-path`, CLI dùng thư mục hiện tại (`.`), sau đó chuẩn hóa thành đường dẫn tuyệt đối. Thư mục phải tồn tại; CLI không tự tạo project directory.

Tùy chọn:

- `slug`
- `git_repository_url`
- `description`
- `language`

Nếu `slug` để trống, service tự sinh slug từ `name`. Slug phải unique trong database.

## Kiểm tra root path

Trước khi ghi database, CLI phải:

1. Kiểm tra `root_path` có tồn tại.
2. Kiểm tra path là thư mục.
3. Kiểm tra có quyền đọc thư mục.
4. Tạo thư mục `.forgerust/` bên trong root nếu chưa có.
5. Tạo file tạm trong `.forgerust/`.
6. Ghi nội dung thử vào file tạm.
7. Đọc lại file để xác nhận dữ liệu đúng.
8. Xóa file tạm.

Nếu bất kỳ bước nào thất bại, trả lỗi:

```text
Cannot use project root path: directory is not readable or writable.
```

Không tạo project record nếu root path không vượt qua kiểm tra.

## File JSON metadata

File metadata được lưu tại:

```text
<root_path>/.forgerust/project.json
```

Ví dụ:

```json
{
  "id": 42,
  "name": "ForgeRust",
  "slug": "forgerust",
  "root_path": "/home/projects/forgerust",
  "git_repository_url": "https://github.com/example/forgerust",
  "description": "ForgeRust backend service",
  "language": "rust"
}
```

Khi ghi file, dùng file tạm và rename atomic:

```text
.forgerust/project.json.tmp
        ->
.forgerust/project.json
```

Không ghi đè file metadata khi chạy command `create`. Nếu file đã tồn tại, trả lỗi:

```text
Project metadata already exists in this directory.
```

## Thứ tự xử lý

```text
1. Parse command và options
2. Hỏi các giá trị còn thiếu
3. Validate name, slug, root_path và metadata
4. Kiểm tra root có quyền đọc/ghi
5. Kiểm tra .forgerust/project.json chưa tồn tại
6. Tạo metadata JSON tạm và đọc lại để xác nhận
7. Bắt đầu database transaction
8. Kiểm tra name/slug trùng trong database
9. Insert project record
10. Lấy project ID
11. Ghi project.json hoàn chỉnh với project ID
12. Commit transaction
13. In kết quả thành công
```

## Rollback và lỗi

Nếu database insert lỗi:

- Rollback transaction.
- Xóa file metadata mới tạo.
- Xóa file tạm nếu còn.
- Không để lại project record chưa hoàn chỉnh.

Nếu ghi JSON lỗi sau khi insert:

- Rollback transaction.
- Xóa file JSON hoặc file tạm.
- Báo lỗi chi tiết nhưng an toàn.

Nếu commit thành công nhưng thao tác dọn file thất bại, phải ghi log cảnh báo để người quản trị xử lý. Không được xóa file metadata của project khác.

## Trùng project

Kiểm tra cả ba trường hợp:

- `name` đã tồn tại trong database.
- `slug` đã tồn tại trong database.
- `.forgerust/project.json` đã tồn tại trong root path.

Command `create` không tự ghi đè project metadata hiện có.

## Các file dự kiến sửa

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/mod.rs
src/modules/mod.rs
src/app_state.rs
src/modules/projects/model.rs
src/modules/projects/repository.rs
src/modules/projects/service.rs
```

## Các file dự kiến thêm

```text
src/cli/commands/project.rs
src/modules/projects/project_file.rs
```

`src/cli/commands/project.rs` chịu trách nhiệm CLI flow, prompt, kết nối database và gọi service.

`src/modules/projects/project_file.rs` chịu trách nhiệm:

- Tạo `.forgerust/`.
- Serialize metadata thành JSON.
- Ghi file atomic.
- Đọc lại để xác nhận.
- Xóa file khi rollback.

## Kết quả thành công

```text
Project created successfully.
ID: 42
Name: ForgeRust
Slug: forgerust
Root: /home/projects/forgerust
Metadata: /home/projects/forgerust/.forgerust/project.json
```

Không in password, secret hoặc dữ liệu nhạy cảm trong output.

## Trạng thái hoàn thành

CLI tạo project đã được triển khai và có thể sử dụng:

```bash
forgerust project create
```

Đã hoàn thành:

- Nhập metadata bằng option hoặc prompt tương tác.
- Nếu bỏ qua `--root-path`, dùng thư mục hiện tại.
- Tự sinh slug từ project name.
- Kiểm tra root path tồn tại và là thư mục.
- Kiểm tra quyền đọc và ghi root path.
- Tạo `.forgerust/project.json`.
- Ghi metadata bằng file tạm và xác nhận lại JSON.
- Tạo project record trong MariaDB.
- Dùng transaction để rollback khi insert hoặc ghi metadata thất bại.
- Từ chối name, slug hoặc metadata file bị trùng.
- In project ID, slug, root path và metadata path sau khi thành công.

Các lệnh đã kiểm tra:

```bash
cargo fmt
cargo check
cargo run --bin forgerust -- migrate
cargo run --bin forgerust -- project create --help
```

## Implementation notes

The command is implemented in `src/cli/commands/project.rs`. It validates the root directory, stages `.forgerust/project.json`, inserts the project inside a transaction, verifies the metadata JSON, and commits the transaction.

## Test dự kiến

- Parse `forgerust project create`.
- Nhập đủ metadata và tạo project thành công.
- Tự sinh slug từ name.
- Từ chối root path không tồn tại.
- Từ chối root path không phải thư mục.
- Từ chối root path không có quyền đọc.
- Từ chối root path không có quyền ghi.
- Tạo và đọc lại `.forgerust/project.json`.
- Từ chối ghi đè metadata file đã tồn tại.
- Từ chối name hoặc slug trùng database.
- Rollback database khi ghi metadata thất bại.
