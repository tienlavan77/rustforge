//! Authenticated acceptance orchestration with owned disposable fixtures and explicit per-plan live consent.
//! Điều phối nghiệm thu xác thực với fixture disposable sở hữu riêng và consent live theo đúng plan.

use super::{
    ReadContract,
    cancel_evidence::CancelCase,
    host_authorization::{NativeIssuer, Profile},
    provider_policy::{HostProvider, Policy},
    staged_evidence::StageContract,
    supervisor::{NativeSupervisor, Plan, ProviderConsent},
};
use crate::{
    config::AuthSettings,
    modules::{
        auth::{middleware::authenticate_principal, token::generate_access_token},
        code_index::{job_queue::IndexJobQueue, scope::CodeIndexScope},
        files::{agent_workspace::AgentWorkspace, checksum, service::FileService},
    },
};
use futures_util::FutureExt;
use serde::Serialize;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use std::{
    io,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{sync::oneshot, task::JoinHandle};
use uuid::Uuid;

const SOURCE:&[u8]=b"//! Synthetic sum.\n//! Cong tong hop.\n/// Sum values.\n/// Cong gia tri.\npub fn synthetic_sum(a:i32,b:i32)->i32 { a+b }\n";
const SAMPLE: &[u8] = b"first\nORIGINAL\n";
const STAGED: &[u8] = b"first\nSTAGED\n";
const EXPLANATION: &str = "synthetic_sum returns the sum of its two input values.";

/// Host-only configuration, never supplied by a model or deserialized from tool input.
/// Cấu hình chỉ host, không do model cấp hoặc deserialize từ input tool.
pub struct RunnerConfig {
    pub binary: PathBuf,
    pub binary_sha256: String,
    pub source_manifest_sha256: String,
    pub source_manifest: PathBuf,
    pub provider_file: PathBuf,
    pub max_cost_microusd: u64,
    /// Reference to a provider-side hard quota; local request/token caps do not enforce currency cost.
    /// Tham chiếu hard quota phía provider; cap request/token local không ép được chi phí tiền.
    pub provider_budget_reference: String,
}

/// Redacted exact approval scope, including the complete synthetic-data contract and all request caps.
/// Scope approval redacted chính xác, gồm contract dữ liệu tổng hợp và mọi cap request.
#[derive(Clone, Serialize)]
pub struct Manifest {
    pub version: u8,
    pub run: Uuid,
    pub binary_path: PathBuf,
    pub source_manifest_path: PathBuf,
    pub policy_version: &'static str,
    pub operator_fingerprint: String,
    pub currency: &'static str,
    pub budget_unit: &'static str,
    pub http_method: &'static str,
    pub binary_sha256: String,
    pub source_manifest_sha256: String,
    pub policy: Policy,
    pub operator: u64,
    pub project: u64,
    pub actor: u64,
    pub schema: String,
    pub root: String,
    pub source_sha256: String,
    pub sample_sha256: String,
    pub staged_sha256: String,
    pub cases: [&'static str; 4],
    pub attempt_cap: u32,
    pub total_request_cap: u32,
    pub max_cost_microusd: u64,
    pub provider_budget_reference: String,
    pub expires_at: u64,
    pub request_contract: &'static str,
}
impl Manifest {
    /// Return the exact one-shot response displayed after reviewing this packet and upstream quota.
    /// Trả đúng phản hồi dùng một lần sau khi xem packet và quota upstream.
    pub fn approval_prompt(&self) -> io::Result<String> {
        Ok(format!(
            "APPROVE {} {}",
            self.fingerprint()?,
            self.max_cost_microusd
        ))
    }
    /// Fingerprint only immutable redacted facts; no credential, transcript or raw source is hashed.
    /// Fingerprint riêng facts redacted bất biến; không hash credential, transcript hoặc source thô.
    pub fn fingerprint(&self) -> io::Result<String> {
        Ok(checksum::calculate(
            &serde_json::to_vec(self).map_err(|_| failure("manifest"))?,
        ))
    }
}

/// Non-serializable one-shot consent created only by trusted operator-facing host code.
/// Consent dùng một lần không serialize, chỉ code host tương tác operator được tạo.
pub struct Approval {
    fingerprint: String,
    expires_at: u64,
}
impl Approval {
    /// Accept only the exact displayed operator response, never an opaque caller approval object.
    /// Chỉ nhận phản hồi operator đúng chuỗi đã hiển thị, không nhận object approval tùy ý.
    pub fn from_input(manifest: &Manifest, input: &str) -> io::Result<Self> {
        let expected = manifest.approval_prompt()?;
        if input != expected {
            return Err(failure("consent_input"));
        }
        if manifest.expires_at <= now()? {
            return Err(failure("expired_consent"));
        }
        Ok(Self {
            fingerprint: manifest.fingerprint()?,
            expires_at: manifest.expires_at,
        })
    }
    /// Reject expired, substituted or differently scoped approvals before any provider request.
    /// Chặn approval hết hạn, bị thay hoặc sai scope trước mọi request provider.
    fn validate(&self, manifest: &Manifest) -> io::Result<()> {
        if self.expires_at <= now()?
            || self.expires_at != manifest.expires_at
            || self.fingerprint != manifest.fingerprint()?
        {
            return Err(failure("consent"));
        }
        Ok(())
    }
}

/// Fixed statuses retain no upstream error text, source, prompt or raw results.
/// Trạng thái cố định không giữ lỗi upstream, source, prompt hoặc result thô.
#[derive(Serialize)]
pub struct CaseResult {
    pub case: &'static str,
    pub status: &'static str,
    pub requests: Option<u32>,
    pub run: Option<Uuid>,
    pub session: Option<Uuid>,
    pub plan_sha256: Option<String>,
}
/// Live and preflight evidence remain separate, with explicit cleanup and billing limitations.
/// Evidence live và preflight giữ riêng, cleanup và giới hạn billing tường minh.
#[derive(Serialize)]
pub struct AcceptanceReport {
    pub manifest: Manifest,
    pub fingerprint: String,
    pub preflight: bool,
    pub live: bool,
    pub cases: Vec<CaseResult>,
    pub cleanup: bool,
    pub cost: &'static str,
}

/// Retain supervised jobs even when the calling future is dropped; host must await shutdown.
/// Giữ job giám sát kể cả khi future caller bị drop; host phải await shutdown.
#[derive(Default)]
pub struct AcceptanceRunner {
    tasks: Vec<JoinHandle<io::Result<AcceptanceReport>>>,
}
struct CancelGuard(Option<oneshot::Sender<()>>);
impl Drop for CancelGuard {
    /// Signal the still-owned orchestration task to clean up instead of abandoning its fixture.
    /// Signal task điều phối còn ownership dọn dẹp thay vì bỏ fixture.
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}
impl AcceptanceRunner {
    /// Authenticate the operator before provisioning; run no provider without exact separate consent.
    /// Xác thực operator trước provision; không chạy provider nếu thiếu consent riêng chính xác.
    pub async fn run<F, Fut>(
        &mut self,
        owner: MySqlPool,
        auth: AuthSettings,
        token: String,
        config: RunnerConfig,
        approve: F,
    ) -> io::Result<AcceptanceReport>
    where
        F: FnOnce(Manifest) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Option<Approval>> + Send + 'static,
    {
        validate_config(&config)?;
        let (cancel, cancelled) = oneshot::channel();
        let mut guard = CancelGuard(Some(cancel));
        self.tasks.push(tokio::spawn(job(
            owner, auth, token, config, approve, cancelled,
        )));
        let index = self.tasks.len() - 1;
        let result = (&mut self.tasks[index]).await;
        guard.0.take();
        self.tasks.swap_remove(index);
        result.map_err(|_| failure("task"))?
    }
    /// Await every retained cleanup task, including failures and caller cancellation.
    /// Await mọi task cleanup giữ lại, kể cả lỗi và caller cancellation.
    pub async fn shutdown(&mut self) -> io::Result<()> {
        let mut failed = false;
        for task in self.tasks.drain(..) {
            failed |= !matches!(task.await, Ok(Ok(_)));
        }
        if failed {
            Err(failure("cleanup"))
        } else {
            Ok(())
        }
    }
}

/// Reject bad artifact/config/budget before provisioning or network access.
/// Chặn artifact/config/budget sai trước provision hoặc truy cập network.
fn validate_config(config: &RunnerConfig) -> io::Result<()> {
    if !valid_sha(&config.source_manifest_sha256)
        || !valid_sha(&config.binary_sha256)
        || config.max_cost_microusd == 0
        || config.max_cost_microusd > 1_000_000_000
        || config.provider_budget_reference.is_empty()
        || config.provider_budget_reference.len() > 128
        || !config
            .provider_budget_reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
        || !config.provider_file.is_absolute()
        || !config.binary.is_absolute()
        || !config.source_manifest.is_absolute()
        || FileService::native_source_manifest_sha(&config.source_manifest)
            .map_err(|_| failure("source_manifest"))?
            != config.source_manifest_sha256
        || FileService::native_artifact_sha(&config.binary).map_err(|_| failure("binary"))?
            != config.binary_sha256
    {
        return Err(failure("plan"));
    }
    Ok(())
}
/// Validate canonical prefixed SHA-256 metadata without touching a secret.
/// Kiểm tra metadata SHA-256 có prefix chuẩn, không chạm secret.
fn valid_sha(s: &str) -> bool {
    s.strip_prefix("sha256:")
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
/// Use checked epoch time for the finite approval lifetime.
/// Dùng epoch có kiểm tra cho lifetime approval hữu hạn.
fn now() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| failure("clock"))
}
/// Return only finite redacted diagnostics; never echo credentials or storage/provider errors.
/// Chỉ trả diagnostic redacted hữu hạn; không echo credential hoặc lỗi storage/provider.
fn failure(stage: &'static str) -> io::Error {
    io::Error::other(format!("native_acceptance_{stage}"))
}

struct Fixture {
    owner: MySqlPool,
    pool: Option<MySqlPool>,
    schema: String,
    created: bool,
    workspace: Option<AgentWorkspace>,
    project: u64,
    actor: u64,
    ownership: String,
}
impl Fixture {
    /// Allocate an identity before DDL so partial setup can clean up only its own resources.
    /// Cấp identity trước DDL để setup lỗi dọn riêng tài nguyên sở hữu.
    fn new(owner: MySqlPool) -> Self {
        Self {
            owner,
            pool: None,
            schema: format!("forgerust_mcp_test_{}", Uuid::new_v4().simple()),
            created: false,
            workspace: None,
            project: 0,
            actor: 0,
            ownership: Uuid::new_v4().to_string(),
        }
    }
    /// Seed files through FileService and publish only real production parser/repository output.
    /// Seed file qua FileService, chỉ publish output parser/repository production thật.
    async fn provision(&mut self) -> io::Result<()> {
        sqlx::query(&format!("CREATE DATABASE `{}`", self.schema))
            .execute(&self.owner)
            .await
            .map_err(|_| failure("create_schema"))?;
        self.created = true;
        let options = (*self.owner.connect_options())
            .clone()
            .database(&self.schema);
        self.pool = Some(
            MySqlPoolOptions::new()
                .max_connections(4)
                .acquire_timeout(Duration::from_secs(3))
                .connect_with(options)
                .await
                .map_err(|_| failure("connect"))?,
        );
        let pool = self.pool.as_ref().ok_or_else(|| failure("pool"))?;
        crate::infrastructure::database::migration::run_migrations(pool)
            .await
            .map_err(|_| failure("migrate"))?;
        self.actor=sqlx::query("INSERT INTO users(username,email,password_hash,is_active) VALUES ('acceptance-admin','acceptance@example.test','fixture',1)")
            .execute(pool).await.map_err(|_|failure("actor"))?.last_insert_id();
        let roles = sqlx::query(
            "INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE role_key='admin'",
        )
        .bind(self.actor)
        .execute(pool)
        .await
        .map_err(|_| failure("role"))?;
        if roles.rows_affected() != 1 {
            return Err(failure("role"));
        }
        self.workspace = Some(FileService::agent_workspace().map_err(|_| failure("root"))?);
        let root = self
            .workspace
            .as_ref()
            .ok_or_else(|| failure("root"))?
            .path();
        let name = self.ownership.clone();
        self.project = sqlx::query(
            "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
        )
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().ok_or_else(|| failure("root"))?)
        .execute(pool)
        .await
        .map_err(|_| failure("project"))?
        .last_insert_id();
        let files = FileService::new(pool.clone());
        files
            .write_file(
                self.project,
                ".forgerust/acceptance-owner",
                self.ownership.as_bytes(),
                None,
            )
            .await
            .map_err(|_| failure("fixture_owner"))?;
        files
            .write_file(
                self.project,
                ".forgerust/project.json",
                serde_json::json!({"id":self.project,"root_path":root})
                    .to_string()
                    .as_bytes(),
                None,
            )
            .await
            .map_err(|_| failure("metadata"))?;
        files
            .write_file(self.project, "sample.md", SAMPLE, None)
            .await
            .map_err(|_| failure("sample"))?;
        files
            .write_file(self.project, "src/lib.rs", SOURCE, None)
            .await
            .map_err(|_| failure("source"))?;
        let scope = CodeIndexScope::new(self.project).map_err(|_| failure("scope"))?;
        IndexJobQueue::new(pool.clone())
            .enqueue(scope, "src/lib.rs", "rebuild", None)
            .await
            .map_err(|_| failure("enqueue"))?;
        let (_sender, mut shutdown) = tokio::sync::watch::channel(false);
        crate::worker::index_worker::run_until_idle(
            self.project,
            pool.clone(),
            files,
            &mut shutdown,
        )
        .await
        .map_err(|_| failure("worker_index_publication"))?;
        Ok(())
    }
    /// Recheck the exact owned schema/project/root and synthetic disk snapshots before each child.
    /// Kiểm lại đúng schema/project/root sở hữu và snapshot disk tổng hợp trước từng child.
    async fn verify(&self) -> io::Result<()> {
        let pool = self.pool.as_ref().ok_or_else(|| failure("fixture_owner"))?;
        let root = self
            .workspace
            .as_ref()
            .ok_or_else(|| failure("fixture_owner"))?
            .path();
        if !self.created || pool.connect_options().get_database() != Some(self.schema.as_str()) {
            return Err(failure("fixture_owner"));
        }
        let database: String = sqlx::query_scalar("SELECT DATABASE()")
            .fetch_one(pool)
            .await
            .map_err(|_| failure("fixture_owner"))?;
        let record: Option<(String, String)> =
            sqlx::query_as("SELECT root_path,name FROM projects WHERE id=?")
                .bind(self.project)
                .fetch_optional(pool)
                .await
                .map_err(|_| failure("fixture_owner"))?;
        if database != self.schema
            || record.as_ref().is_none_or(|(path, name)| {
                std::path::Path::new(path) != root || name != &self.ownership
            })
            || FileService::agent_runtime_directory(root).map_err(|_| failure("fixture_owner"))?
                != root
        {
            return Err(failure("fixture_owner"));
        }
        let files = FileService::new(pool.clone());
        for (path, expected) in [
            (".forgerust/acceptance-owner", self.ownership.as_bytes()),
            ("src/lib.rs", SOURCE),
            ("sample.md", SAMPLE),
        ] {
            let snapshot = files
                .read_file_bounded(self.project, path, 65536)
                .await
                .map_err(|_| failure("fixture_snapshot"))?;
            if snapshot != expected {
                return Err(failure("fixture_snapshot"));
            }
        }
        Ok(())
    }

    /// Always attempt root, pool and exact-schema cleanup independently; never use wildcard deletion.
    /// Luôn thử dọn root, pool và đúng schema độc lập; không xóa wildcard.
    async fn cleanup(&mut self) -> io::Result<()> {
        let mut failed = false;
        if let Some(root) = self.workspace.take() {
            failed |= root.close().is_err();
        }
        if let Some(pool) = self.pool.take() {
            failed |= tokio::time::timeout(Duration::from_secs(5), pool.close())
                .await
                .is_err();
        }
        if self.created {
            let removed = async {
                let mut connection = self
                    .owner
                    .acquire()
                    .await
                    .map_err(|_| failure("cleanup_connection"))?;
                sqlx::query("SET SESSION lock_wait_timeout=3")
                    .execute(&mut *connection)
                    .await
                    .map_err(|_| failure("cleanup_lock"))?;
                sqlx::query(&format!("DROP DATABASE `{}`", self.schema))
                    .execute(&mut *connection)
                    .await
                    .map_err(|_| failure("drop_schema"))?;
                Ok::<_, io::Error>(())
            };
            let dropped = matches!(
                tokio::time::timeout(Duration::from_secs(5), removed).await,
                Ok(Ok(()))
            );
            failed |= !dropped;
            if dropped {
                self.created = false;
            }
        }
        if failed {
            Err(failure("fixture_cleanup"))
        } else {
            Ok(())
        }
    }
}

/// Enforce ownership across setup, approval, every case and the finally cleanup path.
/// Cưỡng chế ownership xuyên setup, approval, từng ca và cleanup finally.
async fn job<F, Fut>(
    owner: MySqlPool,
    auth: AuthSettings,
    token: String,
    config: RunnerConfig,
    approve: F,
    mut cancelled: oneshot::Receiver<()>,
) -> io::Result<AcceptanceReport>
where
    F: FnOnce(Manifest) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Option<Approval>> + Send + 'static,
{
    let principal = authenticate_principal(&owner, &auth, &token)
        .await
        .map_err(|_| failure("principal"))?;
    if !principal.is_admin() {
        return Err(failure("principal"));
    }
    let operator = principal.actor();
    let operator_token = token; // Retain for current operator reauthorization, never forward to the child.
    let provider =
        HostProvider::load(&config.provider_file).map_err(|_| failure("provider_config"))?;
    let policy = provider.policy.clone();
    let mut fixture = Fixture::new(owner);
    let mut supervisor = NativeSupervisor::default();
    // Callback panics must still reach owned process and fixture cleanup.
    // Panic callback vẫn phải đi qua cleanup process và fixture sở hữu.
    let result=std::panic::AssertUnwindSafe(async {
        fixture.provision().await?;
        if cancelled.try_recv()!=Err(oneshot::error::TryRecvError::Empty){return Err(failure("cancelled"));}
        let pool=fixture.pool.as_ref().ok_or_else(||failure("pool"))?;
        let token=generate_access_token(fixture.actor,&auth).map_err(|_|failure("token"))?.access_token;
        let manifest=Manifest{version:2,run:Uuid::new_v4(),binary_path:config.binary.clone(),source_manifest_path:config.source_manifest.clone(),
            policy_version:"native-consent-r13-v1",operator_fingerprint:checksum::calculate(format!("operator:{operator}").as_bytes()),
            currency:"USD",budget_unit:"microUSD",http_method:"POST",binary_sha256:config.binary_sha256.clone(),
            source_manifest_sha256:config.source_manifest_sha256.clone(),policy,
            operator,project:fixture.project,actor:fixture.actor,schema:fixture.schema.clone(),
            root:fixture.workspace.as_ref().ok_or_else(||failure("root"))?.path().to_str().ok_or_else(||failure("root"))?.to_owned(),
            source_sha256:checksum::calculate(SOURCE),sample_sha256:checksum::calculate(SAMPLE),staged_sha256:checksum::calculate(STAGED),
            cases:["A","B","C-SSE","C-RPC"],attempt_cap:1,total_request_cap:16,max_cost_microusd:config.max_cost_microusd,
            provider_budget_reference:config.provider_budget_reference.clone(),expires_at:now()?.checked_add(300).ok_or_else(||failure("clock"))?,
            request_contract:"synthetic-sum-v1: only src/lib.rs synthetic_sum and sample.md ORIGINAL/STAGED; fixed A search/read/explain, B stage/read/discard, C-SSE text stream, C-RPC file_read; normal catalog and bounded synthetic tool continuations; no retry or ACP fallback"};
        let readiness_packet = crate::modules::agent::provenance::EvidencePacket {
            status: crate::modules::agent::provenance::ReportStatus::NotRun,
            binary_sha256: manifest.binary_sha256.clone(),
            source_manifest_sha256: manifest.source_manifest_sha256.clone(),
            fingerprint: manifest.fingerprint()?, operator: manifest.operator,
            protocol: manifest.policy.protocol.clone(), endpoint_path: "/v1/messages".into(),
            quota_reference: Some(manifest.provider_budget_reference.clone()),
            max_cost_microusd: manifest.max_cost_microusd, requests: Some(0), cleanup: true,
        };
        crate::modules::agent::readiness::validate_ready(&readiness_packet, &manifest.binary_sha256, &manifest.source_manifest_sha256)
            .map_err(|stage| failure(stage))?;
        fixture.verify().await?;
        for profile in [Profile::ReadOnly,Profile::Staged] {
            validate_config(&config)?;
            fixture.verify().await?;
            let mut issuer=NativeIssuer::for_fixture(pool.clone(),auth.clone(),fixture.project,profile).map_err(|_|failure("issuer"))?;
            let scope=issuer.issue_preflight(&token,Duration::from_secs(30)).await.map_err(|_|failure("scope"))?;
            tokio::select! { biased;
                _=&mut cancelled=>return Err(failure("cancelled")),
                r=supervisor.run(&mut issuer,scope,&token,&config.binary,Plan::Preflight{staged:profile==Profile::Staged},None)=>{r.map_err(|_|failure("preflight"))?;}
            }
        }
        let fingerprint=manifest.fingerprint()?;
        let approval=tokio::select! { biased;
            _=&mut cancelled=>return Err(failure("cancelled")),
            _=tokio::time::sleep(Duration::from_secs(300))=>return Err(failure("approval_timeout")),
            approval=approve(manifest.clone())=>approval,
        };
        let mut report=AcceptanceReport{manifest,fingerprint,preflight:true,live:false,
            cases:["A","B","C-SSE","C-RPC"].into_iter().map(|case|CaseResult{case,status:"NOT RUN",requests:Some(0),run:None,session:None,plan_sha256:None}).collect(),
            cleanup:false,cost:"NOT VERIFIED: provider billing; enforce the approved hard quota upstream"};
        let Some(approval)=approval else{return Ok(report);};
        approval.validate(&report.manifest)?;
        let consent = crate::modules::agent::readiness::ConsentRecord {
            fingerprint: report.fingerprint.clone(),
            operator: report.manifest.operator,
            protocol: readiness_packet.protocol.clone(),
            endpoint_path: readiness_packet.endpoint_path.clone(),
            quota_reference: readiness_packet.quota_reference.clone().unwrap_or_default(),
            max_cost_microusd: report.manifest.max_cost_microusd,
            requests: report.manifest.policy.requests,
            max_tokens: report.manifest.policy.max_tokens,
            expires_at: report.manifest.expires_at,
        };
        crate::modules::agent::readiness::validate_consent(
            &consent,
            &readiness_packet,
            &report.fingerprint,
            report.manifest.operator,
            now()?,
        )
        .map_err(|stage| failure(stage))?;
        validate_config(&config)?;
        for index in 0..4 {
            validate_config(&config)?;
            fixture.verify().await?;
            approval.validate(&report.manifest)?;
            if report.manifest.expires_at.saturating_sub(now()?)<30{return Err(failure("expired_consent"));}
            let provider=HostProvider::load(&config.provider_file).map_err(|_|failure("provider_config"))?;
            if provider.policy!=report.manifest.policy {return Err(failure("policy_changed"));}
            let plan=case_plan(&report.manifest,index)?;
            report.cases[index].plan_sha256=Some(checksum::calculate(&serde_json::to_vec(&plan).map_err(|_|failure("plan"))?));
            let consent=ProviderConsent::for_runner(&plan,provider)?;
            let profile=if index==1{Profile::Staged}else{Profile::ReadOnly};
            let mut issuer=NativeIssuer::for_fixture(pool.clone(),auth.clone(),fixture.project,profile).map_err(|_|failure("issuer"))?;
            // Check the artifact immediately before every spawn; a replaced binary is never approved.
            // Kiểm tra artifact ngay trước mỗi spawn; binary bị thay không được duyệt.
            if FileService::native_artifact_sha(&config.binary)?!=report.manifest.binary_sha256{return Err(failure("binary_changed"));}
            approval.validate(&report.manifest)?;
            if report.manifest.expires_at.saturating_sub(now()?)<30{return Err(failure("expired_consent"));}
            let principal=authenticate_principal(&fixture.owner,&auth,&operator_token).await.map_err(|_|failure("principal"))?;
            if !principal.is_admin() || principal.actor()!=operator{return Err(failure("principal"));}
            let scope=issuer.issue_preflight(&token,Duration::from_secs(30)).await.map_err(|_|failure("scope"))?;
            report.cases[index].run=Some(scope.run_id());
            report.cases[index].session=Some(scope.session_id());
            report.live=true;
            let completion=tokio::select! { biased;
                _=&mut cancelled=>return Err(failure("cancelled")),
                r=supervisor.run(&mut issuer,scope,&token,&config.binary,plan,Some(consent))=>r,
            };
            supervisor.shutdown().await.map_err(|_| failure("case_cleanup"))?;
            fixture.verify().await?;
            match completion {
                Ok(completion) if completion.requests.is_some_and(|n|n>0&&n<=report.manifest.policy.requests)=>{
                    report.cases[index].status="PASS live";
                    report.cases[index].requests=completion.requests;
                }
                _=>{
                    report.cases[index].status="NOT VERIFIED: provider/scenario/evidence failure";
                    report.cases[index].requests=None;
                    break; // Exactly one attempt; never retry a failed scenario.
                }
            }
        }
        Ok(report)
    }).catch_unwind().await.unwrap_or_else(|_| Err(failure("task_panic")));
    let stopped = supervisor.shutdown().await;
    let cleaned = fixture.cleanup().await;
    if stopped.is_err() || cleaned.is_err() {
        return Err(failure("cleanup"));
    }
    let mut report = result?;
    report.cleanup = true;
    Ok(report)
}

/// Build only compiled synthetic scenarios; a model cannot choose prompt, scope, profile or endpoint.
/// Chỉ dựng scenario tổng hợp compile sẵn; model không chọn prompt, scope, profile hoặc endpoint.
fn case_plan(m: &Manifest, index: usize) -> io::Result<Plan> {
    match index {
        0=>Ok(Plan::Read{contract:ReadContract{actor:m.actor,project:m.project,symbol:"synthetic_sum".into(),
            code_path:"src/lib.rs".into(),code_sha256:m.source_sha256.clone(),file_path:"sample.md".into(),
            file_sha256:m.sample_sha256.clone(),start:2,end:2,explanation:EXPLANATION.into()},
            prompt:format!("Use exactly code_search for synthetic_sum, then code_read for src/lib.rs symbol synthetic_sum with its returned expected_sha256, then file_read sample.md start_line=2 end_line=2. Do not output intermediate text. Finally output exactly: {EXPLANATION}")}),
        1=>Ok(Plan::Staged{contract:StageContract{actor:m.actor,project:m.project,path:"sample.md".into(),
            baseline_sha:m.sample_sha256.clone(),staged_sha:m.staged_sha256.clone(),staged_line:"STAGED\n".into(),start:2,end:2},
            prompt:"Use edit_file sample.md to replace ORIGINAL with STAGED, then file_read sample.md start_line=2 end_line=2. Do not commit or publish. Finish.".into()}),
        2=>Ok(Plan::Cancel{scenario:CancelCase::Sse,prompt:"Output a long explanation of adding two integers as plain streamed text. Do not call tools.".into()}),
        3=>Ok(Plan::Cancel{scenario:CancelCase::Rpc,prompt:"Call file_read for sample.md with start_line=2 and end_line=2 before producing any text.".into()}),
        _=>Err(failure("case")),
    }
}

#[cfg(test)]
#[path = "live_runner_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "live_runner_r13_tests.rs"]
mod r13_tests;
