# skills_discover_and_load

Discover rồi load một skill trong cùng server-side operation.

## Tham số

- query: bắt buộc, 1–512 ký tự.
- language, task, limit: bộ lọc discovery.
- selected_skill_id: ID nằm trong kết quả discovery hiện tại.
- include_references, reference_limit: tùy chọn.

Không truyền root, loader, checksum tự chế hoặc project_id. Nếu selected_skill_id không thuộc kết quả hiện tại, discover lại và chọn ID hợp lệ.
