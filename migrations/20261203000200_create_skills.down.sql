-- Remove the skill catalog tables created by this migration only.
-- Chỉ xóa các bảng catalog skill do migration này tạo.
DROP TABLE IF EXISTS skill_references;
DROP TABLE IF EXISTS skills;
