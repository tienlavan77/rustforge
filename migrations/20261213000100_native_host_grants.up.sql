-- One-use native supervisor grants; no tokens or source are stored.
-- Grant supervisor native dùng một lần; không lưu token hoặc source.
CREATE TABLE native_host_grants (
 run_id CHAR(36) NOT NULL PRIMARY KEY,
 project_id BIGINT UNSIGNED NOT NULL,
 actor_id BIGINT UNSIGNED NOT NULL,
 consumed BOOLEAN NOT NULL DEFAULT FALSE,
 expires_at BIGINT UNSIGNED NOT NULL,
 CONSTRAINT fk_native_host_project FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
 CONSTRAINT fk_native_host_actor FOREIGN KEY (actor_id) REFERENCES users(id) ON DELETE CASCADE
) ENGINE=InnoDB;
