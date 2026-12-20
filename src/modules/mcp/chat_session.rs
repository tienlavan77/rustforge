//! In-process chat adapter over the project-scoped registry and staged workspace.
//! Adapter chat in-process qua registry theo project và workspace staged.

use super::{
    chat_capabilities::{EDIT_TOOLS, EXECUTION_TOOLS, READ_TOOLS, is_chat_tool},
    registry::ToolRegistry,
    server,
};
use crate::shared::error::AppError;
use serde_json::{Value, json};
use sqlx::MySqlPool;

/// Owned chat tools with policy-scoped execution and host-bound history identity.
/// Tool chat thuộc owner với execution theo policy và identity history host bind.
pub(crate) struct ChatMcp {
    registry: ToolRegistry,
    session: server::Session,
    pub(crate) schema: Value,
    next_request_id: u64,
}

impl ChatMcp {
    /// Bind host-authenticated history identity without accepting model scope overrides.
    /// Bind identity history đã xác thực bởi host, không nhận override scope từ model.
    pub(crate) fn bind_history(
        &mut self,
        context: crate::modules::chat_sessions::history_reader::HistoryContext,
    ) {
        self.session.history_context = Some(context);
        if let Some(schema) = self.schema.as_array_mut() {
            for name in ["session_search", "session_read"] {
                if !schema.iter().any(|tool| tool["name"] == name) {
                    if let Some(tool) = self.session.snapshot.tools.get(name) {
                        schema.push(serde_json::json!({"name":tool.name,"description":tool.description,"inputSchema":tool.input_schema}));
                    }
                }
            }
        }
    }

    /// Return the exact generation/fingerprint review required before host commit.
    /// Trả generation/fingerprint chính xác bắt buộc trước host commit.
    pub(crate) async fn edit_review(&self, pool: &MySqlPool) -> Result<Value, AppError> {
        let (workspace, id) = server::agent_workspace(&self.session);
        let id = id.ok_or(AppError::Conflict("Workspace is not active".into()))?;
        workspace
            .review_fingerprint(
                &crate::modules::files::service::FileService::new(pool.clone()),
                self.session
                    .project_id()
                    .ok_or(AppError::BadRequest("project context required".into()))?,
                &id,
            )
            .await
            .map_err(|e| AppError::Conflict(e.to_string()))
    }

    /// Commit the exact host-reviewed workspace generation and dispatch its receipt.
    /// Commit generation workspace đã review và dispatch receipt.
    pub(crate) async fn edit_commit(
        &mut self,
        pool: &MySqlPool,
        generation: u64,
        fingerprint: &str,
    ) -> Result<Value, AppError> {
        let (workspace, id) = server::agent_workspace(&self.session);
        let id = id.ok_or(AppError::Conflict("Workspace is not active".into()))?;
        let project = self
            .session
            .project_id()
            .ok_or(AppError::BadRequest("project context required".into()))?;
        let files = crate::modules::files::service::FileService::new(pool.clone());
        let review = workspace
            .review_fingerprint(&files, project, &id)
            .await
            .map_err(|e| AppError::Conflict(e.to_string()))?;
        if review["generation"].as_u64() != Some(generation)
            || review["fingerprint"].as_str() != Some(fingerprint)
        {
            return Err(AppError::Conflict("Edit review is stale".into()));
        }
        let committed = workspace
            .commit_expected(&files, project, &id, generation)
            .await
            .map_err(|e| AppError::Conflict(e.to_string()))?;
        let pending = if let Some(receipt) = &committed.receipt {
            crate::modules::tools::edit_commit::dispatch(
                pool,
                &files,
                Some(&self.session.code_cache),
                receipt,
            )
            .await
            .is_err()
        } else {
            false
        };
        Ok(
            json!({"status":committed.status,"receipt":committed.receipt,"post_processing_pending":pending}),
        )
    }
    /// Load only policy-visible chat tools, keeping host commit outside agent authority.
    /// Chỉ nạp tool chat policy cho phép, giữ quyền host commit ngoài agent.
    pub(crate) async fn create(pool: &MySqlPool, project: u64) -> Result<Self, AppError> {
        let (registry, mut session) =
            server::agent_chat_session(pool, project)
                .await
                .map_err(|error| {
                tracing::warn!(project_id=project, error_kind=%error, "Chat MCP registry initialization failed");
                AppError::ServiceUnavailable
            })?;
        session.snapshot.tools.retain(|name, _| is_chat_tool(name));
        if !READ_TOOLS
            .iter()
            .all(|name| session.snapshot.tools.contains_key(*name))
        {
            return Err(AppError::ServiceUnavailable);
        }
        server::agent_reader_request(pool,&registry,&mut session,&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}})).await;
        // Initialization may refresh a registry snapshot; narrow again before listing.
        // Initialize có thể refresh snapshot; thu hẹp lại trước khi list.
        session.snapshot.tools.retain(|name, _| is_chat_tool(name));
        let listed = server::agent_reader_request(
            pool,
            &registry,
            &mut session,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        )
        .await
        .ok_or(AppError::ServiceUnavailable)?;
        let tools = listed["result"]["tools"].as_array().ok_or_else(|| {
            #[cfg(test)]
            eprintln!("MCP tools/list missing result: {listed:?}");
            AppError::ServiceUnavailable
        })?;
        let schema = READ_TOOLS
            .iter()
            .chain(EDIT_TOOLS.iter())
            .chain(EXECUTION_TOOLS.iter())
            .filter_map(|name| tools.iter().find(|tool| tool["name"] == *name).cloned())
            .collect::<Vec<_>>();
        Ok(Self {
            registry,
            session,
            schema: Value::Array(schema),
            next_request_id: 3,
        })
    }

    /// Dispatch a registered tool through registry policy without caller-selected project scope.
    /// Dispatch tool đã đăng ký qua policy registry, không nhận scope project từ caller.
    #[tracing::instrument(target = "forgerust::tools", skip_all, fields(tool = %name, mcp_request_id = self.next_request_id), err)]
    pub(crate) async fn call(
        &mut self,
        pool: &MySqlPool,
        name: &str,
        arguments: Value,
    ) -> Result<Value, AppError> {
        if !is_chat_tool(name) {
            return Err(AppError::BadRequest("unsupported chat tool".into()));
        }
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        let tool_timeout = if matches!(name, "node" | "npm")
            || name == "cargo"
                && arguments["action"] == "test"
                && arguments["target"] == "all-targets"
        {
            std::time::Duration::from_secs(31 * 60)
        } else {
            std::time::Duration::from_secs(5 * 60)
        };
        let response=tokio::time::timeout(tool_timeout,
            server::agent_reader_request(pool,&self.registry,&mut self.session,
                &json!({"jsonrpc":"2.0","id":request_id,"method":"tools/call","params":{"name":name,"arguments":arguments}})))
            .await.map_err(|_|AppError::GatewayTimeout)?.ok_or(AppError::ServiceUnavailable)?;
        if let Some(error) = response.get("error") {
            tracing::warn!(target = "forgerust::tools", error_code = ?error["code"].as_i64(), error_kind = ?error["message"].as_str(), "MCP tool returned protocol error");
            let code = error["code"].clone();
            let message = error["message"].as_str().unwrap_or("tool_failed");
            let usage_ref = format!("src/modules/tools/tool-usage/{name}.md");
            return Ok(json!({
                "isError": true,
                "error_code": code,
                "error_message": message,
                "usage_ref": usage_ref,
                "content": [{
                    "type": "text",
                    "text": format!("{message}; read {usage_ref} and retry with corrected arguments")
                }]
            }));
        }
        Ok(response["result"].clone())
    }

    /// Preserve the old file-read helper while routing through the generic adapter.
    /// Giữ helper file-read cũ nhưng đi qua adapter tổng quát.
    pub(crate) async fn read(
        &mut self,
        pool: &MySqlPool,
        arguments: Value,
    ) -> Result<Value, AppError> {
        self.call(pool, "file_read", arguments).await
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    /// Keep every registered chat capability admitted and every unknown/mutation name denied.
    /// Giữ mọi capability chat đã đăng ký được admit và từ chối tên lạ/mutation ngoài catalog.
    #[test]
    fn chat_capability_contract_is_complete() {
        let names = [
            "file_read",
            "code_search",
            "code_read",
            "code_grep",
            "skills_discover",
            "skills_load",
            "skills_discover_and_load",
            "edit_begin",
            "edit_status",
            "edit_file",
            "write_file",
            "delete_file",
            "apply_patch",
            "edit_diff",
            "edit_discard",
        ];
        assert!(names.iter().all(|name| is_chat_tool(name)));
        for name in ["shell", "unknown_tool", "project_id"] {
            assert!(!is_chat_tool(name));
        }
    }
}
