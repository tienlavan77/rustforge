# code_search

Tìm symbol/code trong index của project đã bind.

## Tham số

- query: chuỗi tìm kiếm, bắt buộc.
- path: file hoặc thư mục tương đối tùy chọn.
- kind, language: bộ lọc tùy chọn.
- limit: 1–50.
- include_related, include_non_resolved: boolean tùy chọn.

Dùng path tương đối. Kết quả search chỉ là vị trí ứng viên; dùng code_read với path, symbol và checksum kết quả trả về.
