//! Native Anthropic transport with host binding, bounded SSE and awaitable cancellation.
//! Transport Anthropic native bind host, SSE bounded và cancellation await được.

use super::contract::{
    Cancellation, Envelope, Limits, NativeError, NativeEventStream, NativeProvider, NativeRequest,
    ProviderEvent, ReadTool, StopReason, ToolArguments, ToolBoundary,
};
use reqwest::{Client, Response};
use std::{fmt, time::Duration};
use tokio::time::{Instant, sleep_until};
mod decoder;
mod payload;
use decoder::{Decoder, MAX_BLOCKS, MAX_WIRE};
pub(crate) use payload::{ContentBlock, MessagesRequest};
#[cfg(test)]
#[path = "anthropic/chat_tests.rs"]
mod chat_tests;
#[cfg(test)]
mod tests;

/// Enter the dedicated cfg(test) CLI executable; no equivalent production entry or env hook exists.
/// Vào executable CLI cfg(test) riêng; không có entry hoặc hook env tương đương trong production.
#[cfg(test)]
pub(crate) async fn offline_cli_fixture() {
    tests::n6r4::executable(true).await;
}

const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
// Official versioning reference: https://platform.claude.com/docs/en/api/versioning
// Tham chiếu version chính thức: tài liệu Anthropic tại URL trên.
const API_VERSION: &str = "2023-06-01";

/// Host policy bounds setup, idle and absolute request lifetime independently.
/// Policy host giới hạn setup, idle và lifetime request tuyệt đối độc lập.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeouts {
    headers: Duration,
    idle: Duration,
    total: Duration,
}
impl Default for Timeouts {
    /// Set finite production deadlines; pings cannot renew total duration.
    /// Đặt deadline production hữu hạn; ping không gia hạn tổng duration.
    fn default() -> Self {
        Self {
            headers: Duration::from_secs(15),
            idle: Duration::from_secs(5 * 60),
            total: Duration::from_secs(5 * 60),
        }
    }
}

/// Client owns credentials; no subprocess, implicit proxy, redirect or retry.
/// Client giữ credential; không subprocess, proxy ngầm, redirect hoặc retry.
pub(crate) struct AnthropicTransport {
    client: Client,
    endpoint: reqwest::Url,
    key: reqwest::header::HeaderValue,
    model: String,
    max_tokens: u32,
    timeouts: Timeouts,
    effort: Option<String>,
}
impl fmt::Debug for AnthropicTransport {
    /// Hide credential, URL and model configuration from diagnostics.
    /// Ẩn credential, URL và cấu hình model khỏi diagnostic.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AnthropicTransport([redacted])")
    }
}
impl AnthropicTransport {
    /// Allow only the pinned production endpoint and a host-allowlisted model.
    /// Chỉ cho endpoint production đã pin và model được host allowlist.
    pub(crate) fn new(
        endpoint: Option<&str>,
        key: Option<&str>,
        model: &str,
        allowed_models: &[&str],
        max_tokens: u32,
    ) -> Result<Self, NativeError> {
        if endpoint.unwrap_or(ENDPOINT) != ENDPOINT {
            return Err(NativeError::Config);
        }
        Self::host_endpoint(ENDPOINT, key, model, allowed_models, max_tokens)
    }

    /// Accept an explicitly host-selected HTTPS Messages endpoint, without redirects or proxies.
    /// Nhận endpoint Messages HTTPS do host chọn tường minh, không redirect hoặc proxy ngầm.
    pub(crate) fn host_endpoint(
        endpoint: &str,
        key: Option<&str>,
        model: &str,
        allowed_models: &[&str],
        max_tokens: u32,
    ) -> Result<Self, NativeError> {
        let url = reqwest::Url::parse(endpoint).map_err(|_| NativeError::Config)?;
        if url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.path().ends_with("/v1/messages")
        {
            return Err(NativeError::Config);
        }
        if model.is_empty()
            || model.len() > 128
            || model.chars().any(char::is_control)
            || !allowed_models.contains(&model)
            || max_tokens == 0
            || max_tokens > 32_000
        {
            return Err(NativeError::Config);
        }
        let raw = key
            .filter(|s| !s.is_empty() && s.len() <= 8192 && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or(NativeError::Credential)?;
        let mut key =
            reqwest::header::HeaderValue::from_str(raw).map_err(|_| NativeError::Credential)?;
        key.set_sensitive(true);
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .pool_max_idle_per_host(0)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| NativeError::Config)?;
        Ok(Self {
            client,
            endpoint: url,
            key,
            model: model.into(),
            max_tokens,
            timeouts: Timeouts::default(),
            effort: None,
        })
    }
    /// Send text-only Messages with no connection, idle or total timeout and no tool catalog.
    /// Gửi Messages chỉ văn bản, không timeout kết nối/idle/tổng và không catalog tool.
    pub(crate) async fn chat_text(
        &self,
        messages: &[crate::modules::agent_profiles::chat::ChatMessage],
    ) -> Result<String, crate::shared::error::AppError> {
        use crate::shared::error::AppError;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| AppError::ServiceUnavailable)?;
        let mut body = serde_json::json!({
            "model": self.model,
            "max_tokens": self.max_tokens,
            "stream": false,
            "messages": messages,
        });
        if let Some(effort) = &self.effort {
            body["output_config"] = serde_json::json!({"effort": effort});
        }
        let mut response = client
            .post(self.endpoint.clone())
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", API_VERSION)
            .json(&body)
            .send()
            .await
            .map_err(|_| AppError::BadGateway)?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            tracing::warn!(
                http_status = status,
                error_code = "UPSTREAM_HTTP",
                "text chat upstream rejected"
            );
            return Err(AppError::UpstreamHttp(status));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| AppError::UpstreamTransport)?
        {
            if bytes.len().saturating_add(chunk.len()) > 1_048_576 {
                return Err(AppError::UpstreamPayloadLimit);
            }
            bytes.extend_from_slice(&chunk);
        }
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| AppError::UpstreamProtocol)?;
        if value["type"] != "message" || value["role"] != "assistant" {
            return Err(AppError::UpstreamProtocol);
        }
        let blocks = value["content"]
            .as_array()
            .ok_or(AppError::UpstreamProtocol)?;
        let mut text = String::new();
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => {
                    text.push_str(block["text"].as_str().ok_or(AppError::UpstreamProtocol)?)
                }
                Some("thinking" | "redacted_thinking") => {}
                _ => return Err(AppError::UpstreamProtocol),
            }
        }
        if text.trim().is_empty() {
            return Err(AppError::UpstreamProtocol);
        }
        Ok(text)
    }

    /// Send one chat tool round with the existing endpoint/key policy and no gateway timeout.
    /// Gửi một vòng tool chat theo endpoint/key hiện tại, không timeout gateway.
    pub(crate) async fn chat_round(
        &self,
        messages: &serde_json::Value,
        tools: &serde_json::Value,
    ) -> Result<serde_json::Value, crate::shared::error::AppError> {
        use crate::shared::error::AppError;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| AppError::ServiceUnavailable)?;
        let mut body = serde_json::json!({"model":self.model,"max_tokens":self.max_tokens,"stream":false,"messages":messages,"tools":tools});
        if let Some(effort) = &self.effort {
            body["output_config"] = serde_json::json!({"effort":effort});
        }
        crate::modules::agent_profiles::context_budget::validate(
            &body,
            self.endpoint.as_str(),
            &self.model,
        )?;
        let mut response = client
            .post(self.endpoint.clone())
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", API_VERSION)
            .json(&body)
            .send()
            .await
            .map_err(|_| AppError::UpstreamTransport)?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            let code = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| value["error"]["type"].as_str().map(str::to_owned));
            tracing::warn!(http_status = status, provider_code = ?code, error_code = "UPSTREAM_HTTP", "chat tool round upstream rejected");
            return Err(AppError::UpstreamHttp(status));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| AppError::UpstreamTransport)?
        {
            if bytes.len() + chunk.len() > 1_048_576 {
                return Err(AppError::UpstreamPayloadLimit);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| AppError::UpstreamProtocol)
    }

    /// Bind an optional model-supported effort supplied only by trusted host policy.
    /// Bind effort tùy chọn được model hỗ trợ và chỉ do policy host tin cậy cấp.
    pub(crate) fn with_effort(mut self, effort: Option<&str>) -> Result<Self, NativeError> {
        if effort.is_some_and(|v| !["low", "medium", "high", "max"].contains(&v)) {
            return Err(NativeError::Config);
        }
        self.effort = effort.map(str::to_owned);
        Ok(self)
    }

    /// Narrow acceptance request deadlines without changing normal CLI/provider defaults.
    /// Thu hẹp deadline request nghiệm thu, không đổi mặc định CLI/provider thường.
    pub(crate) fn bounded_request(mut self, seconds: u64) -> Result<Self, NativeError> {
        if seconds == 0 || seconds > 15 {
            return Err(NativeError::Config);
        }
        let cap = Duration::from_secs(seconds);
        self.timeouts = Timeouts {
            headers: cap,
            idle: cap,
            total: cap,
        };
        Ok(self)
    }

    /// Return the loopback coordinate to a private CLI test factory without exposing credentials.
    /// Trả tọa độ loopback cho factory test CLI private, không lộ credential.
    #[cfg(test)]
    pub(crate) fn test_address(&self) -> std::net::SocketAddr {
        self.endpoint.socket_addrs(|| None).unwrap()[0]
    }
    /// Override only a validated test instance with loopback; absent from production binaries.
    /// Chỉ override instance test đã validate sang loopback; không có trong binary production.
    #[cfg(test)]
    pub(crate) fn test_endpoint(mut self, address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback());
        self.endpoint = reqwest::Url::parse(&format!("http://{address}/v1/messages")).unwrap();
        self
    }
    /// Serialize before connection and race headers against cancel and absolute deadlines.
    /// Serialize trước kết nối và race headers với cancel và deadline tuyệt đối.
    async fn send(
        &self,
        request: NativeRequest,
        input: MessagesRequest,
        cancel: Cancellation,
    ) -> Result<AnthropicStream, NativeError> {
        if cancel.is_cancelled() {
            return Err(NativeError::Cancelled);
        }
        let body = input.encode_with_effort(
            &self.model,
            self.max_tokens,
            &request.boundary,
            self.effort.as_deref(),
        )?;
        tracing::debug!(
            target = "forgerust::agent::anthropic",
            request_number = 1usize,
            request_tools_count = input.tools_count(),
            model_configured = true,
            endpoint_path = "/v1/messages",
            "anthropic messages request prepared"
        );
        let started = Instant::now();
        let deadline = started + self.timeouts.total;
        let pending = self
            .client
            .post(self.endpoint.clone())
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", API_VERSION)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .body(body)
            .send();
        let response = tokio::select! { biased;
            _=cancel.cancelled()=>return Err(NativeError::Cancelled),
            _=sleep_until(deadline.min(started+self.timeouts.headers))=>return Err(NativeError::Timeout),
            result=pending=>result.map_err(|_|NativeError::Transport)?,
        };
        if cancel.is_cancelled() {
            return Err(NativeError::Cancelled);
        }
        let status = response.status().as_u16();
        let content_type_class = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .map(|value| value.split(';').next().unwrap_or("").trim())
            .unwrap_or("missing");
        tracing::debug!(
            target = "forgerust::agent::anthropic",
            http_status = status,
            content_type_class,
            "anthropic messages response headers received"
        );
        match status {
            200 => {}
            401 | 403 => return Err(NativeError::Credential),
            400 | 404 | 422 => return Err(NativeError::Config),
            _ => return Err(NativeError::Provider),
        }
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if kind != "text/event-stream" {
            return Err(NativeError::Protocol);
        }
        Ok(AnthropicStream {
            response: Some(response),
            chunk: Default::default(),
            decoder: Decoder::new(&request.boundary),
            request,
            cancel,
            deadline,
            idle: self.timeouts.idle,
            finished: false,
            terminal_error: None,
            accepted_events: 0,
            accepted_bytes: 0,
        })
    }
}
impl NativeProvider for AnthropicTransport {
    type Stream = AnthropicStream;
    type Input = MessagesRequest;
    /// Open exactly one HTTP request with host context and explicit bounded input.
    /// Mở đúng một HTTP request với context host và input bounded rõ ràng.
    async fn open(
        &mut self,
        request: NativeRequest,
        input: Self::Input,
        cancel: Cancellation,
    ) -> Result<Self::Stream, NativeError> {
        self.send(request, input, cancel).await
    }
}

/// Directly polled HTTP response; cancel/timeout/drop releases it without reader tasks.
/// Response HTTP poll trực tiếp; cancel/timeout/drop nhả nó không có reader task.
pub(crate) struct AnthropicStream {
    response: Option<Response>,
    chunk: axum::body::Bytes,
    decoder: Decoder,
    request: NativeRequest,
    cancel: Cancellation,
    deadline: Instant,
    idle: Duration,
    finished: bool,
    terminal_error: Option<NativeError>,
    accepted_events: usize,
    accepted_bytes: usize,
}
impl fmt::Debug for AnthropicStream {
    /// Hide response internals and all provider content.
    /// Ẩn internals response và mọi nội dung provider.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AnthropicStream([redacted])")
    }
}
impl AnthropicStream {
    /// Return only the bounded, original-order assistant projection after message_stop.
    /// Chỉ trả projection assistant bounded đúng thứ tự gốc sau message_stop.
    pub(crate) fn projection(&self) -> Result<&[ContentBlock], NativeError> {
        self.decoder.projection()
    }
    /// Consume bytes under request and idle deadlines; ignored SSE events never mean EOF.
    /// Đọc bytes dưới deadline request và idle; event SSE bị bỏ qua không có nghĩa EOF.
    async fn read_event(&mut self) -> Result<Option<Envelope>, NativeError> {
        loop {
            if self.cancel.is_cancelled() {
                return Err(NativeError::Cancelled);
            }
            if Instant::now() >= self.deadline {
                return Err(NativeError::Timeout);
            }
            if self.finished {
                return Ok(None);
            }
            while !self.chunk.is_empty() {
                if self.cancel.is_cancelled() {
                    return Err(NativeError::Cancelled);
                }
                if Instant::now() >= self.deadline {
                    return Err(NativeError::Timeout);
                }
                let byte = self.chunk[0];
                self.chunk = self.chunk.slice(1..);
                if let Some(event) = self.decoder.byte(byte)? {
                    let size = match &event {
                        ProviderEvent::TextDelta(t) => t.len(),
                        ProviderEvent::ToolCall { provider_id, .. } => provider_id.len(),
                        _ => 0,
                    };
                    if self.accepted_events >= Limits::default().turn_events
                        || self.accepted_bytes + size > Limits::default().turn_bytes
                    {
                        return Err(NativeError::Limit);
                    }
                    self.accepted_events += 1;
                    self.accepted_bytes += size;
                    if self.decoder.done {
                        self.finished = true;
                        self.response.take();
                        self.chunk = Default::default();
                    }
                    if self.cancel.is_cancelled() {
                        return Err(NativeError::Cancelled);
                    }
                    return Ok(Some(Envelope {
                        correlation: self.request.correlation,
                        event,
                    }));
                }
            }
            let response = self.response.as_mut().ok_or(NativeError::Protocol)?;
            let next = tokio::select! {biased;
                _=self.cancel.cancelled()=>return Err(NativeError::Cancelled),
                _=sleep_until(self.deadline.min(Instant::now()+self.idle))=>return Err(NativeError::Timeout),
                result=response.chunk()=>result.map_err(|_|NativeError::Transport)?,
            };
            let chunk = next.ok_or(NativeError::Protocol)?;
            if chunk.len() > MAX_WIRE {
                return Err(NativeError::Limit);
            }
            self.chunk = chunk;
        }
    }
}
impl NativeEventStream for AnthropicStream {
    /// Fail once and release the response; never emit events after error/cancel.
    /// Fail một lần và nhả response; không phát event sau lỗi/cancel.
    async fn next(&mut self) -> Result<Option<Envelope>, NativeError> {
        if let Some(error) = self.terminal_error {
            return Err(error);
        }
        let result = self.read_event().await;
        if let Err(error) = result {
            self.response.take();
            self.chunk = Default::default();
            self.finished = true;
            self.terminal_error = Some(error);
        }
        result
    }
}
