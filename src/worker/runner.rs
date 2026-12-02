//! Worker runtime for continuous index queue processing and project heartbeat.
//! Vòng lặp xử lý hàng đợi index liên tục và gửi heartbeat theo project.

use std::time::Duration;

use crate::{
    modules::{
        code_index::{graph_reconciliation, parser_registry::ParserRegistry},
        projects::worker_manager,
    },
    shared::error::AppError,
};

use super::{context::WorkerContext, heartbeat, index_worker};

/// Poll the scoped queue throughout the worker lifetime without starving heartbeat or shutdown.
/// Duyệt hàng đợi theo project suốt vòng đời worker và vẫn xử lý heartbeat, shutdown.
pub async fn run(
    context: WorkerContext,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> Result<(), AppError> {
    let registry = ParserRegistry::with_supported_languages();
    let mut heartbeat_tick = tokio::time::interval(Duration::from_secs(15));
    let mut index_tick = tokio::time::interval(Duration::from_millis(250));
    index_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    heartbeat_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    while !*shutdown.borrow() {
        tokio::select! {
            biased;
            changed = shutdown.changed() => {
                if changed.is_err() { break; }
            }
            _ = heartbeat_tick.tick() => {
                heartbeat::update(&context.pool, context.project_id).await
                    .map_err(|error| AppError::InternalServerError(error.to_string()))?;
            }
            _ = index_tick.tick() => {
                if !worker_manager::is_current(&context.pool, context.project_id).await? { break; }
                for _ in 0..16 {
                    if *shutdown.borrow() { break; }
                    match index_worker::process_once(
                        context.project_id,
                        context.pool.clone(),
                        context.file_service.clone(),
                        &registry,
                    ).await {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(error) => {
                            tracing::warn!(project_id = context.project_id, %error, "Index job failed");
                            break;
                        }
                    }
                }
                if let Err(error) = graph_reconciliation::process_reconciliation_once(
                    &context.pool,
                    crate::modules::code_index::scope::CodeIndexScope::new(context.project_id)
                        .map_err(|error| AppError::BadRequest(error.to_string()))?,
                ).await {
                    tracing::warn!(project_id = context.project_id, %error, "Graph reconciliation job failed");
                }
            }
        }
    }
    Ok(())
}
