//! Native Anthropic CLI preflight, trusted binding and terminal output ownership.
//! Preflight CLI Anthropic native, binding tin cậy và ownership output terminal.

use crate::{
    cli::project_context::{create_project_cli_pool, resolve_project_context},
    modules::agent::{
        anthropic::{AnthropicTransport, MessagesRequest},
        bridge::NativeBridge,
        contract::{Cancellation, NativeError, NativeProvider},
        orchestrator::{Cleanup, Outcome, TurnBudget, TurnReport, TurnRunner, TurnStream},
    },
};
use std::{future::Future, time::Duration};
use tokio::{
    io::{AsyncWrite, AsyncWriteExt},
    sync::mpsc,
    time::{Instant, sleep_until},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
// Independent pinned policy, never derived from the selected operator model.
// Policy pin độc lập, không suy ra từ model operator vừa chọn.
const MODELS: &[&str] = &[
    "claude-sonnet-4-5-20250929",
    "claude-haiku-4-5-20251001",
    "claude-opus-4-5-20251101",
];

/// Immutable host binding; model/tool arguments cannot select or upgrade this profile.
/// Binding host bất biến; argument model/tool không thể chọn hoặc nâng profile này.
#[derive(Clone, Copy)]
pub(crate) struct Binding {
    pub actor: u64,
    pub project: u64,
    pub staged: bool,
}
impl Binding {
    /// Read only explicit trusted-shell identities and reject unknown profile values.
    /// Chỉ đọc identity shell tin cậy tường minh và chặn giá trị profile lạ.
    fn from_environment() -> std::result::Result<Self, NativeError> {
        let id = |name| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|v| *v != 0)
                .ok_or(NativeError::Permission)
        };
        let staged = match std::env::var("FORGERUST_NATIVE_PROFILE").as_deref() {
            Ok("read_only") | Err(std::env::VarError::NotPresent) => false,
            Ok("staged") => true,
            _ => return Err(NativeError::Config),
        };
        Ok(Self {
            actor: id("FORGERUST_NATIVE_ACTOR_ID")?,
            project: id("FORGERUST_NATIVE_PROJECT_ID")?,
            staged,
        })
    }
}

/// Validate native credentials/config before acquiring project or opening any HTTP request.
/// Kiểm tra credential/config native trước lấy project hoặc mở request HTTP.
pub(crate) fn preflight(
    key: Option<&str>,
    model: &str,
    endpoint: Option<&str>,
    seconds: u64,
) -> std::result::Result<(AnthropicTransport, TurnBudget), NativeError> {
    if seconds == 0 {
        return Err(NativeError::Config);
    }
    let provider = AnthropicTransport::new(endpoint, key, model, MODELS, 4096)?;
    let budget = TurnBudget {
        timeout: Duration::from_secs(seconds).min(TurnBudget::default().timeout),
        ..TurnBudget::default()
    };
    Ok((provider, budget))
}

/// Bind production authorization/catalog once; never silently downgrade integrated execution.
/// Bind authorization/catalog production một lần; không âm thầm hạ quyền integrated.
pub(crate) async fn bind(
    pool: sqlx::MySqlPool,
    binding: Binding,
    budget: TurnBudget,
) -> std::result::Result<TurnRunner, NativeError> {
    let (id, _) = resolve_project_context(Some(binding.project), &pool)
        .await
        .map_err(|_| NativeError::Permission)?;
    let (bridge, _host_control) = NativeBridge::create(
        pool,
        binding.actor,
        id,
        budget.timeout + budget.cleanup_timeout,
        binding.staged,
    )
    .await?;
    #[cfg(test)]
    let _ = TEST_DISCARD_PROBE.try_with(|slot| {
        if let Some(control) = &_host_control {
            *slot.lock().unwrap() = Some(control.discard_probe("sample.md"));
        }
    });
    // One-shot CLI grants no review/commit workflow after closing this session.
    // CLI một lượt không cấp luồng review/commit sau khi đóng phiên này.
    Ok(TurnRunner::integrated(bridge))
}

/// Execute only the native Rust route; ACP executables and discovery settings are never read.
/// Chỉ chạy route Rust native; không đọc executable ACP hoặc setting discovery.
pub(crate) async fn execute(prompt: String, seconds: u64) -> Result<()> {
    if std::env::var("FORGERUST_NATIVE_OBSERVER").as_deref() == Ok("1") {
        let (result, complete) = crate::modules::agent::observer::observe(
            execute_inner(prompt, seconds),
            &mut tokio::io::stderr(),
        )
        .await;
        return match (result, complete) {
            (Ok(()), false) => Err("native_observation_incomplete".into()),
            (result, _) => result,
        };
    }
    execute_inner(prompt, seconds).await
}

/// Preserve native execution semantics independently from optional observer delivery.
/// Giữ semantics thực thi native độc lập với delivery observer tùy chọn.
async fn execute_inner(prompt: String, seconds: u64) -> Result<()> {
    #[cfg(test)]
    if let Ok(seam) = TEST_PROVIDER.try_with(Clone::clone) {
        let (provider, budget) = preflight(
            Some("KEY_SENTINEL"),
            "claude-sonnet-4-5-20250929",
            None,
            seconds,
        )?;
        let provider = provider.test_endpoint(seam.endpoint);
        return execute_bound(prompt, provider, budget, seam.binding, seam.pool).await;
    }
    let config = NativeConfig::load()?;
    let (provider, budget) = config.preflight(seconds)?;
    let binding = Binding::from_environment()?;
    let pool = create_project_cli_pool()
        .await
        .map_err(|_| NativeError::Config)?;
    execute_bound(prompt, provider, budget, binding, pool).await
}

/// Run the one shared native CLI path after provider/config validation; no alternate agent loop.
/// Chạy một đường CLI native dùng chung sau validation config/provider; không loop agent khác.
async fn execute_bound(
    prompt: String,
    mut provider: AnthropicTransport,
    budget: TurnBudget,
    binding: Binding,
    pool: sqlx::MySqlPool,
) -> Result<()> {
    let result = async {
        let mut runner = bind(pool.clone(), binding, budget).await?;
        run_prepared(
            &mut runner,
            &mut provider,
            &prompt,
            &mut tokio::io::stdout(),
            async {
                let _ = tokio::signal::ctrl_c().await;
            },
            budget,
        )
        .await
    }
    .await;
    close_pool(pool, result, budget.cleanup_timeout).await
}

/// Run acceptance using an explicit signed host secret snapshot; legacy execution is kept separate.
/// Chạy nghiệm thu bằng snapshot secret host đã ký tường minh; giữ riêng execution cũ.
pub(crate) async fn execute_host_selected(
    prompt: &str,
    seconds: u64,
    binding: Binding,
    pool: sqlx::MySqlPool,
    expected_policy: &str,
    selected: Option<&crate::modules::agent::acceptance::provider_policy::HostProvider>,
) -> Result<()> {
    let result = async {
        let (mut provider, budget) = if let Some(selected) = selected {
            if selected.policy.sha()? != expected_policy {
                return Err(NativeError::Permission.into());
            }
            selected.transport()?
        } else {
            let config = NativeConfig::load()?;
            if config.policy_sha()? != expected_policy {
                return Err(NativeError::Permission.into());
            }
            config.preflight(seconds)?
        };
        let mut runner = bind(pool.clone(), binding, budget).await?;
        run_prepared(
            &mut runner,
            &mut provider,
            prompt,
            &mut tokio::io::sink(),
            async {
                let _ = tokio::signal::ctrl_c().await;
            },
            budget,
        )
        .await
    }
    .await;
    let cleanup = selected
        .map(|p| Duration::from_secs(p.policy.cleanup_seconds))
        .unwrap_or(Duration::from_secs(10));
    close_pool(pool, result, cleanup).await
}

/// Test factory data cannot be selected by an environment variable in production builds.
/// Dữ liệu factory test không thể được chọn qua environment trong build production.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct TestProvider {
    pub endpoint: std::net::SocketAddr,
    pub binding: Binding,
    pub pool: sqlx::MySqlPool,
}
#[cfg(test)]
tokio::task_local! { pub(crate) static TEST_PROVIDER: TestProvider; }
#[cfg(test)]
tokio::task_local! {
    pub(crate) static TEST_DISCARD_PROBE: std::sync::Arc<std::sync::Mutex<Option<crate::modules::tools::edit_overlay::DiscardProbe>>>;
}

/// Bound CLI pool shutdown and preserve primary failure when resource cleanup is uncertain.
/// Bound shutdown pool CLI và giữ lỗi chính khi cleanup tài nguyên không chắc chắn.
pub(crate) async fn close_pool(
    pool: sqlx::MySqlPool,
    result: Result<()>,
    budget: Duration,
) -> Result<()> {
    use crate::modules::agent::observer::{Event, emit};
    if tokio::time::timeout(budget, pool.close()).await.is_err() {
        emit(Event::PoolUnconfirmed);
        return Err(match result {
            Ok(()) => "native_cleanup_unconfirmed".to_owned(),
            Err(error) => format!("{error}; native_cleanup_unconfirmed"),
        }
        .into());
    }
    emit(Event::PoolClosed);
    result
}

/// Drive bounded output and signals concurrently without detached tasks; close even after success.
/// Điều khiển output bounded và signal đồng thời không task tách rời; đóng cả sau success.
pub(crate) async fn run_prepared<P, W, C>(
    runner: &mut TurnRunner,
    provider: &mut P,
    prompt: &str,
    output: &mut W,
    interrupt: C,
    budget: TurnBudget,
) -> Result<()>
where
    P: NativeProvider<Input = MessagesRequest>,
    P::Stream: TurnStream,
    W: AsyncWrite + Unpin,
    C: Future<Output = ()>,
{
    let cancel = Cancellation::default();
    let (sender, mut receiver) = mpsc::channel(1);
    let deadline = Instant::now() + budget.timeout;
    let (mut report, sink_failed, interrupted) = {
        let running = runner.run(provider, prompt, sender, cancel.clone(), budget);
        tokio::pin!(running);
        tokio::pin!(interrupt);
        let mut interrupted = false;
        let mut sink_failed = false;
        let mut sink_timeout = false;
        let mut channel_closed = false;
        let report = loop {
            tokio::select! { biased;
                _ = &mut interrupt, if !interrupted => {
                    interrupted = true;
                    crate::modules::agent::observer::emit(crate::modules::agent::observer::Event::CancelSignal);
                    cancel.cancel();
                    receiver.close();
                },
                report = &mut running => break report,
                chunk = receiver.recv(), if !channel_closed => match chunk {
                    Some(text) if !sink_failed => {
                        let result = tokio::select! { biased;
                            _ = &mut interrupt, if !interrupted => {
                                interrupted = true;
                                crate::modules::agent::observer::emit(crate::modules::agent::observer::Event::CancelSignal);
                                Err(std::io::Error::other("native_cancelled"))
                            },
                            _ = sleep_until(deadline) => {
                                sink_timeout = true;
                                Err(std::io::Error::other("native_timeout"))
                            },
                            result = async {
                                output.write_all(text.as_bytes()).await?;
                                output.flush().await
                            } => result,
                        };
                        if result.is_err() {
                            sink_failed = true;
                            cancel.cancel();
                            receiver.close();
                        }
                    },
                    Some(_) => {},
                    None => channel_closed = true,
                },
            }
        };
        // The runner may finish while the final bounded text chunk is still queued.
        // Runner có thể xong khi chunk text bounded cuối vẫn còn trong hàng đợi.
        while !sink_failed {
            let Some(text) = receiver.recv().await else {
                break;
            };
            let write = tokio::select! { biased;
                _ = &mut interrupt, if !interrupted => {
                    interrupted = true;
                    crate::modules::agent::observer::emit(crate::modules::agent::observer::Event::CancelSignal);
                    Err(std::io::Error::other("native_cancelled"))
                },
                _ = sleep_until(deadline) => {
                                sink_timeout = true;
                                Err(std::io::Error::other("native_timeout"))
                            },
                result = async { output.write_all(text.as_bytes()).await?; output.flush().await } => result,
            };
            if write.is_err() {
                sink_failed = true;
                cancel.cancel();
            }
        }
        // Drop the borrowing future before closing its owner; no operation is replayed.
        // Drop future đang mượn trước khi đóng owner; không replay operation.
        let mut report = report;
        if sink_timeout {
            report.outcome = Outcome::TimedOut;
        }
        (report, sink_failed && !sink_timeout, interrupted)
    };
    if report.cleanup == Cleanup::RetainedForHost {
        report.cleanup = match tokio::time::timeout(budget.cleanup_timeout, runner.close()).await {
            Ok(Ok(())) => Cleanup::Closed,
            _ => Cleanup::Unconfirmed,
        };
    }
    use crate::modules::agent::observer::{Event, emit};
    emit(if report.cleanup == Cleanup::Closed {
        Event::CleanupClosed
    } else {
        Event::CleanupUnconfirmed
    });
    if report.outcome != Outcome::Completed {
        emit(Event::TurnFailed);
    }
    finish(&report, sink_failed, interrupted)
}

/// Keep primary outcome and cleanup uncertainty visible with fixed, redacted diagnostics.
/// Giữ outcome chính và uncertainty cleanup bằng diagnostic cố định đã lọc.
pub(crate) fn finish(report: &TurnReport, sink_failed: bool, interrupted: bool) -> Result<()> {
    let primary = match report.outcome {
        _ if interrupted => "native_cancelled".to_owned(),
        _ if sink_failed => "native_output_disconnected".to_owned(),
        Outcome::Completed => String::new(),
        Outcome::Cancelled => "native_cancelled".to_owned(),
        Outcome::TimedOut => "native_timeout".to_owned(),
        Outcome::OutputDisconnected => "native_output_disconnected".to_owned(),
        Outcome::Failed(error) => error.to_string(),
    };
    if report.cleanup != Cleanup::Closed {
        return Err(format!("{primary}; native_cleanup_unconfirmed").into());
    }
    if primary.is_empty() {
        Ok(())
    } else {
        Err(primary.into())
    }
}

/// Native-only configuration loaded without mutating process environment or discovering cwd files.
/// Cấu hình riêng native được nạp không sửa environment process hoặc tự dò file cwd.
struct NativeConfig {
    process: std::collections::HashMap<String, String>,
    file: std::collections::HashMap<String, String>,
}
/// Pin non-secret provider policy after normal validation without making a network request.
/// Pin policy provider không secret sau validation thường, không gọi network.
pub(crate) fn host_policy_sha() -> std::result::Result<String, NativeError> {
    NativeConfig::load()?.policy_sha()
}

impl NativeConfig {
    /// Hash approved endpoint/model/protocol/limits only; credentials are never hashed or retained.
    /// Chỉ hash endpoint/model/protocol/limit đã duyệt; không hash hoặc giữ credential.
    fn policy_sha(&self) -> std::result::Result<String, NativeError> {
        let _ = self.preflight(20)?;
        let bytes = serde_json::to_vec(&serde_json::json!({
            "protocol": "anthropic-messages", "version": "2023-06-01",
            "model": self.value("FORGERUST_CLAUDE_MODEL"),
            "endpoint": self.value("FORGERUST_CLAUDE_BASE_URL").unwrap_or("https://api.anthropic.com/v1/messages"),
            "allowlist": self.value("FORGERUST_NATIVE_ALLOWED_MODELS"),
            "max_tokens":4096, "requests":8, "turn_seconds":20, "cleanup_seconds":10, "retry":false
        })).map_err(|_| NativeError::Config)?;
        Ok(crate::modules::files::checksum::calculate(&bytes))
    }

    /// Read one explicit absolute host config through FileService; never echo parse errors or secrets.
    /// Đọc một config host đường dẫn tuyệt đối qua FileService; không echo lỗi parse hoặc secret.
    fn load() -> std::result::Result<Self, NativeError> {
        let process = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect::<std::collections::HashMap<_, _>>();
        Self::load_with(process)
    }

    /// Load an immutable host snapshot for deterministic file-boundary tests.
    /// Nạp snapshot host bất biến để test boundary file xác định.
    fn load_with(
        process: std::collections::HashMap<String, String>,
    ) -> std::result::Result<Self, NativeError> {
        let file = match process.get("FORGERUST_NATIVE_CONFIG_FILE") {
            Some(path) if std::path::Path::new(path).is_absolute() => {
                crate::modules::files::service::FileService::read_control_plane_env(
                    std::path::Path::new(path),
                )
                .map_err(|_| NativeError::Config)?
            }
            Some(_) => return Err(NativeError::Config),
            None => Default::default(),
        };
        Ok(Self { process, file })
    }

    /// Prefer explicit process settings over the selected file, preserving invalid values for rejection.
    /// Ưu tiên cấu hình process tường minh hơn file đã chọn, giữ giá trị sai để từ chối.
    fn value(&self, name: &str) -> Option<&str> {
        self.process
            .get(name)
            .or_else(|| self.file.get(name))
            .map(String::as_str)
    }

    /// Require explicit Messages protocol and an independent gateway model policy before using its URL.
    /// Yêu cầu protocol Messages tường minh và policy model gateway độc lập trước dùng URL.
    fn preflight(
        &self,
        seconds: u64,
    ) -> std::result::Result<(AnthropicTransport, TurnBudget), NativeError> {
        let key = self.value("ANTHROPIC_API_KEY");
        let model = self
            .value("FORGERUST_CLAUDE_MODEL")
            .ok_or(NativeError::Config)?;
        let endpoint = self.value("FORGERUST_CLAUDE_BASE_URL");
        match self.value("FORGERUST_NATIVE_PROTOCOL") {
            None => preflight(key, model, endpoint, seconds),
            Some("anthropic-messages") => {
                if seconds == 0 {
                    return Err(NativeError::Config);
                }
                let allowed = self
                    .value("FORGERUST_NATIVE_ALLOWED_MODELS")
                    .ok_or(NativeError::Config)?
                    .split(',')
                    .map(str::trim)
                    .collect::<Vec<_>>();
                if allowed.is_empty() || allowed.len() > 32 || allowed.iter().any(|m| m.is_empty())
                {
                    return Err(NativeError::Config);
                }
                let provider = AnthropicTransport::host_endpoint(
                    endpoint.ok_or(NativeError::Config)?,
                    key,
                    model,
                    &allowed,
                    4096,
                )?;
                Ok((
                    provider,
                    TurnBudget {
                        timeout: Duration::from_secs(seconds).min(TurnBudget::default().timeout),
                        ..TurnBudget::default()
                    },
                ))
            }
            Some(_) => Err(NativeError::Config),
        }
    }
}

#[cfg(test)]
mod config_tests {
    use super::*;
    /// Construct immutable settings with fake credentials; never modify shared process environment.
    /// Tạo cấu hình bất biến với credential giả; không sửa environment process dùng chung.
    fn config() -> NativeConfig {
        NativeConfig {
            process: Default::default(),
            file: [
                ("ANTHROPIC_API_KEY", "KEY_SENTINEL"),
                ("FORGERUST_CLAUDE_MODEL", "gateway-model"),
                (
                    "FORGERUST_NATIVE_ALLOWED_MODELS",
                    "gateway-model,other-model",
                ),
                ("FORGERUST_NATIVE_PROTOCOL", "anthropic-messages"),
                (
                    "FORGERUST_CLAUDE_BASE_URL",
                    "https://gateway.example/v1/messages",
                ),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        }
    }
    /// Read the explicit synthetic env through FileService and reject missing/relative paths.
    /// Đọc env tổng hợp tường minh qua FileService và chặn path thiếu/tương đối.
    #[test]
    fn native_n6_explicit_env_file() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-agent-config.env");
        let settings = NativeConfig::load_with(
            [(
                "FORGERUST_NATIVE_CONFIG_FILE".into(),
                path.to_str().unwrap().to_owned(),
            )]
            .into_iter()
            .collect(),
        )
        .unwrap();
        assert_eq!(
            settings.value("FORGERUST_CLAUDE_MODEL"),
            Some("gateway-model")
        );
        settings.preflight(30).unwrap();
        for path in ["relative.env", "/nonexistent/native-config.env", ""] {
            assert!(matches!(
                NativeConfig::load_with(
                    [("FORGERUST_NATIVE_CONFIG_FILE".into(), path.into())]
                        .into_iter()
                        .collect()
                ),
                Err(NativeError::Config)
            ));
        }
        let empty = NativeConfig::load_with(Default::default()).unwrap();
        assert!(empty.file.is_empty());
    }
    /// Validate gateway configuration offline and require independent model/protocol/HTTPS policy.
    /// Kiểm tra cấu hình gateway offline và bắt buộc policy model/protocol/HTTPS độc lập.
    #[test]
    fn native_n6_gateway_config_policy() {
        let c = config();
        let (transport, budget) = c.preflight(30).unwrap();
        assert_eq!(budget.timeout, Duration::from_secs(30));
        assert!(!format!("{transport:?}").contains("KEY_SENTINEL"));
        for (key, value) in [
            ("FORGERUST_NATIVE_PROTOCOL", "openai"),
            ("FORGERUST_CLAUDE_MODEL", "unapproved"),
            ("FORGERUST_NATIVE_ALLOWED_MODELS", ""),
            (
                "FORGERUST_CLAUDE_BASE_URL",
                "http://gateway.example/v1/messages",
            ),
            (
                "FORGERUST_CLAUDE_BASE_URL",
                "https://user:pass@gateway.example/v1/messages",
            ),
            (
                "FORGERUST_CLAUDE_BASE_URL",
                "https://gateway.example/v1/messages?key=secret",
            ),
            (
                "FORGERUST_CLAUDE_BASE_URL",
                "https://gateway.example/v1/chat/completions",
            ),
        ] {
            let mut c = config();
            c.process.insert(key.into(), value.into());
            assert!(matches!(c.preflight(30), Err(NativeError::Config)));
        }
        let mut c = config();
        c.process.insert("ANTHROPIC_API_KEY".into(), "".into());
        assert!(matches!(c.preflight(30), Err(NativeError::Credential)));
        assert!(matches!(config().preflight(0), Err(NativeError::Config)));
        let mut c = config();
        c.file.remove("FORGERUST_NATIVE_PROTOCOL");
        assert!(matches!(c.preflight(30), Err(NativeError::Config)));
    }
}
