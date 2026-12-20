//! Native production MCP acceptance on owned disposable schemas; no provider credentials.
//! Nghiệm thu MCP native production trên schema disposable sở hữu riêng; không credential provider.

use super::*;
use crate::modules::agent::contract::ToolArguments;
use crate::{
    config::settings::Settings,
    infrastructure::database::migration::run_migrations,
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, index_repository::replace_file,
            parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::service::FileService,
    },
};
use futures_util::FutureExt;
use serde_json::json;
use uuid::Uuid;

/// Own one disposable schema and all FileService project roots created by this test.
/// Sở hữu một schema disposable và mọi root project FileService do test tạo.
pub(crate) struct Fixture {
    pub pool: MySqlPool,
    owner: MySqlPool,
    schema: String,
    pub actor: u64,
    pub files: FileService,
    projects: Vec<u64>,
}
impl Fixture {
    /// Migrate a unique schema; never clear or mutate an application database.
    /// Migrate schema duy nhất; không xóa hoặc sửa database ứng dụng.
    pub(crate) async fn new() -> Self {
        let settings = Settings::from_env().unwrap();
        let base =
            std::env::var("FORGERUST_MCP_TEST_DATABASE_URL").unwrap_or(settings.database.url);
        let owner = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .connect(&base)
            .await
            .unwrap();
        let schema = format!("forgerust_mcp_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE `{schema}`"))
            .execute(&owner)
            .await
            .unwrap();
        let mut url = url::Url::parse(&base).unwrap();
        url.set_path(&schema);
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(4)
            .connect(url.as_str())
            .await
            .unwrap();
        run_migrations(&pool).await.unwrap();
        let actor = sqlx::query("INSERT INTO users(username,email,password_hash,is_active) VALUES ('native-admin','native@example.test','fixture',1)")
            .execute(&pool).await.unwrap().last_insert_id();
        sqlx::query(
            "INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE role_key='admin'",
        )
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
        let files = FileService::new(pool.clone());
        Self {
            pool,
            owner,
            schema,
            actor,
            files,
            projects: vec![],
        }
    }
    /// Register exact metadata and write source solely through FileService.
    /// Đăng ký metadata chính xác và chỉ ghi source qua FileService.
    pub(crate) async fn project(&mut self, content: &[u8]) -> u64 {
        let root = std::env::current_dir()
            .unwrap()
            .join(".forgerust/tmp")
            .join(format!("native-n3-{}", Uuid::new_v4().simple()));
        let name = Uuid::new_v4().to_string();
        let id = sqlx::query(
            "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,0,'stopped')",
        )
        .bind(&name)
        .bind(&name)
        .bind(root.to_str().unwrap())
        .execute(&self.pool)
        .await
        .unwrap()
        .last_insert_id();
        self.projects.push(id);
        self.files.create_project_root(id).await.unwrap();
        self.files
            .write_file(
                id,
                ".forgerust/project.json",
                json!({"id":id,"root_path":root}).to_string().as_bytes(),
                None,
            )
            .await
            .unwrap();
        self.files
            .write_file(id, "sample.md", content, None)
            .await
            .unwrap();
        id
    }
    /// Index production parser output without fabricating symbols or graph edges.
    /// Index output parser production không bịa symbol hoặc graph edge.
    pub(crate) async fn index(&self, id: u64, source: &[u8]) {
        self.files
            .write_file(id, "src/lib.rs", source, None)
            .await
            .unwrap();
        let parsed = parse_scanned_file(
            &ParserRegistry::with_supported_languages(),
            "src/lib.rs",
            crate::modules::files::checksum::calculate(source),
            source,
        )
        .unwrap();
        replace_file(CodeIndexScope::new(id).unwrap(), &self.pool, &parsed)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?",
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .unwrap();
    }
    /// Await root and database cleanup for only the resources this fixture owns.
    /// Chờ dọn root và database chỉ thuộc fixture này.
    pub(crate) async fn cleanup(self) {
        for id in self.projects {
            self.files.remove_project_root(id).await.unwrap();
        }
        self.pool.close().await;
        sqlx::query(&format!("DROP DATABASE `{}`", self.schema))
            .execute(&self.owner)
            .await
            .unwrap();
        self.owner.close().await;
    }
}
/// Admit one provider operation with the exact host request correlation.
/// Nhận một operation provider với correlation request host chính xác.
fn queue(b: &mut NativeBridge, r: &NativeRequest, id: &str, tool: ReadTool, args: Value) {
    b.receive(Envelope {
        correlation: r.correlation,
        event: ProviderEvent::ToolCall {
            provider_id: id.into(),
            tool,
            arguments: ToolArguments::complete(
                &serde_json::to_vec(&args).unwrap(),
                Limits::default(),
            )
            .unwrap(),
        },
    })
    .unwrap();
}
/// Complete a single tool round through native correlation and production MCP.
/// Hoàn thành một vòng tool qua correlation native và MCP production.
pub(crate) async fn call(b: &mut NativeBridge, tool: ReadTool, args: Value) -> ContentBlock {
    let r = b.begin_turn().unwrap();
    queue(b, &r, "provider-original-id", tool, args);
    b.receive(Envelope {
        correlation: r.correlation,
        event: ProviderEvent::Stop(super::super::contract::StopReason::ToolUse),
    })
    .unwrap();
    let result = b
        .dispatch(
            &Cancellation::default(),
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .unwrap()
        .remove(0)
        .into_block(&r)
        .unwrap();
    let next = b.continue_turn().unwrap();
    b.receive(Envelope {
        correlation: next.correlation,
        event: ProviderEvent::Stop(super::super::contract::StopReason::EndTurn),
    })
    .unwrap();
    result
}
/// Decode only successful native tool results for production assertions.
/// Chỉ decode result tool native thành công để assert production.
pub(crate) fn data(block: ContentBlock) -> Value {
    let ContentBlock::ToolResult {
        tool_use_id,
        content,
        is_error,
    } = block
    else {
        panic!("result expected")
    };
    assert_eq!(tool_use_id, "provider-original-id");
    assert!(!is_error, "{content}");
    serde_json::from_str::<Value>(&content).unwrap()["structuredContent"].clone()
}
/// Prove deterministic registry catalogs, production readers, schema checks and A/B scope.
/// Chứng minh catalog registry ổn định, reader production, schema check và scope A/B.
#[tokio::test]
async fn native_production_readers_and_isolation() {
    let mut f = Fixture::new().await;
    let a = f.project(b"first\nsecond\r\nlast").await;
    let b = f.project(b"secret B").await;
    f.index(a, b"//! Alpha reader.\npub fn alpha_reader() {}\n")
        .await;
    f.index(b, b"//! Beta private.\npub fn beta_private() {}\n")
        .await;
    let (mut bridge, control) =
        NativeBridge::create(f.pool.clone(), f.actor, a, Duration::from_secs(30), false)
            .await
            .unwrap();
    assert!(control.is_none());
    assert_eq!(
        bridge
            .definitions
            .iter()
            .map(|(t, _)| t.name())
            .collect::<Vec<_>>(),
        vec!["code_grep", "code_read", "code_search", "file_read"]
    );
    let page = data(
        call(
            &mut bridge,
            ReadTool::FileRead,
            json!({"path":"sample.md","start_line":2,"end_line":2,"max_bytes":32}),
        )
        .await,
    );
    assert_eq!(page["content"], "second\r\n");
    assert_eq!(page["source"], "disk");
    assert_eq!(page["total_lines"], 3);
    assert_eq!(page["next_line"], 3);
    assert_eq!(page["next_byte_offset"], 14);
    let found = data(
        call(
            &mut bridge,
            ReadTool::CodeSearch,
            json!({"query":"alpha_reader"}),
        )
        .await,
    );
    assert_eq!(found["project_id"], a);
    let hit = &found["results"][0];
    assert_eq!(hit["name"], "alpha_reader");
    let read = data(
        call(
            &mut bridge,
            ReadTool::CodeRead,
            json!({"path":hit["path"],"symbol":hit["symbol_key"],"expected_sha256":hit["sha256"]}),
        )
        .await,
    );
    assert!(read["content"].as_str().unwrap().contains("alpha_reader"));
    let private = data(
        call(
            &mut bridge,
            ReadTool::CodeSearch,
            json!({"query":"beta_private"}),
        )
        .await,
    );
    assert!(private["results"].as_array().unwrap().is_empty());
    let grep = data(
        call(
            &mut bridge,
            ReadTool::CodeGrep,
            json!({"pattern":"alpha_reader","path":"src/lib.rs","mode":"matches"}),
        )
        .await,
    );
    assert!(!grep.to_string().contains("beta_private"));
    for args in [
        json!({"path":"../sample.md"}),
        json!({"path":"/etc/passwd"}),
        json!({"path":"missing-private"}),
        json!({"path":"sample.md","max_bytes":65537}),
        json!({"path":42}),
    ] {
        let ContentBlock::ToolResult {
            content, is_error, ..
        } = call(&mut bridge, ReadTool::FileRead, args).await
        else {
            panic!()
        };
        assert!(is_error);
        assert_eq!(content, "native_tool_failed");
    }
    let r = bridge.begin_turn().unwrap();
    let other = NativeSession::new(ToolBoundary::DirectTextOnly, Limits::default())
        .unwrap()
        .begin_turn()
        .unwrap();
    assert_eq!(
        bridge
            .receive(Envelope {
                correlation: other.correlation,
                event: ProviderEvent::TextDelta("wrong".into())
            })
            .unwrap_err(),
        NativeError::Correlation
    );
    queue(
        &mut bridge,
        &r,
        "unique",
        ReadTool::FileRead,
        json!({"path":"sample.md"}),
    );
    assert!(
        bridge
            .receive(Envelope {
                correlation: r.correlation,
                event: ProviderEvent::ToolCall {
                    provider_id: "unique".into(),
                    tool: ReadTool::FileRead,
                    arguments: ToolArguments::complete(b"{}", Limits::default()).unwrap()
                }
            })
            .is_err()
    );
    assert!(
        bridge
            .dispatch(
                &Cancellation::default(),
                Instant::now() + Duration::from_secs(1)
            )
            .await
            .is_err()
    );
    bridge.close().await.unwrap();
    assert!(
        NativeBridge::create(f.pool.clone(), 0, a, Duration::from_secs(30), false)
            .await
            .is_err()
    );
    sqlx::query("DELETE FROM user_roles WHERE user_id=?")
        .bind(f.actor)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(
        NativeBridge::create(f.pool.clone(), f.actor, a, Duration::from_secs(30), false)
            .await
            .is_err()
    );
    f.cleanup().await;
}
/// Prove native staging stays session-local and requires explicit, current host approval.
/// Chứng minh staging native riêng session và cần host approval tường minh còn hiệu lực.
#[tokio::test]
async fn native_staging_host_approval_and_conflict() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut b, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let control = control.unwrap();
    assert_eq!(b.definitions.len(), 11);
    assert!(ReadTool::from_name("edit_commit").is_none());
    let r = b.begin_turn().unwrap();
    assert!(b.prompt("edit safely").is_ok());
    // Exact staged catalog must fit the request while content blocks remain bounded.
    // Catalog staged chính xác phải vừa request trong khi content block vẫn bounded.
    b.receive(Envelope {
        correlation: r.correlation,
        event: ProviderEvent::Stop(super::super::contract::StopReason::EndTurn),
    })
    .unwrap();
    data(call(&mut b, ReadTool::EditBegin, json!({})).await);
    data(
        call(
            &mut b,
            ReadTool::WriteFile,
            json!({"path":"sample.md","content":"staged"}),
        )
        .await,
    );
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    let staged = data(call(&mut b, ReadTool::FileRead, json!({"path":"sample.md"})).await);
    assert_eq!(staged["content"], "staged");
    assert_eq!(staged["source"], "staged");
    let (mut other, other_control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    assert_eq!(
        data(call(&mut other, ReadTool::FileRead, json!({"path":"sample.md"})).await)["content"],
        "original"
    );
    let other_control = other_control.unwrap();
    assert!(
        other_control
            .approve(control.review().await.unwrap(), Duration::from_secs(5))
            .await
            .is_err()
    );
    let wrong = other_control
        .approve(
            other_control.review().await.unwrap(),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert!(control.commit(wrong).await.is_err());
    let diff = data(call(&mut b, ReadTool::EditDiff, json!({})).await);
    assert!(diff.to_string().contains("staged"));
    let review = control.review().await.unwrap();
    let approval = control
        .approve(review, Duration::from_secs(5))
        .await
        .unwrap();
    f.files
        .write_file(
            id,
            "sample.md",
            b"concurrent",
            Some(&crate::modules::files::checksum::calculate(b"original")),
        )
        .await
        .unwrap();
    assert!(control.commit(approval).await.is_err());
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"concurrent"
    );
    b.close().await.unwrap();
    other.close().await.unwrap();
    let (mut b, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let control = control.unwrap();
    data(call(&mut b, ReadTool::EditBegin, json!({})).await);
    data(
        call(
            &mut b,
            ReadTool::WriteFile,
            json!({"path":"sample.md","content":"approved"}),
        )
        .await,
    );
    let approval = control
        .approve(control.review().await.unwrap(), Duration::from_secs(5))
        .await
        .unwrap();
    control.commit(approval).await.unwrap();
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"approved"
    );
    assert!(b.begin_turn().is_err());
    b.close().await.unwrap();
    f.cleanup().await;
}
/// Verify cancellation, timeout, expiry and revoked authority discard rather than commit.
/// Kiểm tra cancel, timeout, expiry và quyền thu hồi sẽ bỏ staging thay vì commit.
#[tokio::test]
async fn native_terminal_cleanup_and_policy_guards() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    for mode in [
        "cancel",
        "timeout",
        "drop",
        "revoke",
        "expiry",
        "approval-expiry",
        "role-revoke",
        "error",
        "eof",
    ] {
        let (mut b, control) =
            NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(2), true)
                .await
                .unwrap();
        let control = control.unwrap();
        data(call(&mut b, ReadTool::EditBegin, json!({})).await);
        data(
            call(
                &mut b,
                ReadTool::WriteFile,
                json!({"path":"sample.md","content":"unapproved"}),
            )
            .await,
        );
        if mode == "drop" {
            drop(b);
            assert!(control.review().await.is_err());
        } else {
            if mode == "error" || mode == "eof" {
                let r = b.begin_turn().unwrap();
                let event = if mode == "error" {
                    ProviderEvent::Failure(NativeError::Provider)
                } else {
                    ProviderEvent::Eof
                };
                let result = b.receive(Envelope {
                    correlation: r.correlation,
                    event,
                });
                if mode == "eof" {
                    assert!(result.is_err());
                } else {
                    assert_eq!(result.unwrap(), Effect::Failed);
                }
            } else if mode == "revoke" {
                control.discard().await.unwrap();
                assert!(b.begin_turn().is_err());
            } else if mode == "expiry" {
                tokio::time::sleep(Duration::from_millis(2100)).await;
                assert!(b.begin_turn().is_err());
            } else if mode == "approval-expiry" {
                let approval = control
                    .approve(control.review().await.unwrap(), Duration::from_millis(1))
                    .await
                    .unwrap();
                tokio::time::sleep(Duration::from_millis(5)).await;
                assert!(control.commit(approval).await.is_err());
            } else {
                let r = b.begin_turn().unwrap();
                queue(
                    &mut b,
                    &r,
                    "interrupt",
                    ReadTool::FileRead,
                    json!({"path":"sample.md"}),
                );
                b.receive(Envelope {
                    correlation: r.correlation,
                    event: ProviderEvent::Stop(super::super::contract::StopReason::ToolUse),
                })
                .unwrap();
                let cancel = Cancellation::default();
                let mut deadline = Instant::now() + Duration::from_secs(10);
                if mode == "cancel" {
                    cancel.cancel();
                } else if mode == "timeout" {
                    deadline = Instant::now();
                } else {
                    sqlx::query("DELETE FROM user_roles WHERE user_id=?")
                        .bind(f.actor)
                        .execute(&f.pool)
                        .await
                        .unwrap();
                }
                assert!(b.dispatch(&cancel, deadline).await.is_err());
                assert!(b.begin_turn().is_err());
                assert!(control.review().await.is_err());
                if mode == "role-revoke" {
                    sqlx::query("INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE role_key='admin'").bind(f.actor).execute(&f.pool).await.unwrap();
                }
            }
            b.close().await.unwrap();
        }
        assert_eq!(
            f.files.read_file(id, "sample.md").await.unwrap().content,
            b"original",
            "{mode}"
        );
    }
    for key in [
        "project_id",
        "actor_id",
        "session_id",
        "workspace_id",
        "root",
        "server",
        "token",
        "credential",
        "approval",
    ] {
        assert!(
            ToolArguments::complete(
                &serde_json::to_vec(&json!({key:1})).unwrap(),
                Limits::default()
            )
            .is_err()
        );
    }
    let response = json!({"error":{"message":"secret /absolute/path password"}});
    assert_eq!(
        bounded_result(response).unwrap(),
        ("native_tool_failed".into(), true)
    );
    assert_eq!(
        bounded_result(json!({"result":{"content":"x".repeat(65537)}})).unwrap_err(),
        NativeError::Limit
    );
    f.cleanup().await;
}

/// Reject stale requests, out-of-profile tools and cross-request result projection.
/// Từ chối request cũ, tool ngoài profile và projection result sai request.
#[tokio::test]
async fn native_request_and_profile_guards() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut b, _) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), false)
            .await
            .unwrap();
    let r = b.begin_turn().unwrap();
    assert_eq!(
        b.receive(Envelope {
            correlation: r.correlation,
            event: ProviderEvent::ToolCall {
                provider_id: "denied".into(),
                tool: ReadTool::WriteFile,
                arguments: ToolArguments::complete(b"{}", Limits::default()).unwrap()
            }
        })
        .unwrap_err(),
        NativeError::Permission
    );
    queue(
        &mut b,
        &r,
        "first",
        ReadTool::FileRead,
        json!({"path":"sample.md"}),
    );
    b.receive(Envelope {
        correlation: r.correlation,
        event: ProviderEvent::Stop(super::super::contract::StopReason::ToolUse),
    })
    .unwrap();
    let mut results = b
        .dispatch(
            &Cancellation::default(),
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert!(
        b.dispatch(
            &Cancellation::default(),
            Instant::now() + Duration::from_secs(5)
        )
        .await
        .is_err()
    );
    let next = b.continue_turn().unwrap();
    assert_eq!(
        results.remove(0).into_block(&next).unwrap_err(),
        NativeError::Correlation
    );
    assert_eq!(
        b.receive(Envelope {
            correlation: r.correlation,
            event: ProviderEvent::TextDelta("late".into())
        })
        .unwrap_err(),
        NativeError::Correlation
    );
    assert_eq!(
        b.receive(Envelope {
            correlation: next.correlation,
            event: ProviderEvent::ToolCall {
                provider_id: "first".into(),
                tool: ReadTool::FileRead,
                arguments: ToolArguments::complete(b"{}", Limits::default()).unwrap()
            }
        })
        .unwrap_err(),
        NativeError::Correlation
    );
    b.close().await.unwrap();
    assert!(
        NativeBridge::create(
            f.pool.clone(),
            f.actor,
            u64::MAX,
            Duration::from_secs(30),
            false
        )
        .await
        .is_err()
    );
    sqlx::query("UPDATE users SET is_active=0 WHERE id=?")
        .bind(f.actor)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), false)
            .await
            .is_err()
    );
    f.cleanup().await;
}
/// Exercise no-follow and bounded-result failure through native production dispatch.
/// Kiểm tra no-follow và lỗi result quá quota qua dispatch native production.
#[tokio::test]
async fn native_no_follow_and_result_limit() {
    let mut f = Fixture::new().await;
    let a = f.project(b"original A").await;
    let other = f.project(b"secret B").await;
    let root: String = sqlx::query_scalar("SELECT root_path FROM projects WHERE id=?")
        .bind(a)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let target: String = sqlx::query_scalar("SELECT root_path FROM projects WHERE id=?")
        .bind(other)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    // Only create malicious fixture metadata; every attempted read still uses FileService.
    // Chỉ tạo metadata fixture độc hại; mọi lần đọc thử vẫn qua FileService.
    std::os::unix::fs::symlink(
        std::path::Path::new(&target).join("sample.md"),
        std::path::Path::new(&root).join("linked.md"),
    )
    .unwrap();
    let (mut b, _) =
        NativeBridge::create(f.pool.clone(), f.actor, a, Duration::from_secs(30), false)
            .await
            .unwrap();
    let ContentBlock::ToolResult {
        content, is_error, ..
    } = call(&mut b, ReadTool::FileRead, json!({"path":"linked.md"})).await
    else {
        panic!()
    };
    assert!(is_error);
    assert_eq!(content, "native_tool_failed");
    f.files
        .write_file(a, "large.md", &vec![b'x'; 60000], None)
        .await
        .unwrap();
    let r = b.begin_turn().unwrap();
    queue(
        &mut b,
        &r,
        "large",
        ReadTool::FileRead,
        json!({"path":"large.md","max_bytes":65536}),
    );
    b.receive(Envelope {
        correlation: r.correlation,
        event: ProviderEvent::Stop(super::super::contract::StopReason::ToolUse),
    })
    .unwrap();
    assert_eq!(
        b.dispatch(
            &Cancellation::default(),
            Instant::now() + Duration::from_secs(5)
        )
        .await
        .unwrap_err(),
        NativeError::Limit
    );
    assert!(b.begin_turn().is_err());
    b.close().await.unwrap();
    assert_eq!(
        f.files.read_file(other, "sample.md").await.unwrap().content,
        b"secret B"
    );
    f.cleanup().await;
}

/// A failed provider turn must never dispatch its queued edit in a later turn.
/// Turn provider thất bại không được dispatch edit đã xếp hàng trong turn sau.
#[tokio::test]
async fn native_failed_turn_drops_queued_mutation() {
    let mut f = Fixture::new().await;
    let id = f.project(b"original").await;
    let (mut b, control) =
        NativeBridge::create(f.pool.clone(), f.actor, id, Duration::from_secs(30), true)
            .await
            .unwrap();
    let r = b.begin_turn().unwrap();
    queue(
        &mut b,
        &r,
        "abandoned",
        ReadTool::WriteFile,
        json!({"path":"sample.md","content":"stale mutation"}),
    );
    assert!(
        b.receive(Envelope {
            correlation: r.correlation,
            event: ProviderEvent::Eof
        })
        .is_err()
    );
    let read = data(call(&mut b, ReadTool::FileRead, json!({"path":"sample.md"})).await);
    assert_eq!(read["content"], "original");
    assert_eq!(read["source"], "disk");
    assert!(
        !control
            .unwrap()
            .review()
            .await
            .unwrap()
            .diff()
            .to_string()
            .contains("stale mutation")
    );
    assert_eq!(
        f.files.read_file(id, "sample.md").await.unwrap().content,
        b"original"
    );
    b.close().await.unwrap();
    f.cleanup().await;
}

/// A production observation receipt survives owner drop without holding a lease or storage.
/// Receipt observation production tồn tại sau khi drop owner mà không giữ lease hoặc storage.
#[tokio::test]
async fn native_production_entry_receipt() {
    use crate::modules::mcp::agent_edits::EntryObservation;
    let mut f = Fixture::new().await;
    let project = f.project(b"original").await;
    let result = std::panic::AssertUnwindSafe(async {
        let (mut b, control) = NativeBridge::create(
            f.pool.clone(),
            f.actor,
            project,
            Duration::from_secs(30),
            true,
        )
        .await
        .unwrap();
        let control = control.unwrap();
        let baseline = f.files.read_file(project, "sample.md").await.unwrap();
        let write = b
            .connection
            .call("write_file", json!({"path":"sample.md","content":"staged"}))
            .await
            .unwrap();
        assert!(write.get("error").is_none());
        let read = b
            .connection
            .call("file_read", json!({"path":"sample.md"}))
            .await
            .unwrap();
        assert_eq!(read["result"]["structuredContent"]["source"], "staged");
        assert_eq!(read["result"]["structuredContent"]["content"], "staged");
        assert!(matches!(
            control.observe_entry(project + 1, "sample.md").await,
            Err(EntryObservation::PermissionDenied)
        ));
        assert!(matches!(
            control.observe_entry(project, "../sample.md").await,
            Err(EntryObservation::PermissionDenied)
        ));
        let (present, receipt) = control.observe_entry(project, "sample.md").await.unwrap();
        assert!(present);
        assert_eq!(receipt.after_close(), EntryObservation::SessionGone);
        drop(control);
        b.close().await.unwrap();
        drop(b);
        assert_eq!(receipt.after_close(), EntryObservation::Absent);
        let after = f.files.read_file(project, "sample.md").await.unwrap();
        assert_eq!(baseline.content, after.content);
        assert_eq!(
            crate::modules::files::checksum::calculate(&baseline.content),
            crate::modules::files::checksum::calculate(&after.content)
        );
        drop(receipt);
    })
    .catch_unwind()
    .await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// The production staged proof requires correlated readback and its own terminal receipt.
/// Proof staged production yêu cầu readback correlated và receipt terminal của chính nó.
#[tokio::test]
async fn native_staged_proof_fail_closed() {
    use crate::modules::agent::acceptance::staged_evidence::{StageContract, verify};
    let mut f = Fixture::new().await;
    let project = f.project(b"original").await;
    let result = std::panic::AssertUnwindSafe(async {
        for case in 0..4 {
            let contract = StageContract {
                actor: if case == 3 { f.actor + 1 } else { f.actor },
                project,
                path: "sample.md".into(),
                baseline_sha: crate::modules::files::checksum::calculate(b"original"),
                staged_sha: crate::modules::files::checksum::calculate(if case == 1 {
                    b"wrong"
                } else {
                    b"changed"
                }),
                staged_line: "changed".into(),
                start: 1,
                end: 1,
            };
            let pass = verify(contract, f.files.clone(), async {
                let Ok((mut bridge, control)) = NativeBridge::create(
                    f.pool.clone(),
                    f.actor,
                    project,
                    Duration::from_secs(10),
                    true,
                )
                .await
                else {
                    return false;
                };
                drop(control);
                let edited = bridge
                    .connection
                    .call(
                        "edit_file",
                        json!({"path":"sample.md","old_string":"original","new_string":"changed"}),
                    )
                    .await;
                if case != 2 {
                    let _ = bridge
                        .connection
                        .call(
                            "file_read",
                            json!({"path":"sample.md","start_line":1,"end_line":1}),
                        )
                        .await;
                }
                let closed = bridge.close().await.is_ok();
                edited.is_ok() && closed
            })
            .await;
            assert_eq!(
                pass,
                case == 0,
                "wrong SHA, missing observation and foreign actor must fail"
            );
        }
    })
    .catch_unwind()
    .await;
    f.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
