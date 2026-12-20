//! Thin history tool adapter; authorization and storage remain in the shared domain reader.
//! Adapter tool history mỏng; authorization/storage ở reader domain dùng chung.
use crate::{
    modules::{
        chat_sessions::history_reader::{self, HistoryContext},
        files::service::FileService,
    },
    shared::error::AppError,
};
use serde_json::Value;
use sqlx::MySqlPool;
/// Dispatch history tools with host-bound identity and no model-selected authority.
/// Dispatch tool history với identity host bind, không cho model chọn quyền.
pub(crate) async fn call(
    pool: &MySqlPool,
    files: &FileService,
    context: &HistoryContext,
    name: &str,
    args: &Value,
) -> Result<Value, AppError> {
    history_reader::call(pool, files, context, name, args).await
}
