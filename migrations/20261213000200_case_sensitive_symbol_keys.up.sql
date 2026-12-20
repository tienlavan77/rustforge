-- Preserve case-sensitive source symbol identities (Login and login are distinct).
-- Giữ identity symbol source phân biệt hoa thường (Login và login là hai symbol riêng).
ALTER TABLE code_index_symbols
    MODIFY symbol_key VARCHAR(512) CHARACTER SET utf8mb4 COLLATE utf8mb4_uca1400_nopad_as_cs NOT NULL;
