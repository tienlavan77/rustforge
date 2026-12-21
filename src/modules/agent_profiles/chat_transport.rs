//! Profile-selected Anthropic Messages and OpenAI Responses transport for terminal chat.
//! Transport chat terminal chọn Anthropic Messages hoặc OpenAI Responses từ endpoint profile.

use super::{chat::ChatMessage, model::AgentProfileRecord};
use crate::{modules::agent::anthropic::AnthropicTransport, shared::error::AppError};
use reqwest::{Client, Url, header::HeaderValue};
use serde_json::{Value, json};

/// Keep API-specific credentials and payloads behind the common text-chat contract.
/// Giữ credential và payload từng API phía sau contract chat văn bản chung.
pub(crate) enum ChatTransport {
    Anthropic(AnthropicTransport),
    OpenAi(OpenAiChat),
}

impl ChatTransport {
    /// Select transport from persisted provider and complete its base URL without mutating the profile.
    /// Chọn transport từ provider đã lưu và bổ sung route base URL, không sửa profile.
    pub(crate) fn from_profile(profile: &AgentProfileRecord) -> Result<Self, AppError> {
        let invalid = || {
            AppError::UnprocessableEntity(
                concat!(
                    "Chat gateway must be a full HTTPS endpoint ending in ",
                    "/v1/messages or /v1/responses"
                )
                .into(),
            )
        };
        let endpoint = Url::parse(&profile.gateway).map_err(|_| invalid())?;
        match profile.provider.as_str() {
            "openai" => return OpenAiChat::new(profile).map(Self::OpenAi),
            "anthropic" => {
                let endpoint = if endpoint.path().is_empty() || endpoint.path() == "/" {
                    format!("{}/v1/messages", profile.gateway.trim_end_matches('/'))
                } else {
                    profile.gateway.clone()
                };
                let transport = AnthropicTransport::host_endpoint(
                    &endpoint,
                    Some(&profile.secret_ref),
                    &profile.model,
                    &[profile.model.as_str()],
                    4096,
                )
                .and_then(|transport| transport.with_effort(profile.effort.as_deref()))
                .map_err(|_| invalid())?;
                Ok(Self::Anthropic(transport))
            }
            _ => Err(invalid()),
        }
    }

    /// Override a validated transport only in offline unit tests.
    /// Chỉ override transport đã validate trong unit test offline.
    #[cfg(test)]
    pub(crate) fn test_endpoint(self, address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback());
        match self {
            Self::Anthropic(transport) => Self::Anthropic(transport.test_endpoint(address)),
            Self::OpenAi(mut transport) => {
                transport.endpoint = Url::parse(&format!("http://{address}/v1/responses")).unwrap();
                Self::OpenAi(transport)
            }
        }
    }

    /// Return raw protocol content together with measured, normalized usage for one response.
    /// Trả nội dung protocol kèm usage chuẩn hóa và timing đo được của một response.
    pub(crate) async fn observed_round(
        &self,
        history: &Value,
        tools: &Value,
        round: u64,
    ) -> Result<(Value, crate::modules::chat_sessions::model::ChatUsage), AppError> {
        let started = std::time::Instant::now();
        let response = self.round(history, tools).await?;
        let mut usage = crate::modules::chat_sessions::model::ChatUsage::default();
        usage.record(
            round,
            &response,
            matches!(self, Self::Anthropic(_)),
            started.elapsed().as_millis() as u64,
        );
        Ok((response, usage))
    }

    /// Dispatch a protocol-specific tool round using the same profile as normal chat.
    /// Dispatch vòng tool theo protocol với cùng profile chat thường.
    pub(crate) async fn round(&self, history: &Value, tools: &Value) -> Result<Value, AppError> {
        match self {
            Self::Anthropic(transport) => {
                let anthropic_tools = tools
                    .as_array()
                    .ok_or(AppError::BadGateway)?
                    .iter()
                    .map(|tool| {
                        json!({
                            "name": tool["name"],
                            "description": tool["description"],
                            "input_schema": tool["inputSchema"]
                        })
                    })
                    .collect::<Vec<_>>();
                // Provider-owned web search is billed and executed by Anthropic; it is not an MCP tool.
                // Web search builtin do provider thực thi; không phải MCP tool của ForgeRust.
                let mut anthropic_tools = anthropic_tools;
                anthropic_tools
                    .push(json!({"type":"web_search_20250305","name":"web_search","max_uses":5}));
                transport
                    .chat_round(history, &Value::Array(anthropic_tools))
                    .await
            }
            Self::OpenAi(transport) => {
                let mut provider_tools = tools.as_array().ok_or(AppError::BadGateway)?.iter().map(|tool| json!({"type":"function","name":tool["name"],"description":tool["description"],"parameters":tool["inputSchema"],"strict":false})).collect::<Vec<_>>();
                provider_tools.push(json!({"type":"web_search_preview"}));
                let mut body = json!({"model":transport.model,"input":history,"stream":false,"store":false,"max_output_tokens":4096,
                    "tools": provider_tools});
                if let Some(effort) = &transport.effort {
                    body["reasoning"] = json!({"effort":effort});
                }
                super::context_budget::validate(
                    &body,
                    transport.endpoint.as_str(),
                    &transport.model,
                )?;
                let mut response = transport
                    .client
                    .post(transport.endpoint.clone())
                    .header(
                        reqwest::header::AUTHORIZATION,
                        transport.authorization.clone(),
                    )
                    .json(&body)
                    .send()
                    .await
                    .map_err(|_| AppError::UpstreamTransport)?;
                if !response.status().is_success() {
                    return Err(AppError::UpstreamHttp(response.status().as_u16()));
                }
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(|_| AppError::BadGateway)? {
                    if bytes.len() + chunk.len() > 1_048_576 {
                        return Err(AppError::BadGateway);
                    }
                    bytes.extend_from_slice(&chunk);
                }
                serde_json::from_slice(&bytes).map_err(|_| AppError::BadGateway)
            }
        }
    }

    /// Dispatch complete conversation history without adding tools or project context.
    /// Gửi lịch sử hội thoại đầy đủ, không thêm tool hoặc context project.
    pub(crate) async fn send(&self, messages: &[ChatMessage]) -> Result<String, AppError> {
        match self {
            Self::Anthropic(transport) => transport.chat_text(messages).await,
            Self::OpenAi(transport) => transport.send(messages).await,
        }
    }
}

/// OpenAI Responses configuration; no Debug implementation exposes key or endpoint.
/// Cấu hình OpenAI Responses; không triển khai Debug làm lộ key hoặc endpoint.
pub(crate) struct OpenAiChat {
    client: Client,
    endpoint: Url,
    authorization: HeaderValue,
    model: String,
    effort: Option<String>,
}

impl OpenAiChat {
    /// Validate an explicit HTTPS Responses endpoint and construct a client without active timeouts.
    /// Kiểm tra endpoint Responses HTTPS tường minh và tạo client không timeout chủ động.
    fn new(profile: &AgentProfileRecord) -> Result<Self, AppError> {
        let invalid = || AppError::UnprocessableEntity("Invalid OpenAI Responses profile".into());
        let endpoint = Url::parse(&profile.gateway).map_err(|_| invalid())?;
        let endpoint = if endpoint.path().is_empty() || endpoint.path() == "/" {
            Url::parse(&format!(
                "{}/v1/responses",
                profile.gateway.trim_end_matches('/')
            ))
            .map_err(|_| invalid())?
        } else {
            endpoint
        };
        if endpoint.scheme() != "https"
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || !endpoint.path().ends_with("/v1/responses")
            || profile.model.trim().is_empty()
            || profile.model.len() > 128
            || profile.model.chars().any(char::is_control)
            || profile.secret_ref.is_empty()
            || profile.secret_ref.len() > 8192
            || !profile.secret_ref.bytes().all(|b| b.is_ascii_graphic())
            || profile.effort.as_deref().is_some_and(|effort| {
                !["none", "minimal", "low", "medium", "high", "xhigh"].contains(&effort)
            })
        {
            return Err(invalid());
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {}", profile.secret_ref))
            .map_err(|_| invalid())?;
        authorization.set_sensitive(true);
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| AppError::ServiceUnavailable)?;
        Ok(Self {
            client,
            endpoint,
            authorization,
            model: profile.model.clone(),
            effort: profile.effort.clone(),
        })
    }

    /// Send non-streaming Responses history with Bearer auth and return ordered assistant text.
    /// Gửi lịch sử Responses không streaming với Bearer auth và trả text assistant đúng thứ tự.
    async fn send(&self, messages: &[ChatMessage]) -> Result<String, AppError> {
        let mut body = json!({
            "model": self.model,
            "input": messages,
            "stream": false,
            "store": false,
            "max_output_tokens": 4096,
        });
        if let Some(effort) = &self.effort {
            body["reasoning"] = json!({"effort": effort});
        }
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .header(reqwest::header::AUTHORIZATION, self.authorization.clone())
            .json(&body)
            .send()
            .await
            .map_err(|_| AppError::BadGateway)?;
        if !response.status().is_success() {
            tracing::warn!(
                http_status = response.status().as_u16(),
                "OpenAI chat upstream rejected"
            );
            return Err(AppError::BadGateway);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| AppError::BadGateway)? {
            if bytes.len().saturating_add(chunk.len()) > 1_048_576 {
                return Err(AppError::BadGateway);
            }
            bytes.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| AppError::BadGateway)?;
        response_text(&value)
    }
}

/// Extract REST output blocks; SDK-only output_text shortcuts and reasoning are not transcript text.
/// Trích block output REST; shortcut output_text của SDK và reasoning không phải text hội thoại.
fn response_text(value: &Value) -> Result<String, AppError> {
    if value["object"] != "response"
        || value["status"] != "completed"
        || value.get("error").is_some_and(|error| !error.is_null())
    {
        return Err(AppError::BadGateway);
    }
    let mut text = String::new();
    for item in value["output"].as_array().ok_or(AppError::BadGateway)? {
        if item["type"] != "message" || item["role"] != "assistant" {
            continue;
        }
        for block in item["content"].as_array().ok_or(AppError::BadGateway)? {
            match block["type"].as_str() {
                Some("output_text") => {
                    text.push_str(block["text"].as_str().ok_or(AppError::BadGateway)?)
                }
                Some("refusal") => {
                    text.push_str(block["refusal"].as_str().ok_or(AppError::BadGateway)?)
                }
                _ => {}
            }
        }
    }
    if text.trim().is_empty() {
        return Err(AppError::BadGateway);
    }
    Ok(text)
}

#[cfg(test)]
mod tests;
