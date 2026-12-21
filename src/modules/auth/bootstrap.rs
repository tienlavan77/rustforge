//! Local first-admin bootstrap, serialized in MariaDB and never exposed through HTTP.
//! Bootstrap Admin đầu tiên cục bộ, tuần tự hóa MariaDB và không expose qua HTTP.
use crate::shared::{error::AppError, security::password::hash_password};
use sqlx::MySqlPool;

/// Create the first admin atomically; existing users are never promoted or reset.
/// Tạo admin đầu tiên nguyên tử; không nâng quyền hoặc reset user đã có.
pub(crate) async fn first_admin(
    pool: &MySqlPool,
    username: &str,
    email: &str,
    password: &str,
) -> Result<bool, AppError> {
    if username.trim().is_empty()
        || username.len() > 100
        || email.len() > 191
        || !email.contains('@')
        || !(12..=1024).contains(&password.len())
    {
        return Err(AppError::BadRequest(
            "Invalid Admin details (password: 12–1024 bytes)".into(),
        ));
    }
    let hash = hash_password(password)
        .map_err(|_| AppError::InternalServerError("Admin password processing failed".into()))?;
    let mut conn = pool
        .acquire()
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    conn.close_on_drop();
    // Include schema in lock identity so independent installations do not block one another.
    // Gồm schema trong khóa để installation độc lập không chặn nhau.
    let acquired: Option<i64> =
        sqlx::query_scalar("SELECT GET_LOCK(CONCAT('fr-bootstrap-',MD5(DATABASE())),10)")
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| AppError::ServiceUnavailable)?;
    if acquired != Some(1) {
        return Err(AppError::Conflict("Admin bootstrap is busy".into()));
    }
    let mut tx = sqlx::Connection::begin(&mut *conn)
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM user_roles ur JOIN roles r ON r.id=ur.role_id WHERE r.role_key='admin'").fetch_one(&mut *tx).await.map_err(|_|AppError::ServiceUnavailable)?;
    if count > 0 {
        tx.rollback()
            .await
            .map_err(|_| AppError::ServiceUnavailable)?;
        return Ok(false);
    }
    let result =
        sqlx::query("INSERT INTO users(username,email,password_hash,is_active) VALUES(?,?,?,1)")
            .bind(username.trim())
            .bind(email.trim())
            .bind(hash)
            .execute(&mut *tx)
            .await
            .map_err(|_| {
                AppError::Conflict(
                    "Admin username/email unavailable; existing accounts are not modified".into(),
                )
            })?;
    let role: u64 = sqlx::query_scalar("SELECT id FROM roles WHERE role_key='admin'")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    sqlx::query("INSERT INTO user_roles(user_id,role_id) VALUES(?,?)")
        .bind(result.last_insert_id())
        .bind(role)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    tx.commit()
        .await
        .map_err(|_| AppError::ServiceUnavailable)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Bootstrap an Admin in a disposable schema and preserve its password on repeat/race.
    /// Bootstrap Admin trong schema disposable và giữ password khi chạy lại/cạnh tranh.
    #[tokio::test]
    #[ignore = "requires local MariaDB CREATE DATABASE; uses a generated disposable schema only"]
    async fn distribution_bootstrap_admin_database() {
        use futures_util::FutureExt;
        let base = crate::config::ControlPlaneSettings::load()
            .unwrap()
            .database
            .url;
        let mut url = url::Url::parse(&base).unwrap();
        assert!(matches!(
            url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        ));
        let schema = format!("forgerust_installer_test_{}", uuid::Uuid::new_v4().simple());
        let admin = MySqlPool::connect(&base).await.unwrap();
        sqlx::query(&format!("CREATE DATABASE `{schema}`"))
            .execute(&admin)
            .await
            .unwrap();
        url.set_path(&schema);
        let pool = MySqlPool::connect(url.as_str()).await.unwrap();
        let result=std::panic::AssertUnwindSafe(async {
            crate::infrastructure::database::migration::run_migrations(&pool).await.unwrap();
            let (a,b)=tokio::join!(first_admin(&pool,"first-admin","first@example.test","fixture-password-123"),first_admin(&pool,"other-admin","other@example.test","other-password-123"));
            assert_ne!(a.unwrap(),b.unwrap());
            let rows:Vec<(String,String)>=sqlx::query_as("SELECT username,password_hash FROM users").fetch_all(&pool).await.unwrap();
            assert_eq!(rows.len(),1);
            let (username,hash)=&rows[0];assert!(hash.starts_with("$argon2id$"));
            let password=if username=="first-admin"{"fixture-password-123"}else{"other-password-123"};
            assert!(crate::shared::security::password::verify_password(password,hash).unwrap());
            assert!(!first_admin(&pool,username,"unused@example.test","replacement-password-123").await.unwrap());
            let after:String=sqlx::query_scalar("SELECT password_hash FROM users WHERE username=?").bind(username).fetch_one(&pool).await.unwrap();assert_eq!(&after,hash);
            let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM user_roles ur JOIN roles r ON r.id=ur.role_id WHERE r.role_key='admin'").fetch_one(&pool).await.unwrap();assert_eq!(count,1);
            crate::infrastructure::database::migration::verify_migrations(&pool).await.unwrap();
        }).catch_unwind().await;
        pool.close().await;
        sqlx::query(&format!("DROP DATABASE `{schema}`"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }
}
