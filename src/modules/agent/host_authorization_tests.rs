//! Native issuer tests for real JWT admission, scope ownership and disposable MariaDB state.
//! Test issuer native cho admission JWT thật, ownership scope và trạng thái MariaDB disposable.

use super::*;
use crate::modules::auth::token::generate_access_token;

/// Use a synthetic JWT authority independent from deployment secrets.
/// Dùng authority JWT tổng hợp độc lập secret deployment.
fn auth() -> AuthSettings {
    AuthSettings {
        jwt_secret: "N11_SYNTHETIC_SIGNING_SECRET_32_BYTES".into(),
        jwt_issuer: "native-n11".into(),
        jwt_audience: "native-n11".into(),
        access_token_ttl_secs: 60,
        refresh_token_ttl_secs: 60,
    }
}

/// Invalid credentials fail in the shared verifier before any database connection.
/// Credential sai thất bại tại verifier chung trước mọi kết nối database.
#[tokio::test]
async fn native_n11_issuer_bad_credentials_no_database() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .connect_lazy(&format!(
            "mysql://fixture:synthetic@{}/never_opened",
            listener.local_addr().unwrap()
        ))
        .unwrap();
    let mut issuer = NativeIssuer::for_fixture(pool.clone(), auth(), 1, Profile::ReadOnly).unwrap();
    let wrong = generate_access_token(
        1,
        &AuthSettings {
            jwt_secret: "WRONG_SECRET".into(),
            ..auth()
        },
    )
    .unwrap();
    for token in ["", "not-a-token", &wrong.access_token] {
        assert!(matches!(
            issuer.issue_preflight(token, Duration::from_secs(1)).await,
            Err(AdmissionError::Unauthenticated)
        ));
    }
    assert!(matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
    pool.close().await;
}

/// Scope ownership, project/profile mismatch, expiry and replay fail before any principal query.
/// Ownership scope, sai project/profile, hết hạn và replay thất bại trước query principal.
#[tokio::test]
async fn native_n11_issuer_scope_guards() {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .connect_lazy("mysql://fixture@127.0.0.1:1/never_opened")
        .unwrap();
    let mut issuer = NativeIssuer::for_fixture(pool.clone(), auth(), 9, Profile::ReadOnly).unwrap();
    for case in 0..5 {
        let run = Uuid::new_v4();
        let scope = NativeRunScope {
            issuer: if case == 0 { Uuid::new_v4() } else { issuer.id },
            run,
            session: Uuid::new_v4(),
            actor: 7,
            project: if case == 1 { 8 } else { 9 },
            profile: if case == 2 {
                Profile::Staged
            } else {
                Profile::ReadOnly
            },
            deadline: Instant::now() - Duration::from_secs(1),
        };
        if case != 4 {
            issuer.pending.insert(run);
        }
        let expected = match case {
            0..=2 => AdmissionError::InvalidScope,
            3 => AdmissionError::Expired,
            _ => AdmissionError::Replay,
        };
        assert_eq!(scope.require_provider(), Err(AdmissionError::Forbidden));
        assert!(
            matches!(issuer.consume_preflight(scope, "").await, Err(error) if error == expected)
        );
    }
    pool.close().await;
}

/// Authenticate and reauthorize against real isolated MariaDB rows; always clean owned fixture.
/// Xác thực và kiểm tra lại quyền trên row MariaDB cô lập thật; luôn dọn fixture sở hữu.
#[tokio::test]
async fn native_n11_issuer_disposable_database() {
    use crate::modules::agent::bridge::tests::Fixture;
    use futures_util::FutureExt;
    let mut fixture = Fixture::new().await;
    let project = fixture.project(b"synthetic fixture only\n").await;
    let result = std::panic::AssertUnwindSafe(async {
        let token = generate_access_token(fixture.actor, &auth()).unwrap();
        let mut issuer =
            NativeIssuer::for_fixture(fixture.pool.clone(), auth(), project, Profile::ReadOnly)
                .unwrap();
        let scope = issuer
            .issue_preflight(&token.access_token, Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(scope.actor, fixture.actor);
        assert_eq!(scope.project, project);
        assert_eq!(scope.require_provider(), Err(AdmissionError::Forbidden));
        issuer.preflight(scope, &token.access_token).await.unwrap();
        let scope = issuer
            .issue_preflight(&token.access_token, Duration::from_secs(10))
            .await
            .unwrap();
        sqlx::query("DELETE FROM user_roles WHERE user_id=?")
            .bind(fixture.actor)
            .execute(&fixture.pool)
            .await
            .unwrap();
        assert!(matches!(
            issuer.consume_preflight(scope, &token.access_token).await,
            Err(AdmissionError::Forbidden)
        ));
        assert!(matches!(
            issuer
                .issue_preflight(&token.access_token, Duration::from_secs(1))
                .await,
            Err(AdmissionError::Forbidden)
        ));
        sqlx::query("UPDATE users SET is_active=0 WHERE id=?")
            .bind(fixture.actor)
            .execute(&fixture.pool)
            .await
            .unwrap();
        assert!(matches!(
            issuer
                .issue_preflight(&token.access_token, Duration::from_secs(1))
                .await,
            Err(AdmissionError::Unauthenticated)
        ));
    })
    .catch_unwind()
    .await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
