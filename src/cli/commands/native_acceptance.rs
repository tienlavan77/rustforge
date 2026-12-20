//! Dedicated native acceptance CLI; credentials use FileService and live approval is explicit and one-shot.
//! CLI nghiệm thu native riêng; credential dùng FileService, approval live tường minh và dùng một lần.

use crate::{
    config::Settings,
    modules::{
        agent::acceptance::live_runner::{AcceptanceRunner, Approval, RunnerConfig},
        files::service::FileService,
    },
};
use sqlx::mysql::MySqlPoolOptions;
use std::{io::IsTerminal, path::PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

/// Authenticate through the shared principal resolver and display the exact redacted manifest before approval.
/// Xác thực qua resolver principal dùng chung và hiển thị đúng manifest redacted trước approval.
pub(crate) async fn execute(
    binary_sha256: String,
    source_manifest_sha256: String,
    source_manifest: PathBuf,
    provider_file: PathBuf,
    max_cost_microusd: u64,
    provider_budget_reference: String,
    live: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if live && !std::io::stdin().is_terminal() {
        return Err("native_acceptance_interactive_consent_required".into());
    }
    if !provider_file.is_absolute() {
        return Err("native_acceptance_absolute_host_config_required".into());
    }
    let secrets = FileService::read_control_plane_env(&provider_file)
        .map_err(|_| "native_acceptance_host_config")?;
    let token = secrets
        .get("FORGERUST_NATIVE_OPERATOR_TOKEN")
        .filter(|s| !s.is_empty())
        .ok_or("native_acceptance_operator_token_required")?
        .clone();
    drop(secrets);
    let settings = Settings::from_env().map_err(|_| "native_acceptance_settings")?;
    let owner = MySqlPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(3))
        .connect(&settings.database.url)
        .await
        .map_err(|_| "native_acceptance_database")?;
    let binary = std::env::current_exe().map_err(|_| "native_acceptance_binary")?;
    let config = RunnerConfig {
        binary,
        binary_sha256,
        source_manifest_sha256,
        source_manifest,
        provider_file,
        max_cost_microusd,
        provider_budget_reference,
    };
    let mut runner = AcceptanceRunner::default();
    let result = {
        let running=runner.run(owner.clone(),settings.auth,token,config,move |manifest|async move{
            let Ok(json)=serde_json::to_string_pretty(&manifest) else{return None;};
            let Ok(fingerprint)=manifest.fingerprint() else{return None;};
            let display=format!("{json}\nConsent fingerprint: {fingerprint}\n");
            let mut terminal=tokio::io::stderr();
            if terminal.write_all(display.as_bytes()).await.is_err(){return None;}
            if !live{return None;}
            // The upstream quota reference must represent an actual provider-side hard billing limit.
            // Tham chiếu quota phải trỏ đến giới hạn billing cứng thực tế phía provider.
            let Ok(expected)=manifest.approval_prompt() else{return None;};
            let prompt=format!("Synthetic contents: src/lib.rs contains synthetic_sum adding two integers; sample.md contains first/ORIGINAL. A reads/explains; B stages STAGED without commit; C-SSE streams text; C-RPC reads sample.md. Tool catalogs and bounded synthetic tool continuations are sent to the displayed endpoint. Confirm the provider-side hard budget, then type: {expected}\n");
            if terminal.write_all(prompt.as_bytes()).await.is_err()||terminal.flush().await.is_err(){return None;}
            let mut input=tokio::io::BufReader::new(tokio::io::stdin().take(256));
            let mut line=String::new();
            if input.read_line(&mut line).await.is_err(){return None;}
            let response=line.strip_suffix("\r\n").or_else(||line.strip_suffix('\n')).unwrap_or(&line);
            Approval::from_input(&manifest,response).ok()
        });
        tokio::pin!(running);
        tokio::select! {biased;
            _=tokio::signal::ctrl_c()=>Err(std::io::Error::other("native_acceptance_cancelled")),
            result=&mut running=>result,
        }
    };
    let stopped = runner.shutdown().await;
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), owner.close()).await;
    stopped?;
    if closed.is_err() {
        return Err("native_acceptance_owner_pool_cleanup".into());
    }
    let report = result?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.live && report.cases.iter().any(|c| c.status != "PASS live") {
        return Err("native_acceptance_live_not_verified".into());
    }
    Ok(())
}
