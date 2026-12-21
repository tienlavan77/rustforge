//! Embedded migration application and read-only startup compatibility checks.
//! Chạy migration nhúng và kiểm tra tương thích chỉ đọc khi khởi động.

use sqlx::{
    MySqlPool,
    migrate::{Migrate, MigrateError, Migrator},
};

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Thực thi các database migration chưa được áp dụng.
/// Run all pending database migrations.
pub async fn run_migrations(pool: &MySqlPool) -> Result<(), MigrateError> {
    MIGRATOR.run(pool).await?;

    tracing::info!("Database migrations completed");

    Ok(())
}

/// Require the exact successful migration set without granting runtime DDL access.
/// Yêu cầu đúng tập migration thành công mà không cấp quyền DDL cho tiến trình server.
#[cfg(test)]
mod tests {
    use super::MIGRATOR;

    /// Ensure every release binary embeds the binding/timeline migration.
    /// Bảo đảm mọi binary release đều nhúng migration binding/timeline.
    #[test]
    fn embeds_chat_binding_timeline_migrations() {
        assert!(
            MIGRATOR
                .iter()
                .any(|migration| migration.version == 20261217000100)
        );
        assert!(
            MIGRATOR
                .iter()
                .any(|migration| migration.version == 20261217000200)
        );
        for version in [20261220000100, 20261220000200] {
            assert!(
                MIGRATOR
                    .iter()
                    .any(|migration| migration.version == version)
            );
        }
    }
}

/// Require the exact successful migration set without granting runtime DDL access.
/// Yêu cầu đúng tập migration thành công mà không cấp runtime DDL.
pub async fn verify_migrations(pool: &MySqlPool) -> Result<(), MigrateError> {
    let mut conn = pool.acquire().await?;
    if let Some(version) = conn.dirty_version().await? {
        return Err(MigrateError::Dirty(version));
    }
    let applied = conn.list_applied_migrations().await?;
    for migration in &applied {
        let expected = MIGRATOR
            .iter()
            .find(|item| {
                !item.migration_type.is_down_migration() && item.version == migration.version
            })
            .ok_or(MigrateError::VersionMissing(migration.version))?;
        if migration.checksum != expected.checksum {
            return Err(MigrateError::VersionMismatch(migration.version));
        }
    }
    for migration in MIGRATOR
        .iter()
        .filter(|item| !item.migration_type.is_down_migration())
    {
        if !applied.iter().any(|item| item.version == migration.version) {
            return Err(MigrateError::VersionNotPresent(migration.version));
        }
    }
    Ok(())
}

/// Fingerprint the embedded up-migration contract for signed release compatibility.
/// Fingerprint contract up-migration nhúng để kiểm tra tương thích release có chữ ký.
pub fn schema_fingerprint() -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for migration in MIGRATOR
        .iter()
        .filter(|m| !m.migration_type.is_down_migration())
    {
        hash.update(migration.version.to_be_bytes());
        hash.update(migration.checksum.as_ref());
    }
    format!("sha256:{:x}", hash.finalize())
}
