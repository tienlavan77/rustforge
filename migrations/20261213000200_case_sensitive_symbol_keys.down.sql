-- Restore legacy comparison only when no case/accent-distinct keys conflict.
-- Khôi phục so sánh cũ chỉ khi không xung đột key khác hoa thường hoặc dấu.
-- MariaDB rejects duplicate keys instead of deleting or merging source symbols.
-- MariaDB từ chối key trùng thay vì xóa hoặc gộp symbol source.
ALTER TABLE code_index_symbols
    MODIFY symbol_key VARCHAR(512) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL;
