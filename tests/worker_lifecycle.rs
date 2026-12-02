//! Worker lifecycle state and stale PID acceptance tests.
//! Test nghiệm thu trạng thái vòng đời worker và PID cũ.

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::projects::worker_manager::read_status,
};
use sqlx::MySqlPool;
use uuid::Uuid;

/// Create a temporary project fixture for lifecycle state tests.
/// Tạo project fixture tạm cho test trạng thái lifecycle.
async fn fixture(pool: &MySqlPool) -> u64 {
    let name = format!("lifecycle-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES(?,?,? ,FALSE,'stopped')",
    )
    .bind(&name)
    .bind(&name)
    .bind(format!("/tmp/{name}"))
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id()
}

/// Verify stopped and error workers never expose stale process IDs through status API.
/// Kiểm tra worker stopped/error không lộ PID cũ qua status API.
#[tokio::test]
async fn stopped_worker_hides_stale_pid() {
    let pool = create_pool(&Settings::from_env().unwrap().database)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    let id = fixture(&pool).await;
    sqlx::query("INSERT INTO project_workers(project_id,process_id,status,stopped_at) VALUES(?,?,?,CURRENT_TIMESTAMP(6)) ON DUPLICATE KEY UPDATE process_id=VALUES(process_id),status=VALUES(status)")
        .bind(id).bind(999_999_u32).bind("stopped").execute(&pool).await.unwrap();
    assert_eq!(
        read_status(&pool, id).await.unwrap(),
        ("stopped".into(), None)
    );
    sqlx::query("UPDATE project_workers SET process_id=?,status='error' WHERE project_id=?")
        .bind(999_998_u32)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        read_status(&pool, id).await.unwrap(),
        ("error".into(), None)
    );
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
}
