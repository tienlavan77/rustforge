-- Scoped user-message search projection and verified agent participation.
-- Projection tìm user message theo scope và bằng chứng agent tham gia.
CREATE TABLE chat_user_messages (
 id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
 session_id CHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 owner_user_id BIGINT UNSIGNED NOT NULL,
 project_id BIGINT UNSIGNED NOT NULL,
 turn_sequence BIGINT UNSIGNED NOT NULL,
 request_id CHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 content MEDIUMTEXT NOT NULL,
 content_sha256 CHAR(71) NOT NULL,
 created_at VARCHAR(64) NOT NULL,
 UNIQUE KEY uq_chat_user_sequence(owner_user_id,project_id,session_id,turn_sequence),
 UNIQUE KEY uq_chat_user_request(owner_user_id,project_id,session_id,request_id),
 FULLTEXT KEY ft_chat_user_content(content)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE chat_user_message_index_state (
 session_id CHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 owner_user_id BIGINT UNSIGNED NOT NULL,
 project_id BIGINT UNSIGNED NOT NULL,
 indexed_through_sequence BIGINT UNSIGNED NOT NULL,
 source_file_sha256 CHAR(71) NOT NULL,
 index_version BIGINT UNSIGNED NOT NULL DEFAULT 1,
 PRIMARY KEY(owner_user_id,project_id,session_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE chat_session_participants (
 session_id CHAR(12) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 owner_user_id BIGINT UNSIGNED NOT NULL,
 project_id BIGINT UNSIGNED NOT NULL,
 profile_id BIGINT UNSIGNED NOT NULL,
 first_sequence BIGINT UNSIGNED NOT NULL,
 last_sequence BIGINT UNSIGNED NOT NULL,
 first_participated_at VARCHAR(64) NOT NULL,
 last_participated_at VARCHAR(64) NOT NULL,
 PRIMARY KEY(owner_user_id,project_id,session_id,profile_id),
 KEY idx_chat_participant_profile(owner_user_id,project_id,profile_id,session_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
