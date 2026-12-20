-- Remove derived search/participation metadata; canonical message files remain untouched.
-- Xóa metadata search/participation dẫn xuất; giữ nguyên file message canonical.
DROP TABLE IF EXISTS chat_session_participants;
DROP TABLE IF EXISTS chat_user_message_index_state;
DROP TABLE IF EXISTS chat_user_messages;
