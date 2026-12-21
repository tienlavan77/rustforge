//! File-read continuation inside the persistent chat turn, with durable call/result ordering.
//! Continuation đọc file trong lượt chat bền vững, giữ thứ tự call/result durable.

use super::*;
use crate::modules::{
    agent_profiles::{
        AgentProfileRecord,
        chat_tools::{self, Block},
    },
    chat_sessions::timeline::{TimelineEvent, TimelinePayload},
    mcp::{chat_capabilities::is_chat_tool, chat_session::ChatMcp},
    roles::repository::RoleRepository,
    users::repository::UserRepository,
};

use chrono::Utc;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

impl ChatSessionService {
    /// Recheck actor/project/profile binding before each provider round and tool dispatch.
    /// Kiểm tra lại actor/project/profile trước mỗi vòng provider và dispatch tool.
    pub(super) async fn tool_admission(&self, row: &ChatSession) -> Result<(), AppError> {
        self.ensure_project_active(row.project_id).await?;
        let user = UserRepository::find_by_id(&self.pool, row.owner_user_id)
            .await
            .map_err(|_| AppError::Forbidden)?;
        let roles = RoleRepository::find_by_user_id(&self.pool, row.owner_user_id)
            .await
            .map_err(|_| AppError::Forbidden)?;
        if !user.is_some_and(|u| u.is_active)
            || !roles
                .iter()
                .any(|r| r.role_key.eq_ignore_ascii_case("admin"))
        {
            return Err(AppError::Forbidden);
        }
        let profile = AgentProfileRepository::find_by_id(&self.pool, row.profile_id)
            .await
            .map_err(db_error)?
            .ok_or(AppError::NotFound)?;
        if !profile.enabled {
            tracing::warn!(
                target = "forgerust::chat",
                session_id = %row.id,
                project_id = row.project_id,
                profile_id = row.profile_id,
                session_profile_version = ?row.profile_version,
                current_profile_version = profile.version,
                error_code = "PROFILE_DISABLED",
                "chat tool admission rejected disabled profile"
            );
            return Err(AppError::Conflict("Agent profile is disabled".into()));
        }
        if Some(profile.version) != row.profile_version {
            tracing::warn!(
                target = "forgerust::chat",
                session_id = %row.id,
                project_id = row.project_id,
                profile_id = row.profile_id,
                session_profile_version = ?row.profile_version,
                current_profile_version = profile.version,
                error_code = "PROFILE_CHANGED",
                "chat tool admission rejected stale profile binding"
            );
            return Err(AppError::Conflict(
                "Agent profile changed; reopen with a new session".into(),
            ));
        }
        Ok(())
    }

    /// Persist one host-issued event before allowing the next effect.
    /// Lưu một event do host cấp trước khi cho phép effect kế tiếp.
    #[tracing::instrument(target = "forgerust::chat", skip_all, fields(session_id = %row.id, project_id = row.project_id, request_id = %request_id, turn_sequence = turn, stage = "timeline_event"), err)]
    async fn tool_event(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
        turn: u64,
        invocation: &str,
        request_id: &str,
        payload: TimelinePayload,
    ) -> Result<(), AppError> {
        let mut events = self.load_timeline(conn, row).await?;
        events.push(TimelineEvent {
            schema_version: 1,
            event_id: new_id()?,
            session_id: row.id.clone(),
            session_sequence: events.len() as u64 + 1,
            turn_sequence: turn,
            invocation_id: Some(invocation.into()),
            request_id: Some(request_id.into()),
            created_at: chrono::Utc::now().to_rfc3339(),
            payload,
        });
        tracing::debug!(
            target = "forgerust::chat",
            event_count = events.len(),
            "saving tool timeline event"
        );
        self.save_timeline(conn, row, &events).await?;
        tracing::debug!(
            target = "forgerust::chat",
            event_count = events.len(),
            "tool timeline event saved"
        );
        if let Some(event) = events.last() {
            self.progress_event(&row.id, event.clone());
        }
        Ok(())
    }

    /// Run bounded correlated provider rounds for long coding tasks.
    /// Chạy số vòng provider correlation bounded cho tác vụ code dài.
    #[tracing::instrument(target = "forgerust::chat", skip_all, fields(session_id = %row.id, project_id = row.project_id, request_id = %request_id), err)]
    pub(super) async fn tool_turn(
        &self,
        conn: &mut MySqlConnection,
        row: &mut ChatSession,
        profile: &AgentProfileRecord,
        transport: &ChatTransport,
        messages: &[ChatMessage],
        request_id: &str,
        cancel: &mut tokio::sync::watch::Receiver<bool>,
        resume: Option<crate::modules::chat_sessions::continuation::Envelope>,
    ) -> Result<(String, crate::modules::chat_sessions::model::ChatUsage), AppError> {
        let turn_started = std::time::Instant::now();
        let mut total_usage = resume
            .as_ref()
            .and_then(|e| e.usage.clone())
            .unwrap_or_default();
        let previous_elapsed = total_usage.turn_elapsed_ms.unwrap_or(0);
        tracing::info!(
            target = "forgerust::chat",
            session_id = %row.id,
            request_id = %request_id,
            project_id = row.project_id,
            profile_id = row.profile_id,
            "chat tool turn started"
        );
        self.tool_admission(row).await?;
        let existing = self.mcp_sessions.lock().await.get(&row.id).cloned();
        let mcp = match existing {
            Some(existing) => existing,
            None => {
                let created = Arc::new(Mutex::new(
                    ChatMcp::create(&self.pool, row.project_id).await.map_err(|error| {
                        tracing::error!(target: "forgerust::chat", session_id=%row.id, project_id=row.project_id, error=?error, "chat MCP session creation failed");
                        error
                    })?,
                ));
                let mut sessions = self.mcp_sessions.lock().await;
                if sessions.len() >= 1024 {
                    return Err(AppError::TooManyRequests);
                }
                sessions.entry(row.id.clone()).or_insert(created).clone()
            }
        };
        let mut mcp_guard = mcp.lock().await;
        let mcp = &mut *mcp_guard;
        mcp.bind_history(
            crate::modules::chat_sessions::history_reader::HistoryContext {
                owner: row.owner_user_id,
                project: row.project_id,
                profile: row.profile_id,
                profile_version: row.profile_version,
                session: row.id.clone(),
            },
        );
        let anthropic = profile.provider == "anthropic";
        let mut history = serde_json::to_value(messages).map_err(|_| AppError::BadGateway)?;
        let invocation = new_id()?;
        let turn = row.last_sequence;
        let mut seen = BTreeSet::new();
        let mut completed_tool_calls = Vec::new();
        let mut round: u64 = 0;
        let mut workspace_open = false;
        if let Some(saved) = resume {
            if saved.catalog_sha256.as_deref()
                != Some(&crate::modules::chat_sessions::continuation::digest(
                    &serde_json::to_vec(&mcp.schema).map_err(|_| AppError::BadGateway)?,
                ))
            {
                return Err(AppError::Conflict("Continuation catalog changed".into()));
            }
            history = saved
                .history
                .ok_or(AppError::Conflict("Continuation history missing".into()))?;
            // Never admit an old provider call ID again after restart.
            // Không nhận lại provider call ID cũ sau restart.
            for item in history.as_array().ok_or(AppError::BadGateway)? {
                if let Some(id) = item["call_id"]
                    .as_str()
                    .filter(|_| item["type"] == "function_call")
                {
                    seen.insert(id.to_owned());
                }
                if let Some(blocks) = item["content"].as_array() {
                    for block in blocks {
                        if block["type"] == "tool_use" {
                            if let Some(id) = block["id"].as_str() {
                                seen.insert(id.to_owned());
                            }
                        }
                    }
                }
            }
            round = saved.round;
            completed_tool_calls = saved.completed_tool_calls;
        }
        loop {
            round = round.saturating_add(1);
            self.tool_admission(row).await?;
            let history_bytes = crate::modules::chat_sessions::context::round_history(&history)?;
            crate::modules::chat_sessions::continuation::append(
                &self.files,
                conn,
                row,
                &crate::modules::chat_sessions::continuation::Envelope {
                    usage: Some(total_usage.clone()),
                    schema_version: 1,
                    provider: profile.provider.clone(),
                    profile_version: row.profile_version,
                    catalog_sha256: Some(crate::modules::chat_sessions::continuation::digest(
                        &serde_json::to_vec(&mcp.schema).map_err(|_| AppError::BadGateway)?,
                    )),
                    final_text: None,
                    workspace_open,
                    request_id: request_id.into(),
                    round,
                    state: "dispatching".into(),
                    history_sha256: crate::modules::chat_sessions::continuation::digest(
                        &history_bytes,
                    ),
                    history: Some(history.clone()),
                    response_sha256: None,
                    provider_message_id: None,
                    provider_projection: None,
                    completed_tool_calls: completed_tool_calls.clone(),
                    updated_at: Utc::now().to_rfc3339(),
                },
            )
            .await?;
            let mut text = String::new();
            tracing::debug!(
                target: "forgerust::chat",
                session_id = %row.id,
                request_id = %request_id,
                round = round,
                history_bytes = serde_json::to_vec(&history).map(|v| v.len()).unwrap_or(0),
                "chat provider round starting"
            );
            let (response, round_usage) = tokio::select! {
                biased;
                _ = super::live::cancelled(cancel) =>
                    return Err(AppError::Conflict("Chat turn cancelled".into())),
                response = tokio::time::timeout(
                    if blocks_timeout_all_targets(&mcp.schema, &history) {
                        std::time::Duration::from_secs(31 * 60)
                    } else {
                        std::time::Duration::from_secs(5 * 60)
                    },
                    transport.observed_round(&history, &mcp.schema, round),
                ) => response.map_err(|_| AppError::GatewayTimeout)??,
            };
            total_usage.absorb(round_usage);
            total_usage.turn_elapsed_ms =
                Some(previous_elapsed.saturating_add(turn_started.elapsed().as_millis() as u64));
            log_provider_response(&row.id, request_id, round, &response);
            let response_bytes = serde_json::to_vec(&response).map_err(|_| AppError::BadGateway)?;
            crate::modules::chat_sessions::continuation::append(
                &self.files,
                conn,
                row,
                &crate::modules::chat_sessions::continuation::Envelope {
                    usage: Some(total_usage.clone()),
                    schema_version: 1,
                    provider: profile.provider.clone(),
                    profile_version: row.profile_version,
                    catalog_sha256: Some(crate::modules::chat_sessions::continuation::digest(
                        &serde_json::to_vec(&mcp.schema).map_err(|_| AppError::BadGateway)?,
                    )),
                    final_text: None,
                    workspace_open,
                    request_id: request_id.into(),
                    round,
                    state: "response_received".into(),
                    history_sha256: crate::modules::chat_sessions::continuation::digest(
                        &history_bytes,
                    ),
                    history: Some(history.clone()),
                    response_sha256: Some(crate::modules::chat_sessions::continuation::digest(
                        &response_bytes,
                    )),
                    provider_message_id: response["id"].as_str().map(str::to_owned),
                    provider_projection: Some(if anthropic {
                        response["content"].clone()
                    } else {
                        response["output"].clone()
                    }),
                    completed_tool_calls: completed_tool_calls.clone(),
                    updated_at: Utc::now().to_rfc3339(),
                },
            )
            .await?;
            crate::modules::chat_sessions::user_message_index::participate(
                conn,
                row,
                profile.id,
                row.last_sequence,
                &Utc::now().to_rfc3339(),
            )
            .await?;
            let blocks = chat_tools::parse(&response, anthropic)?;
            let has_calls = blocks.iter().any(|b| matches!(b, Block::Call { .. }));
            chat_tools::append_assistant(&mut history, &response, anthropic)?;
            let mut results = Vec::new();
            for block in blocks {
                match block {
                    Block::Text(delta) => {
                        if text.len() + delta.len() > 1_048_576 {
                            return Err(AppError::TooManyRequests);
                        }
                        text.push_str(&delta);
                        if has_calls && !delta.is_empty() {
                            self.tool_event(
                                conn,
                                row,
                                turn,
                                &invocation,
                                request_id,
                                TimelinePayload::AssistantText {
                                    message: crate::modules::chat_sessions::timeline::MessageRef {
                                        sequence: turn,
                                        role: "assistant".into(),
                                    },
                                    content: delta,
                                    final_segment: false,
                                },
                            )
                            .await?;
                        }
                    }
                    Block::Call {
                        id,
                        name,
                        arguments,
                    } => {
                        if !seen.insert(id.clone()) {
                            return Err(AppError::BadGateway);
                        }
                        if !is_chat_tool(&name) {
                            return Err(AppError::BadRequest("Unsupported chat tool".into()));
                        }
                        let call = new_id()?;
                        tracing::info!(
                            target = "forgerust::chat",
                            session_id = %row.id,
                            request_id = %request_id,
                            tool = %name,
                            tool_call_id = %call,
                            "chat tool call dispatched"
                        );
                        self.tool_admission(row).await?;
                        self.tool_event(
                            conn,
                            row,
                            turn,
                            &invocation,
                            request_id,
                            TimelinePayload::ToolCall {
                                tool_call_id: call.clone(),
                                name: name.clone(),
                                arguments: arguments.clone(),
                            },
                        )
                        .await?;
                        let read = tokio::select! {
                            biased;
                            _ = super::live::cancelled(cancel) => Err(AppError::Conflict("Chat turn cancelled".into())),
                            result = mcp.call(&self.pool, &name, arguments) => result,
                        };
                        let result = match read {
                            Ok(result) => result,
                            Err(error) => {
                                let code = error.public_code();
                                tracing::warn!(
                                    target = "forgerust::chat",
                                    session_id = %row.id,
                                    request_id = %request_id,
                                    tool = %name,
                                    tool_call_id = %call,
                                    error_code = %code,
                                    error = %error,
                                    "chat tool failed"
                                );
                                let failure = serde_json::json!({
                                    "isError": true,
                                    "error_code": code,
                                    "content": [{"type":"text","text": format!("{name} failed · {} · read src/modules/tools/tool-usage/{name}.md", code)}]
                                });
                                let output = serde_json::to_string(&failure)
                                    .map_err(|_| AppError::BadGateway)?;
                                self.tool_event(
                                    conn,
                                    row,
                                    turn,
                                    &invocation,
                                    request_id,
                                    TimelinePayload::ToolResult {
                                        tool_call_id: call,
                                        summary: format!("{name} failed ({})", error.public_code()),
                                        content: Some(output),
                                        reference: None,
                                        is_error: true,
                                    },
                                )
                                .await?;
                                return Err(error);
                            }
                        };
                        let error = result["isError"].as_bool().unwrap_or(false)
                            || result["structuredContent"]["isError"]
                                .as_bool()
                                .unwrap_or(false);
                        let output =
                            serde_json::to_string(&result).map_err(|_| AppError::BadGateway)?;
                        if output.len() > 1_048_576 {
                            return Err(AppError::TooManyRequests);
                        }
                        let data = &result["structuredContent"];
                        let summary = if error {
                            format!("{name} failed")
                        } else {
                            let path = data["display_command"]
                                .as_str()
                                .or_else(|| data["path"].as_str())
                                .unwrap_or(match name.as_str() {
                                    "code_search" => "search results",
                                    "code_grep" => "grep results",
                                    "skills_discover" | "skills_discover_and_load" => {
                                        "skill catalog"
                                    }
                                    "skills_load" => "skill",
                                    _ => "completed",
                                });
                            let lines =
                                match (data["start_line"].as_u64(), data["end_line"].as_u64()) {
                                    (Some(start), Some(end)) => format!(" · lines {start}–{end}"),
                                    _ => String::new(),
                                };
                            let count = data["results"]
                                .as_array()
                                .map(|r| format!(" · {} results", r.len()))
                                .unwrap_or_default();
                            let bytes = data["bytes_returned"]
                                .as_u64()
                                .map(|n| format!(" · {n} bytes"))
                                .unwrap_or_default();
                            format!(
                                "{path}{lines}{count}{bytes}{}",
                                if data["truncated"] == true {
                                    " (truncated)"
                                } else {
                                    ""
                                }
                            )
                        };
                        self.tool_event(
                            conn,
                            row,
                            turn,
                            &invocation,
                            request_id,
                            TimelinePayload::ToolResult {
                                tool_call_id: call.clone(),
                                summary,
                                content: Some(output.clone()),
                                reference: None,
                                is_error: error,
                            },
                        )
                        .await?;
                        completed_tool_calls.push(call.clone());
                        crate::modules::chat_sessions::continuation::append(
                            &self.files,
                            conn,
                            row,
                            &crate::modules::chat_sessions::continuation::Envelope {
                                usage: Some(total_usage.clone()),
                                schema_version: 1,
                                provider: profile.provider.clone(),
                                profile_version: row.profile_version,
                                catalog_sha256: Some(
                                    crate::modules::chat_sessions::continuation::digest(
                                        &serde_json::to_vec(&mcp.schema)
                                            .map_err(|_| AppError::BadGateway)?,
                                    ),
                                ),
                                final_text: None,
                                workspace_open,
                                request_id: request_id.into(),
                                round,
                                state: "tool_result_saved".into(),
                                history_sha256: crate::modules::chat_sessions::continuation::digest(
                                    &history_bytes,
                                ),
                                history: Some(history.clone()),
                                response_sha256: Some(
                                    crate::modules::chat_sessions::continuation::digest(
                                        &response_bytes,
                                    ),
                                ),
                                provider_message_id: response["id"].as_str().map(str::to_owned),
                                provider_projection: Some(if anthropic {
                                    response["content"].clone()
                                } else {
                                    response["output"].clone()
                                }),
                                completed_tool_calls: completed_tool_calls.clone(),
                                updated_at: Utc::now().to_rfc3339(),
                            },
                        )
                        .await?;
                        self.tool_admission(row).await?;
                        results.push((id, output, error));
                        if !error {
                            match name.as_str() {
                                "edit_begin" => workspace_open = true,
                                "edit_commit" | "edit_discard" => workspace_open = false,
                                _ => {}
                            }
                        }
                    }
                }
            }
            if !has_calls {
                total_usage.turn_elapsed_ms = Some(
                    previous_elapsed.saturating_add(turn_started.elapsed().as_millis() as u64),
                );
                if text.trim().is_empty() {
                    return Err(AppError::BadGateway);
                }
                self.checkpoint(
                    conn,
                    row,
                    profile,
                    request_id,
                    round,
                    &history,
                    &mcp.schema,
                    &completed_tool_calls,
                    workspace_open,
                    Some(text.clone()),
                    &total_usage,
                )
                .await?;
                total_usage.turn_elapsed_ms = Some(
                    previous_elapsed.saturating_add(turn_started.elapsed().as_millis() as u64),
                );
                return Ok((text, total_usage));
            }
            chat_tools::append_results(&mut history, &results, anthropic)?;
            total_usage.turn_elapsed_ms =
                Some(previous_elapsed.saturating_add(turn_started.elapsed().as_millis() as u64));
            self.checkpoint(
                conn,
                row,
                profile,
                request_id,
                round,
                &history,
                &mcp.schema,
                &completed_tool_calls,
                workspace_open,
                None,
                &total_usage,
            )
            .await?;
        }
    }

    /// Save an exact provider-ready history only after every result is durable.
    /// Lưu history sẵn sàng gửi provider chỉ sau khi mọi result đã bền vững.
    async fn checkpoint(
        &self,
        conn: &mut MySqlConnection,
        row: &ChatSession,
        profile: &AgentProfileRecord,
        request: &str,
        round: u64,
        history: &serde_json::Value,
        catalog: &serde_json::Value,
        completed: &[String],
        workspace_open: bool,
        final_text: Option<String>,
        total_usage: &ChatUsage,
    ) -> Result<(), AppError> {
        use crate::modules::chat_sessions::continuation::{self, Envelope};
        continuation::append(
            &self.files,
            conn,
            row,
            &Envelope {
                usage: Some(total_usage.clone()),
                schema_version: 1,
                provider: profile.provider.clone(),
                profile_version: row.profile_version,
                catalog_sha256: Some(continuation::digest(
                    &serde_json::to_vec(catalog).map_err(|_| AppError::BadGateway)?,
                )),
                request_id: request.into(),
                round,
                state: if final_text.is_some() {
                    "completed"
                } else {
                    "ready"
                }
                .into(),
                history_sha256: continuation::digest(
                    &serde_json::to_vec(history).map_err(|_| AppError::BadGateway)?,
                ),
                history: Some(history.clone()),
                response_sha256: None,
                provider_message_id: None,
                provider_projection: None,
                completed_tool_calls: completed.to_vec(),
                updated_at: Utc::now().to_rfc3339(),
                final_text,
                workspace_open,
            },
        )
        .await
    }
}

/// Detect a pending all-target Cargo test so the provider round waits for its result.
/// Nhận diện Cargo all-targets đang chờ để provider round đợi đủ kết quả.
fn blocks_timeout_all_targets(_schema: &serde_json::Value, history: &serde_json::Value) -> bool {
    history.to_string().contains("\"action\":\"test\"")
        && history.to_string().contains("\"target\":\"all-targets\"")
}

/// Log bounded provider-response evidence before tool parsing without exposing the full body.
/// Ghi bằng chứng response provider bounded trước parse mà không lộ toàn bộ body.
fn log_provider_response(
    session_id: &str,
    request_id: &str,
    round: u64,
    response: &serde_json::Value,
) {
    let raw = serde_json::to_string(response).unwrap_or_else(|_| "<unserializable>".into());
    let mut digest = Sha256::new();
    digest.update(raw.as_bytes());
    let sha256 = format!("sha256:{:x}", digest.finalize());
    let preview = raw
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .take(240)
        .collect::<String>();
    let preview = preview.replace("Bearer ", "Bearer [redacted] ");
    tracing::info!(
        target = "forgerust::chat.provider_response",
        session_id = %session_id,
        request_id = %request_id,
        round,
        response_bytes = raw.len(),
        response_sha256 = %sha256,
        contains_tool_marker = raw.contains("tool_use") || raw.contains("function_call"),
        contains_text_marker = raw.contains("text") || raw.contains("message"),
        preview = %preview,
        "provider response received before tool parsing"
    );
}
