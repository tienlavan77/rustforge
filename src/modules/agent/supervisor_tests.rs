//! Signed IPC admission and actual production-child preflight on owned disposable fixtures.
//! Admission IPC đã ký và preflight child production thật trên fixture disposable sở hữu riêng.

use super::*;
use crate::{
    config::Settings,
    modules::{agent::bridge::tests::Fixture, auth::token::generate_access_token},
};
use futures_util::FutureExt;

/// Construct a synthetic independent signer for pure protocol negatives.
/// Dựng signer độc lập tổng hợp cho negative protocol thuần.
fn auth() -> AuthSettings {
    AuthSettings {
        jwt_secret: "NATIVE_HOST_SYNTHETIC_32_BYTES_SECRET".into(),
        jwt_issuer: "native-host-test".into(),
        jwt_audience: "http-test".into(),
        access_token_ttl_secs: 60,
        refresh_token_ttl_secs: 60,
    }
}

/// Build one signed synthetic handshake without opening any pool.
/// Dựng một handshake tổng hợp đã ký không mở pool.
fn packet() -> (Hello, Request, AuthSettings) {
    let auth = auth();
    let hello = Hello {
        version: 1,
        pid: 123,
        challenge: Uuid::new_v4(),
    };
    let plan = Plan::Preflight { staged: false };
    let grant = Grant {
        version: 1,
        iss: auth.jwt_issuer.clone(),
        aud: AUD.into(),
        exp: epoch().unwrap() + 20,
        run: Uuid::new_v4(),
        session: Uuid::new_v4(),
        actor: 7,
        project: 9,
        staged: false,
        schema: format!("forgerust_mcp_test_{}", Uuid::new_v4().simple()),
        challenge: hello.challenge,
        pid: hello.pid,
        plan_sha: digest(&plan).unwrap(),
        live: false,
        provider_sha: String::new(),
    };
    let signed = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &grant,
        &EncodingKey::from_secret(auth.jwt_secret.as_bytes()),
    )
    .unwrap();
    (
        hello,
        Request {
            version: 1,
            grant: signed,
            token: "not-forwarded-to-provider".into(),
            plan,
            provider: None,
        },
        auth,
    )
}

/// Tampered scopes, wrong signer, challenge/PID mismatch and malformed envelopes fail before DB.
/// Scope bị sửa, signer sai, challenge/PID sai và envelope sai bị chặn trước DB.
#[test]
fn native_supervisor_signed_admission() {
    let (hello, mut request, auth) = packet();
    assert!(verify_request(&request, &hello, &auth).is_ok());
    request.version = 2;
    assert!(verify_request(&request, &hello, &auth).is_err());
    request.version = 1;
    request.plan = Plan::Preflight { staged: true };
    assert!(verify_request(&request, &hello, &auth).is_err());
    let (mut hello, request, auth) = packet();
    hello.challenge = Uuid::new_v4();
    assert!(verify_request(&request, &hello, &auth).is_err());
    let (mut hello, request, mut auth) = packet();
    hello.pid += 1;
    assert!(verify_request(&request, &hello, &auth).is_err());
    auth.jwt_secret = "different-key".into();
    assert!(verify_request(&request, &hello, &auth).is_err());
    for name in [
        "forgerust",
        "forgerust_mcp_test_",
        "../forgerust_mcp_test_0123",
    ] {
        assert!(!disposable_schema(name));
    }
}

/// Private request framing rejects unknown fields, oversized length, early EOF and duplicate keys.
/// Framing request riêng chặn field lạ, length quá lớn, EOF sớm và key trùng.
#[tokio::test]
async fn native_supervisor_request_bounds() {
    for bytes in [
        vec![0, 0, 128, 1],
        vec![0, 0, 0, 5, b'{'],
        [9u32.to_be_bytes().to_vec(), b"{\"x\":1}\n ".to_vec()].concat(),
    ] {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        writer.write_all(&bytes).await.unwrap();
        writer.shutdown().await.unwrap();
        assert!(receive::<Request>(&mut reader).await.is_err());
    }
}

/// Pin and recheck binary-child ownership, signed authority, both catalogs and all owned fixture cleanup.
/// Pin và kiểm tra ownership child binary, authority đã ký, hai catalog và cleanup fixture sở hữu.
#[tokio::test]
async fn native_supervisor_production_preflight() {
    let mut fixture = Fixture::new().await;
    let project = fixture.project(b"first\nORIGINAL\n").await;
    let result = std::panic::AssertUnwindSafe(async {
        fixture
            .index(project, b"pub fn synthetic_sum(a:i32,b:i32)->i32 {a+b}\n")
            .await;
        let settings = Settings::from_env().unwrap();
        let token = generate_access_token(fixture.actor, &settings.auth).unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
        let mut supervisor = NativeSupervisor::default();
        for profile in [Profile::ReadOnly, Profile::Staged] {
            let staged = profile == Profile::Staged;
            let mut issuer = NativeIssuer::for_fixture(
                fixture.pool.clone(),
                settings.auth.clone(),
                project,
                profile,
            )
            .unwrap();
            let scope = issuer
                .issue_preflight(&token.access_token, Duration::from_secs(25))
                .await
                .unwrap();
            let completion = supervisor
                .run(
                    &mut issuer,
                    scope,
                    &token.access_token,
                    &binary,
                    Plan::Preflight { staged },
                    None,
                )
                .await
                .unwrap();
            assert_eq!(completion.mode, Mode::Preflight);
            assert_eq!(completion.frames, 5);
        }
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM native_host_grants WHERE project_id=?")
                .bind(project)
                .fetch_one(&fixture.pool)
                .await
                .unwrap();
        assert_eq!(count, 0, "supervisor must delete only its owned grant row");
        supervisor.shutdown().await.unwrap();
    })
    .catch_unwind()
    .await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Calling the hidden child without inherited signed IPC must exit unsuccessfully without stdout.
/// Gọi child ẩn không có IPC kế thừa đã ký phải exit lỗi và không stdout.
#[tokio::test]
async fn native_supervisor_child_no_authority() {
    let output = Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust"))
        .arg("native-host-child")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).trim(),
        "native_host_rejected"
    );
}

/// Dropping the caller future cancels the real child; retained supervisor ownership awaits reap.
/// Drop future caller cancel child thật; ownership supervisor giữ lại để await reap.
#[tokio::test]
async fn native_supervisor_cancelled_caller_reaps_child() {
    let mut fixture = Fixture::new().await;
    let project = fixture.project(b"synthetic\n").await;
    let result = std::panic::AssertUnwindSafe(async {
        let settings = Settings::from_env().unwrap();
        let token = generate_access_token(fixture.actor, &settings.auth).unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/forgerust");
        let mut issuer = NativeIssuer::for_fixture(fixture.pool.clone(), settings.auth, project, Profile::ReadOnly).unwrap();
        let mut supervisor = NativeSupervisor::default();
        let (spawned, notified) = oneshot::channel();
        let (_release, wait) = oneshot::channel();
        supervisor.after_spawn = Some((spawned, wait));
        let scope = issuer.issue_preflight(&token.access_token, Duration::from_secs(25)).await.unwrap();
        let pid = {
            let run = supervisor.run(&mut issuer, scope, &token.access_token, &binary, Plan::Preflight { staged: false }, None);
            tokio::pin!(run);
            tokio::select! {
                pid = notified => pid.unwrap(),
                _ = &mut run => panic!("worker must pause after spawn"),
                _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("spawn notification timed out"),
            }
        }; // Dropping the polled run signals its supervised worker.
        assert_eq!(supervisor.tasks.len(), 1);
        assert!(supervisor.shutdown().await.is_err(), "cancellation is not completion");
        assert!(supervisor.tasks.is_empty());
        // SAFETY: observe only the unreused PID supplied by our owned child worker.
        // AN TOÀN: chỉ quan sát PID do worker child sở hữu cung cấp.
        let waited = unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) };
        assert_eq!(waited, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ECHILD));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM native_host_grants WHERE project_id=?")
            .bind(project).fetch_one(&fixture.pool).await.unwrap();
        assert_eq!(count, 0);
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// The database grant is single-use even for valid credentials and a valid signed scope.
/// Grant database dùng một lần ngay cả với credential hợp lệ và scope đã ký hợp lệ.
#[tokio::test]
async fn native_supervisor_atomic_grant_replay() {
    let mut fixture = Fixture::new().await;
    let project = fixture.project(b"synthetic\n").await;
    let result = std::panic::AssertUnwindSafe(async {
        let (hello, mut request, auth) = packet();
        request.token = generate_access_token(fixture.actor, &auth).unwrap().access_token;
        let mut grant = verify_request(&request, &hello, &auth).unwrap();
        grant.actor = fixture.actor; grant.project = project;
        sqlx::query("INSERT INTO native_host_grants(run_id,project_id,actor_id,expires_at) VALUES (?,?,?,?)")
            .bind(grant.run.to_string()).bind(project).bind(fixture.actor).bind(grant.exp)
            .execute(&fixture.pool).await.unwrap();
        let (mut socket, _peer) = UnixStream::pair().unwrap();
        let second = Request { version: 1, grant: request.grant.clone(), token: request.token.clone(), plan: Plan::Preflight { staged: false }, provider:None };
        child_bound(&fixture.pool, &auth, &grant, request, &mut socket).await.unwrap();
        assert!(child_bound(&fixture.pool, &auth, &grant, second, &mut socket).await.is_err());
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Enter the same child implementation in a test artifact; the transport seam is absent from production.
/// Vào cùng implementation child trong artifact test; transport seam không có trong production.
#[tokio::test]
async fn native_host_test_child() {
    let mut kind: libc::c_int = 0;
    let mut len = std::mem::size_of_val(&kind) as libc::socklen_t;
    // SAFETY: valid stack pointers; descriptor ownership is taken only by child_entry.
    // AN TOÀN: pointer stack hợp lệ; chỉ child_entry lấy ownership descriptor.
    if unsafe {
        libc::getsockopt(
            3,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&mut kind as *mut libc::c_int).cast(),
            &mut len,
        )
    } == 0
        && kind == libc::SOCK_STREAM
    {
        if child_entry().await.is_err() {
            std::process::exit(1);
        }
    }
}
