//! R13 exact consent, inventory substitution and owned-fixture admission regressions.
//! Regression R13 consent chính xác, thay inventory và admission fixture sở hữu.

use super::*;
use crate::{config::Settings, modules::agent::bridge::tests::Fixture as Seed};
use futures_util::FutureExt;

/// Bind every displayed packet field and reject whitespace, missing approval and stale expiry.
/// Bind mọi field packet hiển thị và chặn whitespace, thiếu approval hoặc expiry cũ.
#[test]
fn native_r13_exact_packet_matrix() {
    let original = super::tests::manifest();
    let response = original.approval_prompt().unwrap();
    let approval = Approval::from_input(&original, &response).unwrap();
    for invalid in [
        "".to_owned(),
        "APPROVE".into(),
        format!(" {response}"),
        format!("{response} "),
        format!("{response}\n"),
        response.replace("APPROVE", "approve"),
    ] {
        assert!(Approval::from_input(&original, &invalid).is_err());
    }
    let mutations: &[fn(&mut Manifest)] = &[
        |m| m.version += 1,
        |m| m.run = Uuid::new_v4(),
        |m| m.binary_path = "/other/binary".into(),
        |m| m.source_manifest_path = "/other/inventory".into(),
        |m| m.binary_sha256 = checksum::calculate(b"other"),
        |m| m.source_manifest_sha256 = checksum::calculate(b"other"),
        |m| m.policy_version = "other",
        |m| m.operator += 1,
        |m| m.operator_fingerprint = checksum::calculate(b"other"),
        |m| m.project += 1,
        |m| m.actor += 1,
        |m| m.schema.push('a'),
        |m| m.root.push('a'),
        |m| m.source_sha256 = checksum::calculate(b"other"),
        |m| m.sample_sha256 = checksum::calculate(b"other"),
        |m| m.staged_sha256 = checksum::calculate(b"other"),
        |m| m.cases.swap(0, 1),
        |m| m.attempt_cap += 1,
        |m| m.total_request_cap += 1,
        |m| m.max_cost_microusd += 1,
        |m| m.currency = "EUR",
        |m| m.budget_unit = "USD",
        |m| m.http_method = "GET",
        |m| m.provider_budget_reference.push('a'),
        |m| m.expires_at += 1,
        |m| m.request_contract = "other",
        |m| m.policy.endpoint = "https://other.example/v1/messages".into(),
        |m| m.policy.model.push('a'),
        |m| m.policy.allowed_models.push("other".into()),
        |m| m.policy.protocol = "openai-responses".into(),
        |m| m.policy.anthropic_version = "other".into(),
        |m| m.policy.max_tokens += 1,
        |m| m.policy.requests += 1,
        |m| m.policy.turn_seconds += 1,
        |m| m.policy.cleanup_seconds += 1,
        |m| m.policy.request_seconds += 1,
        |m| m.policy.wall_seconds += 1,
    ];
    for mutate in mutations {
        let mut changed = original.clone();
        mutate(&mut changed);
        assert!(approval.validate(&changed).is_err());
        assert!(Approval::from_input(&changed, &response).is_err());
    }
    let expired = Manifest {
        expires_at: now().unwrap() - 1,
        ..original
    };
    assert!(Approval::from_input(&expired, &expired.approval_prompt().unwrap()).is_err());
}

/// Refuse fixture/root/synthetic substitutions before provider and preserve finally cleanup.
/// Chặn thay fixture/root/dữ liệu tổng hợp trước provider và giữ cleanup finally.
#[tokio::test]
async fn native_r13_fixture_ownership_matrix() {
    let seed = Seed::new().await;
    let mut fixture = Fixture::new(seed.pool.clone());
    let result = std::panic::AssertUnwindSafe(async {
        fixture.provision().await.unwrap();
        fixture.verify().await.unwrap();
        let pool = fixture.pool.as_ref().unwrap();
        let files = FileService::new(pool.clone());
        files
            .write_file(
                fixture.project,
                "sample.md",
                b"not synthetic",
                Some(&checksum::calculate(SAMPLE)),
            )
            .await
            .unwrap();
        assert_eq!(
            fixture.verify().await.unwrap_err().to_string(),
            "native_acceptance_fixture_snapshot"
        );
        files
            .write_file(
                fixture.project,
                "sample.md",
                SAMPLE,
                Some(&checksum::calculate(b"not synthetic")),
            )
            .await
            .unwrap();
        sqlx::query("UPDATE projects SET root_path='/must-not-read' WHERE id=?")
            .bind(fixture.project)
            .execute(pool)
            .await
            .unwrap();
        assert_eq!(
            fixture.verify().await.unwrap_err().to_string(),
            "native_acceptance_fixture_owner"
        );
        sqlx::query("UPDATE projects SET root_path=? WHERE id=?")
            .bind(fixture.workspace.as_ref().unwrap().path().to_str().unwrap())
            .bind(fixture.project)
            .execute(pool)
            .await
            .unwrap();
        fixture.verify().await.unwrap();
        fixture.created = false;
        assert!(fixture.verify().await.is_err());
        fixture.created = true;
    })
    .catch_unwind()
    .await;
    fixture.cleanup().await.unwrap();
    seed.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Recheck inventory, model policy and fixture ownership after consent with zero provider connections.
/// Kiểm lại inventory, policy model và ownership fixture sau consent với zero kết nối provider.
#[tokio::test]
async fn native_r13_approval_boundary_no_provider() {
    let mut seed = Seed::new().await;
    let project = seed.project(b"host").await;
    let result = std::panic::AssertUnwindSafe(async {
        for scenario in ["inventory", "policy", "root", "snapshot", "panic"] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("https://127.0.0.1:{}/v1/messages", listener.local_addr().unwrap().port());
            let text = format!("ANTHROPIC_API_KEY=KEY_SENTINEL\nFORGERUST_CLAUDE_MODEL=synthetic\nFORGERUST_NATIVE_ALLOWED_MODELS=synthetic\nFORGERUST_NATIVE_PROTOCOL=anthropic-messages\nFORGERUST_CLAUDE_BASE_URL={endpoint}\n");
            write_owned(&seed.files, project, "provider.env", text.as_bytes()).await;
            write_owned(&seed.files, project, "inventory.json", b"original-inventory").await;
            let root = seed.files.resolve_search_scope(project, None).await.unwrap().project_root;
            let settings = Settings::from_env().unwrap();
            let token = generate_access_token(seed.actor, &settings.auth).unwrap().access_token;
            let binary = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
            let config = RunnerConfig {
                binary_sha256: FileService::native_artifact_sha(&binary).unwrap(), binary,
                source_manifest: root.join("inventory.json"),
                source_manifest_sha256: checksum::calculate(b"original-inventory"),
                provider_file: root.join("provider.env"),
                max_cost_microusd: 1, provider_budget_reference: "offline-no-provider".into(),
            };
            let host_files = seed.files.clone();
            let owner = seed.pool.clone();
            let observed = std::sync::Arc::new(std::sync::Mutex::new(None::<Manifest>));
            let capture = observed.clone();
            let mut runner = AcceptanceRunner::default();
            let failure = runner.run(seed.pool.clone(), settings.auth, token, config, move |m| async move {
                *capture.lock().unwrap() = Some(m.clone());
                let approval = Approval::from_input(&m, &m.approval_prompt().unwrap()).unwrap();
                match scenario {
                    "panic" => panic!("synthetic host callback panic"),
                    "inventory" => {
                        write_owned(&host_files, project, "inventory.json", b"changed-inventory").await;
                    }
                    "policy" => {
                        write_owned(&host_files, project, "provider.env", text.replace("MODEL=synthetic", "MODEL=other").replace("MODELS=synthetic", "MODELS=other").as_bytes()).await;
                    }
                    _ => {
                        let pool = MySqlPoolOptions::new().max_connections(2)
                            .connect_with((*owner.connect_options()).clone().database(&m.schema)).await.unwrap();
                        if scenario == "root" {
                            sqlx::query("UPDATE projects SET root_path='/must-not-read' WHERE id=?")
                                .bind(m.project).execute(&pool).await.unwrap();
                        } else {
                            write_owned(&FileService::new(pool.clone()), m.project, "sample.md", b"foreign-data").await;
                        }
                        pool.close().await;
                    }
                }
                Some(approval)
            }).await.err().unwrap();
            runner.shutdown().await.unwrap();
            assert!(failure.to_string().starts_with("native_acceptance_"));
            assert!(tokio::time::timeout(Duration::from_millis(30), listener.accept()).await.is_err());
            let manifest = observed.lock().unwrap().take().unwrap();
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name=?")
                .bind(manifest.schema).fetch_one(&seed.pool).await.unwrap();
            assert_eq!(exists, 0);
            assert!(FileService::agent_runtime_directory(std::path::Path::new(&manifest.root)).is_err());
        }
    }).catch_unwind().await;
    seed.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Mutate test-owned files with their current checksum, preserving production write guards.
/// Sửa file test sở hữu bằng checksum hiện hành, giữ guard ghi production.
async fn write_owned(files: &FileService, project: u64, path: &str, bytes: &[u8]) {
    let prior = files
        .read_file_bounded(project, path, 65536)
        .await
        .ok()
        .map(|bytes| checksum::calculate(&bytes));
    files
        .write_file(project, path, bytes, prior.as_deref())
        .await
        .unwrap();
}
