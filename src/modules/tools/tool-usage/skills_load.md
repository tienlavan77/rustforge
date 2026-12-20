# skills_load

Tải nội dung một skill đã được discover.

## Tham số

- skill_id: số dương từ kết quả discover.
- scope: global hoặc project, phải đúng scope kết quả.
- expected_checksum: checksum từ discovery, bắt buộc.
- expected_revision: revision từ discovery, nếu có.
- include_references, reference_limit: tùy chọn, reference_limit 0–64.

Không tự đổi checksum, revision hoặc scope. Nếu stale_skill/checksum mismatch, discover lại rồi load bằng evidence mới.
