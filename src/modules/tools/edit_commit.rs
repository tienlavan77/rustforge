//! Resume durable edit post-processing independently of session or RAM workspace lifetime.
//! Tiếp tục hậu xử lý edit bền vững độc lập với lifetime session hoặc workspace RAM.

use super::code_read::{CodeCache, CodeCacheKey};
use crate::modules::{
    code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
    files::{service::FileService, workspace_transaction::CommitReceipt},
};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;

/// Invalidate all affected cache entries before dispatching exact immutable receipt obligations.
/// Invalidate mọi cache entry bị ảnh hưởng trước khi dispatch nghĩa vụ receipt bất biến chính xác.
pub async fn dispatch(
    pool: &MySqlPool,
    files: &FileService,
    cache: Option<&CodeCache>,
    receipt: &CommitReceipt,
) -> Result<(), crate::shared::error::AppError> {
    let scope = CodeIndexScope::new(receipt.project_id)?;
    if let Some(cache) = cache {
        for entry in &receipt.paths {
            cache.remove(&CodeCacheKey {
                project_id: receipt.project_id,
                normalized_relative_path: entry.path.clone(),
            });
        }
    }
    let queue = IndexJobQueue::new(pool.clone());
    for (index, entry) in receipt
        .paths
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.acknowledged)
    {
        // Preserve already delivered Revision-8 keys when recovering an older manifest.
        // Giữ key Revision-8 đã giao khi recovery manifest cũ.
        let legacy = format!("{}:{index}", receipt.transaction_id);
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM code_index_jobs WHERE project_id=? AND request_key=?)",
        )
        .bind(receipt.project_id)
        .bind(&legacy)
        .fetch_one(pool)
        .await
        .map_err(|e| {
            crate::shared::error::AppError::InternalServerError(format!(
                "Receipt identity lookup failed: {e}"
            ))
        })?;
        let request_key = if exists {
            legacy
        } else {
            receipt_request_key(receipt, entry)
        };
        queue
            .enqueue_receipt(
                scope,
                &entry.path,
                &entry.event,
                entry.new_sha256.as_deref(),
                &request_key,
            )
            .await?;
        files
            .acknowledge_workspace_job(receipt.project_id, &receipt.transaction_id, &entry.path)
            .await?;
        // Queue delivery is not publication: failed/processing jobs retain their durable receipt.
        // Giao queue chưa là publication: job lỗi/processing vẫn giữ receipt bền vững.
        let terminal: Option<String> = sqlx::query_scalar(
            "SELECT status FROM code_index_jobs WHERE project_id=? AND request_key=?",
        )
        .bind(receipt.project_id)
        .bind(&request_key)
        .fetch_optional(pool)
        .await
        .map_err(|e| {
            crate::shared::error::AppError::InternalServerError(format!(
                "Receipt job lookup failed: {e}"
            ))
        })?;
        let published: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM code_index_metadata WHERE project_id=? AND status='ready' AND graph_index_version=index_version)")
            .bind(receipt.project_id).fetch_one(pool).await
            .map_err(|e| crate::shared::error::AppError::InternalServerError(format!("Receipt publication lookup failed: {e}")))?;
        let current = files
            .read_workspace_base(receipt.project_id, &entry.path)
            .await?;
        let current_sha = current
            .as_deref()
            .map(crate::modules::files::checksum::calculate);
        let indexed: Option<String> = sqlx::query_scalar(
            "SELECT sha256 FROM code_index_files WHERE project_id=? AND BINARY path=?",
        )
        .bind(receipt.project_id)
        .bind(&entry.path)
        .fetch_optional(pool)
        .await
        .map_err(|e| {
            crate::shared::error::AppError::InternalServerError(format!(
                "Receipt index lookup failed: {e}"
            ))
        })?;
        if matches!(terminal.as_deref(), Some("completed" | "skipped"))
            && published
            && indexed == current_sha
        {
            files
                .acknowledge_workspace_publication(
                    receipt.project_id,
                    &receipt.transaction_id,
                    &entry.path,
                )
                .await?;
        }
    }
    Ok(())
}

/// Recover interrupted publication then retry durable jobs; never replay committed source writes.
/// Recovery publish gián đoạn rồi retry job bền vững; không ghi lại source committed.
pub async fn resume(
    pool: &MySqlPool,
    files: &FileService,
    cache: Option<&CodeCache>,
    project_id: u64,
) -> Result<usize, crate::shared::error::AppError> {
    let receipts = files.recover_workspace_commits(project_id).await?;
    let count = receipts.len();
    for receipt in receipts {
        dispatch(pool, files, cache, &receipt).await?;
    }
    Ok(count)
}

/// Derive a bounded immutable request identity from transaction, path and published checksum.
/// Tạo identity request bất biến bounded từ transaction, path và checksum đã publish.
pub(crate) fn receipt_request_key(
    receipt: &CommitReceipt,
    entry: &crate::modules::files::workspace_transaction::CommittedPath,
) -> String {
    let mut digest = Sha256::new();
    digest.update(receipt.transaction_id.as_bytes());
    digest.update([0]);
    digest.update(entry.path.as_bytes());
    digest.update([0]);
    digest.update(entry.event.as_bytes());
    digest.update([0]);
    if let Some(checksum) = &entry.new_sha256 {
        digest.update(checksum.as_bytes());
    }
    format!("sha256:{:x}", digest.finalize())
}
