# code_read

Đọc bounded source excerpt của một symbol đã tìm thấy bằng code_search.

## Tham số

- path: path tương đối từ kết quả search.
- symbol: tên symbol hoặc symbol_key đầy đủ.
- expected_sha256: checksum từ kết quả search, nếu có.

Không tự đoán symbol khi kết quả báo ambiguous; gọi lại bằng symbol_key. Không truyền start/end line.
