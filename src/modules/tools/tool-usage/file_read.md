# file_read

Đọc một đoạn file trong project hiện tại.

## Tham số

- path: đường dẫn tương đối trong project, bắt buộc.
- start_line, end_line: số dòng tùy chọn, bắt đầu từ 1.
- include_line_numbers: boolean tùy chọn.

Không dùng đường dẫn tuyệt đối, .., root hoặc project_id. Nếu lỗi path, sửa về đường dẫn tương đối thuộc project rồi gọi lại.
