//! Run migrations exclusively against the trusted ForgeRust control plane.
//! Chỉ chạy migration trên control-plane ForgeRust tin cậy.

use crate::{
    config::ControlPlaneSettings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
};

/// Execute database migration command.
/// Thực thi lệnh database migration.
pub async fn execute() -> Result<(), Box<dyn std::error::Error>> {
    let settings = ControlPlaneSettings::load()?;

    let pool = create_pool(&settings.database).await?;

    let migration_result = run_migrations(&pool).await;

    pool.close().await;

    migration_result?;

    println!("Database migrations completed successfully.");

    Ok(())
}
