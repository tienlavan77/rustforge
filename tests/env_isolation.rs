//! Subprocess acceptance for trusted config precedence and application database isolation.
//! Nghiệm thu subprocess cho ưu tiên cấu hình tin cậy và cách ly database application.

#[path = "support/mcp_http.rs"]
mod support;

use std::{
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};

use forgerust::{
    config::{ControlPlaneSettings, Settings},
    modules::projects::worker_manager,
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use support::{Fixture, test_tmp_root};
use tokio::{
    io::AsyncWriteExt,
    process::Command,
    time::{sleep, timeout},
};
use uuid::Uuid;

/// Run only inside an explicitly spawned probe; never mutate the parent test environment.
/// Chỉ chạy trong probe được spawn tường minh; không thay environment của process test cha.
#[test]
fn config_probe() {
    let Ok(mode) = std::env::var("FORGERUST_ENV_PROBE") else {
        return;
    };
    let result = if mode == "server" {
        Settings::from_env().map(|settings| {
            json!({
                "database":url::Url::parse(&settings.database.url).unwrap().path(),
                "port":settings.port,"issuer":settings.auth.jwt_issuer,
            })
        })
    } else {
        ControlPlaneSettings::load().map(|settings| {
            json!({
                "database":url::Url::parse(&settings.database.url).unwrap().path(),
                "global_root":settings.global_skills_root,
                "max_connections":settings.database.max_connections,
                "worker_connections":settings.worker.max_connections,
            })
        })
    };
    let response = match result {
        Ok(value) => json!({"ok":true,"value":value}),
        Err(error) => json!({"ok":false,"error":error.to_string()}),
    };
    println!("ENV_PROBE:{response}");
}

/// Configure a child with hostile generic application values and no ambient ForgeRust state.
/// Cấu hình child với giá trị application sai và không kế thừa trạng thái ForgeRust ngầm định.
fn child(program: impl AsRef<std::ffi::OsStr>, root: &Path, app_url: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", root.join(".home"))
        .env("DATABASE_URL", app_url)
        .env("AUTH_JWT_SECRET", "wrong-app-secret")
        .env("APP_PORT", "invalid-app-port")
        .env("DB_MAX_CONNECTIONS", "0")
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// Exchange finite input with a child and require it to exit within the operator deadline.
/// Trao đổi input hữu hạn với child và yêu cầu thoát trong thời hạn operator.
async fn run(mut command: Command, input: &[u8]) -> Output {
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input).await.unwrap();
    drop(stdin);
    timeout(Duration::from_secs(35), child.wait_with_output())
        .await
        .expect("operator child deadline")
        .unwrap()
}

/// Decode redacted settings from a separate test process with an isolated environment.
/// Giải mã cấu hình đã che credential từ process test riêng với environment cô lập.
async fn probe(root: &Path, config: Option<&Path>, url: Option<&str>, server: bool) -> Value {
    let mut command = child(
        std::env::current_exe().unwrap(),
        root,
        "mysql://localhost/printshop",
    );
    command
        .args(["--exact", "config_probe", "--nocapture"])
        .env("FORGERUST_ENV_PROBE", if server { "server" } else { "cli" });
    if let Some(path) = config {
        command.env("FORGERUST_CONFIG_FILE", path);
    }
    if let Some(url) = url {
        command.env("FORGERUST_DATABASE_URL", url);
    }
    if server {
        command
            .env("APP_PORT", "3311")
            .env("DB_MAX_CONNECTIONS", "3")
            .env(
                "AUTH_JWT_SECRET",
                "explicit-server-secret-at-least-32-bytes",
            );
    }
    let output = run(command, b"").await;
    assert!(output.status.success(), "probe process failed");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("ENV_PROBE:"))
        .map(|line| serde_json::from_str(line).unwrap())
        .expect("probe response")
}

/// Register the application root and write all project/config fixtures through FileService.
/// Đăng ký root application và ghi mọi fixture project/config qua FileService.
async fn prepare(fixture: &mut Fixture, root: &Path) -> u64 {
    let id = fixture.project(root).await;
    for (path, content) in [
        (".forgerust/project.json", json!({"id":id,"root_path":root,"name":"env-app","slug":"env-app","git_repository_url":null,"description":null,"language":"rust"}).to_string()),
        (".env", "DATABASE_URL=mysql://invalid:invalid@127.0.0.1:3306/printshop\nAUTH_JWT_SECRET=wrong-app-secret\nAPP_PORT=9999\nFORGERUST_DATABASE_URL=mysql://localhost/app_injection\n".into()),
    ] {
        fixture.state.files.write_file(id, path, content.as_bytes(), None).await.unwrap();
    }
    id
}

/// Parse quotes/comments and enforce environment, explicit-file and user-file precedence.
/// Parse quote/comment và áp dụng ưu tiên environment, file chỉ định, file user.
#[tokio::test]
async fn trusted_config_parser_precedence_and_server_compatibility() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("env-config-parser");
    let id = prepare(&mut fixture, &root).await;
    let content = "# trusted file\n\nDATABASE_URL='mysql://localhost/legacy' # alias\nFORGERUST_DATABASE_URL=\"mysql://localhost/trusted\" # prefixed wins\nFORGERUST_GLOBAL_SKILLS_ROOT='/approved/global skills'\nFORGERUST_DB_MAX_CONNECTIONS=4\nFORGERUST_WORKER_DB_MAX_CONNECTIONS=1\nAUTH_JWT_ISSUER='Config Issuer'\n";
    fixture
        .state
        .files
        .write_file(
            id,
            ".home/.config/forgerust/.env",
            b"DATABASE_URL=mysql://localhost/home_config\n",
            None,
        )
        .await
        .unwrap();
    fixture
        .state
        .files
        .write_file(id, "operator.env", content.as_bytes(), None)
        .await
        .unwrap();
    let file = root.join("operator.env");
    let home = probe(&root, None, None, false).await;
    let selected = probe(&root, Some(&file), None, false).await;
    let env_wins = probe(&root, Some(&file), Some("mysql://localhost/process"), false).await;
    let server = probe(&root, Some(&file), Some("mysql://localhost/server"), true).await;
    let server_legacy = probe(&root, Some(&file), None, true).await;
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    assert_eq!(home["value"]["database"], "/home_config");
    assert_eq!(selected["value"]["database"], "/trusted");
    assert_eq!(selected["value"]["global_root"], "/approved/global skills");
    assert_eq!(selected["value"]["max_connections"], 4);
    assert_eq!(selected["value"]["worker_connections"], 1);
    assert_eq!(env_wins["value"]["database"], "/process");
    assert_eq!(server["value"]["database"], "/server");
    assert_eq!(server["value"]["port"], 3311);
    assert_eq!(server["value"]["issuer"], "Config Issuer");
    assert_eq!(server_legacy["value"]["database"], "/printshop");
}

/// Malformed or missing explicit config must fail without exposing secret values.
/// Config chỉ định sai hoặc thiếu phải báo lỗi mà không lộ giá trị bí mật.
#[tokio::test]
async fn missing_and_malformed_trusted_config_fail_closed() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("env-config-closed");
    let id = prepare(&mut fixture, &root).await;
    let absent = probe(&root, None, None, false).await;
    let missing = probe(
        &root,
        Some(&root.join("absent.env")),
        Some("mysql://localhost/valid"),
        false,
    )
    .await;
    fixture
        .state
        .files
        .write_file(
            id,
            "bad.env",
            b"FORGERUST_DATABASE_URL='super-secret-unclosed",
            None,
        )
        .await
        .unwrap();
    let invalid = probe(&root, Some(&root.join("bad.env")), None, false).await;
    fixture
        .state
        .files
        .write_file(id, "oversized.env", &vec![b'#'; 65_537], None)
        .await
        .unwrap();
    let oversized = probe(&root, Some(&root.join("oversized.env")), None, false).await;
    let empty = probe(&root, Some(Path::new("")), None, false).await;
    let invalid_url = probe(
        &root,
        None,
        Some("postgres://user:super-secret@localhost/app"),
        false,
    )
    .await;
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    assert_eq!(absent["ok"], false);
    assert!(
        absent["error"]
            .as_str()
            .unwrap()
            .contains("control-plane database is not configured")
    );
    assert_eq!(missing["ok"], false);
    assert_eq!(invalid["ok"], false);
    assert!(!invalid.to_string().contains("super-secret"));
    assert_eq!(oversized["ok"], false);
    assert!(oversized["error"].as_str().unwrap().contains("64 KiB"));
    assert_eq!(empty["ok"], false);
    assert_eq!(invalid_url["ok"], false);
    assert!(!invalid_url.to_string().contains("super-secret"));
}

/// Run every database-using CLI group from an application cwd and prove fail-closed behavior.
/// Chạy mọi nhóm CLI dùng database từ cwd ứng dụng và chứng minh fail-closed.
#[tokio::test]
async fn all_operator_cli_groups_reject_application_only_configuration() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("env-cli-closed");
    let id = prepare(&mut fixture, &root).await;
    let id_arg = id.to_string();
    let groups: Vec<Vec<&str>> = vec![
        vec!["project", "worker", "--project-id", &id_arg],
        vec!["mcp", "tools", "list", "--json"],
        vec![
            "mcp",
            "project",
            "tools",
            "list",
            "--project-id",
            &id_arg,
            "--json",
        ],
        vec![
            "mcp",
            "client",
            "status",
            "--client",
            "codex",
            "--project-id",
            &id_arg,
            "--json",
        ],
        vec!["mcp-server", "--project-id", &id_arg],
        vec![
            "git",
            "install",
            "--project-id",
            &id_arg,
            "--dry-run",
            "--json",
        ],
        vec![
            "skills", "search", "--scope", "global", "--query", "rust", "--json",
        ],
        vec!["worker", "--project-id", &id_arg],
        vec!["migrate"],
        vec!["mcp", "daemon", "--project-id", &id_arg],
    ];
    let mut failures = Vec::new();
    for args in groups {
        let mut command = child(
            env!("CARGO_BIN_EXE_forgerust"),
            &root,
            "mysql://unused@127.0.0.1:1/printshop",
        );
        command.args(&args);
        let output = run(command, b"").await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.success() || !stderr.contains("control-plane database is not configured") {
            failures.push(format!("{}: {stderr}", args.join(" ")));
        }
    }
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Keep migration, MCP, Git, Skills and worker mutations in the configured control plane.
/// Giữ mutation migration, MCP, Git, Skills và worker trong control-plane được cấu hình.
#[tokio::test]
async fn live_cli_matrix_never_migrates_application_database() {
    let mut fixture = Fixture::isolated().await;
    let root = test_tmp_root("env-cli-matrix");
    let id = prepare(&mut fixture, &root).await;
    let schema = format!("forgerust_env_app_test_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE `{schema}`"))
        .execute(&fixture.state.db)
        .await
        .unwrap();
    let app = MySqlPoolOptions::new()
        .max_connections(2)
        .connect_with(
            (*fixture.state.db.connect_options())
                .clone()
                .database(&schema),
        )
        .await
        .unwrap();
    sqlx::query("CREATE TABLE app_sentinel (value INT NOT NULL)")
        .execute(&app)
        .await
        .unwrap();
    sqlx::query("INSERT INTO app_sentinel VALUES (2343)")
        .execute(&app)
        .await
        .unwrap();
    let mut app_url = url::Url::parse(&fixture.settings.database.url).unwrap();
    app_url.set_path(&schema);
    let config = format!(
        "DATABASE_URL='{}'\nFORGERUST_GLOBAL_SKILLS_ROOT='{}'\n",
        fixture.settings.database.url,
        root.join("global-skills").display()
    );
    fixture
        .state
        .files
        .write_file(id, ".home/.config/forgerust/.env", config.as_bytes(), None)
        .await
        .unwrap();
    fixture.state.files.write_file(id, "global-skills/env-skill/SKILL.md", b"---\nname: Env Skill\ndescription: Rust isolation acceptance\n---\n# Rust rules\nUse trusted configuration.\n", None).await.unwrap();
    let task_root = root.clone();
    let pool = fixture.state.db.clone();
    let result = tokio::spawn(async move {
        let id_arg = id.to_string();
        let cli = |args: &[&str]| {
            let mut command = child(
                env!("CARGO_BIN_EXE_forgerust"),
                &task_root,
                app_url.as_str(),
            );
            command.args(args);
            command
        };
        for args in [
            vec!["migrate"],
            vec!["project", "worker", "--project-id", &id_arg],
            vec!["mcp", "tools", "list", "--json"],
            vec![
                "mcp",
                "project",
                "tools",
                "list",
                "--project-id",
                &id_arg,
                "--json",
            ],
            vec![
                "mcp",
                "client",
                "install",
                "--client",
                "all",
                "--project-id",
                &id_arg,
                "--yes",
                "--json",
            ],
            vec![
                "mcp",
                "client",
                "status",
                "--client",
                "all",
                "--project-id",
                &id_arg,
                "--json",
            ],
            vec![
                "git",
                "install",
                "--project-id",
                &id_arg,
                "--dry-run",
                "--json",
            ],
            vec![
                "skills",
                "scan",
                "--scope",
                "global",
                "--root",
                "global-skills",
                "--yes",
                "--json",
            ],
            vec![
                "skills", "search", "--scope", "global", "--query", "Rust", "--json",
            ],
        ] {
            let output = run(cli(&args), b"").await;
            assert!(
                output.status.success(),
                "{}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n";
        let output = run(cli(&["mcp-server", "--project-id", &id_arg]), input).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(response.get("result").is_some(), "{response}");
        let files = forgerust::modules::files::service::FileService::new(pool.clone());
        for path in [".codex/config.toml", ".mcp.json"] {
            let settings = files.read_file(id, path).await.unwrap();
            let text = String::from_utf8(settings.content).unwrap();
            assert!(text.contains(&id_arg));
            assert!(!text.contains("DATABASE_URL"));
        }
        // Exercise a foreground worker, rather than only the project's activate adapter.
        // Chạy worker foreground thật thay vì chỉ kiểm tra adapter project activate.
        sqlx::query("UPDATE projects SET is_active=TRUE WHERE id=?")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        let mut worker = cli(&["worker", "--project-id", &id_arg]).spawn().unwrap();
        let ready = timeout(Duration::from_secs(15), async {
            loop {
                if worker.try_wait().unwrap().is_some() {
                    panic!("worker exited before ready");
                }
                if worker_manager::read_status(&pool, id).await.unwrap().0 == "active" {
                    break;
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        let stopped = worker_manager::request_stop(&pool, id).await;
        let exit = timeout(Duration::from_secs(5), worker.wait()).await;
        ready.expect("worker ready deadline");
        stopped.unwrap();
        assert!(exit.unwrap().unwrap().success());
    })
    .await;
    worker_manager::request_stop(&fixture.state.db, id)
        .await
        .unwrap();
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables WHERE table_schema=? ORDER BY table_name",
    )
    .bind(&schema)
    .fetch_all(&app)
    .await
    .unwrap();
    let sentinel: i32 = sqlx::query_scalar("SELECT value FROM app_sentinel")
        .fetch_one(&app)
        .await
        .unwrap();
    app.close().await;
    sqlx::query(&format!("DROP DATABASE `{schema}`"))
        .execute(&fixture.state.db)
        .await
        .unwrap();
    fixture.state.files.remove_project_root(id).await.unwrap();
    fixture.cleanup().await;
    result.unwrap();
    assert_eq!(tables, ["app_sentinel"]);
    assert_eq!(sentinel, 2343);
}
