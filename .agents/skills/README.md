# ForgeRust Coder Conventions / Quy ước lập trình ForgeRust

## Purpose / Mục đích

This document defines mandatory documentation conventions for ForgeRust backend code.
Tài liệu này định nghĩa các quy tắc documentation bắt buộc cho code backend ForgeRust.

These rules apply only to code files and backend code: Rust source files, CLI commands, handlers, repositories, services, middleware, workers, tests, and related implementation files.
Các quy tắc chỉ áp dụng cho file code và code backend: file Rust, CLI command, handler, repository, service, middleware, worker, test và các file triển khai liên quan.

They do not require summaries or function comments in ordinary documentation, notes, images, generated artifacts, or other non-code files.
Không bắt buộc summary hoặc comment function trong tài liệu thông thường, ghi chú, hình ảnh, file sinh tự động hoặc các file không phải code.

## File summary is mandatory / Bắt buộc có summary ở đầu file

Every new or modified source file must begin with a concise summary describing the file's function and responsibility.
Mỗi file source mới hoặc được chỉnh sửa phải bắt đầu bằng summary ngắn mô tả chức năng và trách nhiệm của file.

For Rust files, use module-level documentation before imports:
Với file Rust, dùng module-level documentation trước các câu lệnh import:

```rust
//! Project service: validates project operations and coordinates persistence.
//! Service project: kiểm tra nghiệp vụ project và điều phối việc lưu dữ liệu.
```

The summary must explain what the file implements and its main collaborators or boundary when useful.
Summary phải giải thích file triển khai gì và các module/phạm vi chính mà file phối hợp khi cần.

Do not use a generic title alone. Update the summary when the file responsibility changes.
Không chỉ ghi một tiêu đề chung chung. Phải cập nhật summary khi trách nhiệm của file thay đổi.

For code files in SQL, shell, YAML, TOML, or other comment-supporting formats, use valid bilingual comments at the top of the file.
Với file code dạng SQL, shell, YAML, TOML hoặc format hỗ trợ comment khác, dùng comment song ngữ hợp lệ ở đầu file.

Do not add comments to strict non-code formats such as JSON when that would make the file invalid.
Không thêm comment vào format không phải code và nghiêm ngặt như JSON nếu việc đó làm file không còn hợp lệ.

## Function documentation is mandatory / Bắt buộc mô tả mọi function

Every named function in a code file must have a bilingual documentation comment immediately before its declaration.
Mọi function có tên trong file code phải có documentation comment song ngữ ngay phía trên phần khai báo.

This includes public and private functions, async functions, methods, handlers, middleware, repository methods, service methods, helpers, and tests.
Bao gồm function public/private, async function, method, handler, middleware, repository method, service method, helper và test.

Use the language's valid documentation comment syntax and describe both the function's purpose and responsibility in English and Vietnamese.
Dùng cú pháp documentation comment hợp lệ của ngôn ngữ và mô tả cả mục đích lẫn trách nhiệm của function bằng tiếng Anh và tiếng Việt.

```rust
/// Create a project after validating its metadata.
/// Tạo project sau khi kiểm tra metadata.
/// Validates the root path, persists the record, and writes project metadata.
/// Kiểm tra root path, lưu record và ghi metadata project.
async fn create_project(...) -> Result<...> {
    // implementation
}
```

The comment must be directly adjacent to the function declaration.
Comment phải nằm ngay trước phần khai báo function.

Comments must remain accurate when behavior changes.
Comment phải được cập nhật để luôn đúng khi behavior thay đổi.

For security- or integrity-sensitive functions, explicitly document the invariant being enforced.
Với function liên quan bảo mật hoặc toàn vẹn dữ liệu, phải ghi rõ invariant đang được bảo vệ.

Examples include root-path confinement, RBAC, checksum validation, atomic writes, transactions, and rollback.
Ví dụ gồm giới hạn trong root path, RBAC, kiểm tra checksum, atomic write, transaction và rollback.

## Required workflow / Quy trình bắt buộc

1. Inspect the code file before editing.
   Đọc và kiểm tra file trước khi sửa.
2. Add or update the bilingual code-file summary before imports.
   Thêm hoặc cập nhật summary song ngữ trước phần import.
3. Add or update a bilingual documentation comment before every function touched or introduced.
   Thêm hoặc cập nhật comment documentation song ngữ trước mọi function được thêm hoặc chỉnh sửa.
4. Keep comments concise, factual, and specific to the code.
   Giữ comment ngắn gọn, đúng sự thật và cụ thể với code.
5. Run formatting and appropriate checks.
   Chạy format và các bước kiểm tra phù hợp.

Recommended checks / Các lệnh kiểm tra khuyến nghị:

```bash
cargo fmt --check
cargo check --all-targets
cargo test
```

Before reporting completion, scan changed files for missing summaries and undocumented named functions.
Trước khi báo hoàn thành, rà soát các file đã sửa để tìm summary bị thiếu và function chưa được documentation.

## Quality rules / Quy tắc chất lượng

Do not add empty, generic, or misleading comments.
Không thêm comment rỗng, chung chung hoặc gây hiểu sai.

Document behavior and invariants rather than repeating obvious syntax.
Mô tả behavior và invariant thay vì lặp lại cú pháp hiển nhiên.

When a function changes a security boundary, filesystem boundary, database transaction, or public API contract, update its bilingual documentation in the same change.
Khi function thay đổi ranh giới bảo mật, filesystem, transaction database hoặc contract API public, phải cập nhật documentation song ngữ trong cùng thay đổi.
