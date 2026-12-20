//! Shared JWT/database principal authentication and HTTP RBAC middleware.
//! Xác thực principal JWT/database dùng chung và middleware RBAC HTTP.

use axum::{
    extract::State,
    http::{Request, StatusCode, header::AUTHORIZATION},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::MySqlPool;

use crate::{app_state::AppState, config::AuthSettings, modules::auth::token::verify_access_token};

/// Thông tin xác thực của user được gắn vào request.
/// Authenticated user information attached to the request.
#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub id: u64,
    pub username: String,
    pub email: String,
    pub roles: Vec<String>,
}

/// Xác thực Access Token và nạp thông tin user.
/// Authenticate the Access Token and load user information.
pub async fn authenticate(
    State((pool, settings)): State<(MySqlPool, AuthSettings)>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    authenticate_inner(pool, settings, request, next).await
}

/// Authentication adapter for the application router.
/// Xác thực dùng trực tiếp AppState của router chính.
pub async fn authenticate_with_app_state(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    authenticate_inner(state.db, state.auth.settings().clone(), request, next).await
}

/// Authenticate HTTP through the same principal boundary used by the internal native issuer.
/// Xác thực HTTP qua cùng boundary principal dùng cho issuer native nội bộ.
async fn authenticate_inner(
    pool: MySqlPool,
    settings: AuthSettings,
    mut request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(token) = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    match authenticate_principal(&pool, &settings, token).await {
        Ok(principal) => {
            request.extensions_mut().insert(principal.user);
        }
        Err(status) => return status.into_response(),
    }
    next.run(request).await
}

/// Opaque principal minted only by JWT verification and current MariaDB user/role lookup.
/// Principal opaque chỉ được tạo bởi xác minh JWT và tra user/role hiện hành trong MariaDB.
pub(crate) struct VerifiedPrincipal {
    user: AuthenticatedUser,
}
impl VerifiedPrincipal {
    /// Return the authenticated database identity, never an actor chosen by a request payload.
    /// Trả identity DB đã xác thực, không nhận actor do payload request chọn.
    pub(crate) fn actor(&self) -> u64 {
        self.user.id
    }

    /// Check database-loaded role membership; JWT roles and caller booleans are not consulted.
    /// Kiểm tra role nạp từ DB; không dùng role JWT hoặc boolean của caller.
    pub(crate) fn is_admin(&self) -> bool {
        self.user
            .roles
            .iter()
            .any(|role| role.eq_ignore_ascii_case("admin"))
    }
}

/// Verify credentials and load current user/roles for HTTP and internal native control-plane callers.
/// Xác minh credential và nạp user/role hiện hành cho HTTP và caller control-plane native nội bộ.
/// The token is borrowed for verification only and is never retained or printed.
/// Token chỉ được mượn để xác minh, không giữ lại hoặc in ra.
pub(crate) async fn authenticate_principal(
    pool: &MySqlPool,
    settings: &AuthSettings,
    token: &str,
) -> Result<VerifiedPrincipal, StatusCode> {
    if token.is_empty() || token.len() > 8192 {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let claims = verify_access_token(token, settings).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user_id = claims
        .sub
        .parse::<u64>()
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user = sqlx::query_as::<_, (u64, String, String)>(
        "SELECT id, username, email FROM users WHERE id=? AND is_active=1 LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    let roles = sqlx::query_scalar::<_, String>(
        "SELECT r.role_key FROM roles r INNER JOIN user_roles ur ON ur.role_id=r.id WHERE ur.user_id=? ORDER BY r.name"
    ).bind(user_id).fetch_all(pool).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(VerifiedPrincipal {
        user: AuthenticatedUser {
            id: user.0,
            username: user.1,
            email: user.2,
            roles,
        },
    })
}

/// Kiểm tra user có role được yêu cầu hay không.
/// Check whether the authenticated user has the required role.
pub async fn require_role(
    axum::extract::State(required_role): axum::extract::State<String>,
    request: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::StatusCode;

    // User chưa được Authentication Middleware xác thực.
    // User has not been authenticated by the Authentication Middleware.
    let Some(user) = request.extensions().get::<AuthenticatedUser>() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    // Kiểm tra role từ dữ liệu đã load trong database.
    // Check the role loaded from the database.
    let has_role = user
        .roles
        .iter()
        .any(|role| role.eq_ignore_ascii_case(&required_role));

    if !has_role {
        return StatusCode::FORBIDDEN.into_response();
    }

    next.run(request).await
}
