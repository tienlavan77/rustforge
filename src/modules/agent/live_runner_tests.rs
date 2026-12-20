//! Targeted acceptance plan, consent, real binary preflight and disposable cleanup evidence.
//! Bằng chứng targeted plan, consent, preflight binary thật và cleanup disposable.

use super::*;
use crate::{config::Settings, modules::agent::bridge::tests::Fixture as Seed};
use futures_util::FutureExt;
use serde_json::json;

/// Build bounded non-secret provider policy for offline guard tests.
/// Dựng policy provider không secret bounded cho test guard offline.
fn policy() -> Policy {
    Policy {
        endpoint: "https://gateway.example/v1/messages".into(),
        model: "synthetic".into(),
        allowed_models: vec!["synthetic".into()],
        protocol: "anthropic-messages".into(),
        anthropic_version: "2023-06-01".into(),
        max_tokens: 4096,
        requests: 4,
        turn_seconds: 15,
        cleanup_seconds: 5,
        request_seconds: 15,
        wall_seconds: 30,
    }
}
/// Pin synthetic facts without any storage or provider side effect.
/// Pin facts tổng hợp không side effect storage hoặc provider.
pub(super) fn manifest() -> Manifest {
    Manifest {
        version: 2,
        binary_path: "/synthetic/forgerust".into(),
        source_manifest_path: "/synthetic/inventory.json".into(),
        policy_version: "native-consent-r13-v1",
        operator_fingerprint: checksum::calculate(b"operator:1"),
        currency: "USD",
        budget_unit: "microUSD",
        http_method: "POST",
        run: Uuid::new_v4(),
        binary_sha256: checksum::calculate(b"binary"),
        source_manifest_sha256: checksum::calculate(b"manifest"),
        policy: policy(),
        operator: 1,
        project: 2,
        actor: 3,
        schema: format!("forgerust_mcp_test_{}", Uuid::new_v4().simple()),
        root: "/synthetic/.forgerust/tmp/owned".into(),
        source_sha256: checksum::calculate(SOURCE),
        sample_sha256: checksum::calculate(SAMPLE),
        staged_sha256: checksum::calculate(STAGED),
        cases: ["A", "B", "C-SSE", "C-RPC"],
        attempt_cap: 1,
        total_request_cap: 16,
        max_cost_microusd: 100,
        provider_budget_reference: "provider-quota-synthetic".into(),
        expires_at: now().unwrap() + 60,
        request_contract: "synthetic-v1",
    }
}
/// Validate protocol, caps, missing model, consent expiry/substitution and immutable scenario bindings.
/// Kiểm tra protocol, cap, thiếu model, expiry/thay consent và binding scenario bất biến.
#[test]
fn native_r12_plan_consent_matrix() {
    let original = manifest();
    let approval = Approval::from_input(&original, &original.approval_prompt().unwrap()).unwrap();
    approval.validate(&original).unwrap();
    for field in ["project", "actor", "binary", "budget", "endpoint"] {
        let mut changed = original.clone();
        match field {
            "project" => changed.project += 1,
            "actor" => changed.actor += 1,
            "binary" => changed.binary_sha256 = checksum::calculate(b"replaced"),
            "budget" => changed.max_cost_microusd += 1,
            _ => changed.policy.endpoint = "https://other.example/v1/messages".into(),
        }
        assert!(approval.validate(&changed).is_err());
    }
    let mut expired = original.clone();
    expired.expires_at = now().unwrap() - 1;
    assert!(Approval::from_input(&expired, &expired.approval_prompt().unwrap()).is_err());
    for mutate in 0..8 {
        let mut p = policy();
        match mutate {
            0 => p.protocol = "openai-responses".into(),
            1 => p.requests = 0,
            2 => p.requests = 5,
            3 => p.max_tokens = 4097,
            4 => p.turn_seconds = 16,
            5 => p.cleanup_seconds = 6,
            6 => p.endpoint = "https://gateway.example/v1/responses".into(),
            _ => p.allowed_models.clear(),
        }
        assert!(p.validate().is_err());
    }
    for i in 0..4 {
        let plan = case_plan(&original, i).unwrap();
        let value = serde_json::to_value(plan).unwrap();
        assert_ne!(value["prompt"], json!(""));
        if i < 2 {
            assert_eq!(value["contract"]["project"], original.project);
        }
    }
    assert!(case_plan(&original, 4).is_err());
}
/// Reject a mismatched artifact and invalid budgets before authentication or fixture provisioning.
/// Chặn artifact sai và budget không hợp lệ trước authentication hoặc provision fixture.
#[test]
fn native_r12_artifact_budget_guards() {
    let binary = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
    let mut config = RunnerConfig {
        binary: binary.clone(),
        binary_sha256: checksum::calculate(b"wrong"),
        source_manifest: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-acceptance-inventory.json"),
        source_manifest_sha256: checksum::calculate(include_bytes!(
            "../../../tests/fixtures/native-acceptance-inventory.json"
        )),
        provider_file: PathBuf::from("/not-read.env"),
        max_cost_microusd: 1,
        provider_budget_reference: "quota".into(),
    };
    assert!(validate_config(&config).is_err());
    config.binary_sha256 = FileService::native_artifact_sha(&binary).unwrap();
    validate_config(&config).unwrap();
    config.max_cost_microusd = 0;
    assert!(validate_config(&config).is_err());
    config.max_cost_microusd = 1;
    config.provider_budget_reference = "../secret".into();
    assert!(validate_config(&config).is_err());
}
/// Exercise the complete no-consent orchestration with actual signed production child IPC and exact fixture cleanup.
/// Kiểm tra điều phối thiếu consent đầy đủ qua IPC child production đã ký và cleanup đúng fixture.
#[tokio::test]
async fn native_r12_runner_production_preflight() {
    let mut seed = Seed::new().await;
    let project = seed.project(b"host secret fixture\n").await;
    let result=std::panic::AssertUnwindSafe(async {
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint=format!("https://127.0.0.1:{}/v1/messages",listener.local_addr().unwrap().port());
        let provider_file=format!("ANTHROPIC_API_KEY=SYNTHETIC\nFORGERUST_CLAUDE_MODEL=synthetic\nFORGERUST_NATIVE_ALLOWED_MODELS=synthetic\nFORGERUST_NATIVE_PROTOCOL=anthropic-messages\nFORGERUST_CLAUDE_BASE_URL={endpoint}\n");
        seed.files.write_file(project,"provider.env",provider_file.as_bytes(),None).await.unwrap();
        let root=seed.files.resolve_search_scope(project,None).await.unwrap().project_root;
        let settings=Settings::from_env().unwrap();
        let token=generate_access_token(seed.actor,&settings.auth).unwrap().access_token;
        let binary=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
        let config=RunnerConfig{binary_sha256:FileService::native_artifact_sha(&binary).unwrap(),binary,
            source_manifest:PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-acceptance-inventory.json"),source_manifest_sha256:checksum::calculate(include_bytes!("../../../tests/fixtures/native-acceptance-inventory.json")),provider_file:root.join("provider.env"),
            max_cost_microusd:1,provider_budget_reference:"synthetic-no-live-quota".into()};
        let mut runner=AcceptanceRunner::default();
        let report=runner.run(seed.pool.clone(),settings.auth,token,config,|m|async move{
            assert!(m.project>0);assert_eq!(m.cases,["A","B","C-SSE","C-RPC"]);
            None // No consent must never contact even a listening test endpoint.
        }).await.unwrap();
        runner.shutdown().await.unwrap();
        assert!(report.preflight&&report.cleanup&&!report.live);
        assert!(report.cases.iter().all(|c|c.status=="NOT RUN"&&c.requests==Some(0)));
        assert!(tokio::time::timeout(Duration::from_millis(50),listener.accept()).await.is_err());
        let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name=?")
            .bind(&report.manifest.schema).fetch_one(&seed.pool).await.unwrap();
        assert_eq!(exists,0,"cleanup must remove exactly its own generated schema");
        assert!(FileService::agent_runtime_directory(std::path::Path::new(&report.manifest.root)).is_err());
        assert_eq!(seed.files.read_file(project,"sample.md").await.unwrap().content,b"host secret fixture\n");
    }).catch_unwind().await;
    seed.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
/// Owned-schema cleanup is idempotent and removes only a successfully created fixture schema.
/// Cleanup schema sở hữu idempotent và chỉ dọn schema fixture đã tạo thành công.
#[tokio::test]
async fn native_r12_fixture_owned_cleanup() {
    let seed = Seed::new().await;
    let mut owned = Fixture::new(seed.pool.clone());
    sqlx::query(&format!("CREATE DATABASE `{}`", owned.schema))
        .execute(&seed.pool)
        .await
        .unwrap();
    owned.created = true;
    let schema = owned.schema.clone();
    owned.cleanup().await.unwrap();
    owned.cleanup().await.unwrap();
    let exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name=?")
            .bind(schema)
            .fetch_one(&seed.pool)
            .await
            .unwrap();
    assert_eq!(exists, 0);
    seed.cleanup().await;
}

/// A failed CREATE cannot authorize deletion of an existing foreign schema.
/// CREATE thất bại không cấp quyền xóa schema khác đã tồn tại.
#[tokio::test]
async fn native_r12_existing_schema_isolation() {
    let seed = Seed::new().await;
    let mut owned = Fixture::new(seed.pool.clone());
    owned.schema = seed
        .pool
        .connect_options()
        .get_database()
        .unwrap()
        .to_owned();
    assert!(owned.provision().await.is_err());
    assert!(!owned.created);
    owned.cleanup().await.unwrap();
    let active: i8 = sqlx::query_scalar("SELECT is_active FROM users WHERE id=?")
        .bind(seed.actor)
        .fetch_one(&seed.pool)
        .await
        .unwrap();
    assert_eq!(active, 1);
    seed.cleanup().await;
}

/// Revoking the real operator during approval must deny provider access and still remove the owned fixture.
/// Thu hồi operator thật trong lúc approval phải chặn provider và vẫn dọn fixture sở hữu.
#[tokio::test]
async fn native_r12_operator_reauthorization() {
    let mut seed = Seed::new().await;
    let project = seed.project(b"host\n").await;
    let result=std::panic::AssertUnwindSafe(async {
        let config_file="ANTHROPIC_API_KEY=SYNTHETIC\nFORGERUST_CLAUDE_MODEL=synthetic\nFORGERUST_NATIVE_ALLOWED_MODELS=synthetic\nFORGERUST_NATIVE_PROTOCOL=anthropic-messages\nFORGERUST_CLAUDE_BASE_URL=https://127.0.0.1:1/v1/messages\n";
        seed.files.write_file(project,"provider.env",config_file.as_bytes(),None).await.unwrap();
        let root=seed.files.resolve_search_scope(project,None).await.unwrap().project_root;
        let settings=Settings::from_env().unwrap();
        let token=generate_access_token(seed.actor,&settings.auth).unwrap().access_token;
        let binary=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
        let config=RunnerConfig{binary_sha256:FileService::native_artifact_sha(&binary).unwrap(),binary,
            source_manifest:std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-acceptance-inventory.json"),source_manifest_sha256:checksum::calculate(include_bytes!("../../../tests/fixtures/native-acceptance-inventory.json")),provider_file:root.join("provider.env"),
            max_cost_microusd:1,provider_budget_reference:"test-no-provider-access".into()};
        let owner=seed.pool.clone();
        let actor=seed.actor;
        let observed=std::sync::Arc::new(std::sync::Mutex::new(None::<Manifest>));
        let capture=observed.clone();
        let mut runner=AcceptanceRunner::default();
        let failed=runner.run(seed.pool.clone(),settings.auth,token,config,move |m|async move{
            *capture.lock().unwrap()=Some(m.clone());
            sqlx::query("UPDATE users SET is_active=0 WHERE id=?").bind(actor).execute(&owner).await.unwrap();
            Some(Approval::from_input(&m, &m.approval_prompt().unwrap()).unwrap())
        }).await;
        assert_eq!(failed.err().unwrap().to_string(),"native_acceptance_principal");
        runner.shutdown().await.unwrap();
        let m=observed.lock().unwrap().take().unwrap();
        let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name=?")
            .bind(m.schema).fetch_one(&seed.pool).await.unwrap();
        assert_eq!(exists,0);
    }).catch_unwind().await;
    seed.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
