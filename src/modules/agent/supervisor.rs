//! Authenticated one-shot native supervisor, inherited socketpair and production A/B producers.
//! Supervisor native xác thực dùng một lần, socketpair kế thừa và producer A/B production.

use super::{
    ReadContract, ReadVerdict,
    cancel_evidence::{CancelCase, Proof as CancelProof},
    host_authorization::{NativeIssuer, NativeRunScope, Profile},
    host_evidence::{self, Expected, Mode, WireCompletion},
    provider_policy::HostProvider,
    staged_evidence::{self, StageContract},
    verify_execution,
};
use crate::{
    config::{AuthSettings, Settings},
    modules::{
        auth::middleware::authenticate_principal,
        files::{checksum, service::FileService},
    },
};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::{
    MySqlPool,
    mysql::{MySqlConnectOptions, MySqlPoolOptions},
};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd},
    path::Path,
    process::Stdio,
    str::FromStr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    process::Command,
    sync::oneshot,
    task::JoinHandle,
    time::{timeout, timeout_at},
};
use uuid::Uuid;

const FD: i32 = 3;
const CAP: usize = 32768;
const AUD: &str = "forgerust-native-host/v1";

/// Only host-selected cases are signed; preflight cannot contain a provider request.
/// Chỉ ca host chọn được ký; preflight không chứa request provider.
#[derive(Serialize, Deserialize)]
#[serde(tag = "case", rename_all = "snake_case", deny_unknown_fields)]
pub enum Plan {
    Preflight {
        staged: bool,
    },
    Read {
        contract: ReadContract,
        prompt: String,
    },
    Staged {
        contract: StageContract,
        prompt: String,
    },
    Cancel {
        scenario: CancelCase,
        prompt: String,
    },
}
impl Plan {
    /// Resolve evidence mode from the signed host plan, never from model output.
    /// Resolve mode evidence từ plan host đã ký, không từ output model.
    fn mode(&self) -> Mode {
        match self {
            Self::Preflight { .. } => Mode::Preflight,
            Self::Read { .. } => Mode::Read,
            Self::Staged { .. } => Mode::Staged,
            Self::Cancel {
                scenario: CancelCase::Sse,
                ..
            } => Mode::CancelSse,
            Self::Cancel {
                scenario: CancelCase::Rpc,
                ..
            } => Mode::CancelRpc,
        }
    }
    /// Require exact actor/project/profile agreement before any provider or pool side effect.
    /// Yêu cầu actor/project/profile khớp trước mọi side effect provider hoặc pool.
    fn matches(&self, actor: u64, project: u64, staged: bool) -> bool {
        match self {
            Self::Preflight { staged: p } => *p == staged,
            Self::Cancel { prompt, .. } => !staged && !prompt.is_empty() && prompt.len() <= 32768,
            Self::Read {
                contract: c,
                prompt,
            } => {
                !staged
                    && c.actor == actor
                    && c.project == project
                    && !prompt.is_empty()
                    && prompt.len() <= 32768
            }
            Self::Staged {
                contract: c,
                prompt,
            } => {
                staged
                    && c.actor == actor
                    && c.project == project
                    && !prompt.is_empty()
                    && prompt.len() <= 32768
            }
        }
    }
}

/// Explicit host consent tied to one immutable plan; never deserialized or available to the model.
/// Đồng ý host tường minh gắn một plan bất biến; không deserialize hoặc cấp cho model.
pub struct ProviderConsent {
    digest: String,
    provider: Option<HostProvider>,
}
impl ProviderConsent {
    /// Seal an explicit runtime-secret snapshot only after the runner has validated operator consent.
    /// Niêm phong snapshot runtime-secret tường minh sau khi runner kiểm tra consent operator.
    pub(crate) fn for_runner(plan: &Plan, provider: HostProvider) -> io::Result<Self> {
        let policy = provider.policy.sha().map_err(|_| rejected())?;
        Ok(Self {
            digest: digest(&(plan, policy))?,
            provider: Some(provider),
        })
    }

    /// Record the operator's separate approval of this exact plan and provider data before live execution.
    /// Ghi approval riêng của operator cho đúng plan và dữ liệu provider trước thực thi live.
    /// Trusted control-plane code calls this only after operator approval; tests never grant live consent.
    /// Code control-plane tin cậy chỉ gọi sau approval operator; test không cấp consent live.
    pub fn approved(plan: &Plan) -> io::Result<Self> {
        let policy =
            crate::cli::commands::agent_native::host_policy_sha().map_err(|_| rejected())?;
        Ok(Self {
            digest: digest(&(plan, policy))?,
            provider: None,
        })
    }
}

/// Versioned challenge from the owned child; no database or provider is opened for handshake.
/// Challenge versioned từ child sở hữu; chưa mở database/provider cho handshake.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    version: u8,
    pid: u32,
    challenge: Uuid,
}

/// Signed scope is verified with the independent trusted host JWT authority, not a key in IPC.
/// Scope đã ký được xác minh bằng authority JWT host tin cậy độc lập, không bằng key trong IPC.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    iss: String,
    aud: String,
    exp: u64,
    version: u8,
    run: Uuid,
    session: Uuid,
    actor: u64,
    project: u64,
    staged: bool,
    schema: String,
    challenge: Uuid,
    pid: u32,
    plan_sha: String,
    live: bool,
    provider_sha: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    grant: String,
    token: String,
    plan: Plan,
    #[serde(default)]
    provider: Option<HostProvider>,
}

/// Correlate a cancellation trigger to the admitted child before the parent sends SIGINT.
/// Đối chiếu trigger cancellation với child đã admit trước khi parent gửi SIGINT.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready {
    version: u8,
    run: Uuid,
    session: Uuid,
    case: CancelCase,
}

/// Return a fixed error without reflecting secrets, source, grant or upstream diagnostics.
/// Trả lỗi cố định không phản chiếu secret, source, grant hoặc diagnostic upstream.
fn rejected() -> io::Error {
    io::Error::other("native_host_rejected")
}

/// Read the wall clock with checked epoch handling.
/// Đọc đồng hồ wall với xử lý epoch có kiểm tra.
fn epoch() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| rejected())
}

/// Hash only the approved plan, never credentials; the digest is kept in signed IPC only.
/// Chỉ hash plan đã duyệt, không credential; digest chỉ ở trong IPC đã ký.
fn digest<T: Serialize>(value: &T) -> io::Result<String> {
    Ok(checksum::calculate(
        &serde_json::to_vec(value).map_err(|_| rejected())?,
    ))
}

/// Write a length-prefixed bounded private frame; never use stdout for host evidence.
/// Ghi frame riêng length-prefixed bounded; không dùng stdout cho evidence host.
async fn send<T: Serialize>(socket: &mut UnixStream, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| rejected())?;
    if bytes.len() > CAP {
        return Err(rejected());
    }
    socket.write_u32(bytes.len() as u32).await?;
    socket.write_all(&bytes).await
}

/// Validate length before allocating; EOF/unknown fields/duplicates fail closed through Serde.
/// Kiểm tra length trước cấp phát; EOF/field lạ/key trùng fail-closed qua Serde.
async fn receive<T: serde::de::DeserializeOwned>(socket: &mut UnixStream) -> io::Result<T> {
    let len = socket.read_u32().await? as usize;
    if len == 0 || len > CAP {
        return Err(rejected());
    }
    let mut bytes = vec![0; len];
    socket.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).map_err(|_| rejected())
}

/// Retain cleanup tasks in the supervisor even if the caller drops its run future.
/// Giữ task cleanup trong supervisor kể cả khi caller drop future run.
#[derive(Default)]
pub struct NativeSupervisor {
    tasks: Vec<JoinHandle<io::Result<WireCompletion>>>,
    #[cfg(test)]
    after_spawn: Option<(oneshot::Sender<u32>, oneshot::Receiver<()>)>,
}

/// Dropping a caller signals its still-supervised worker to kill/reap its owned process group.
/// Drop caller signal worker vẫn do supervisor giữ để kill/reap process group sở hữu.
struct CancelOnDrop(Option<oneshot::Sender<()>>);
impl Drop for CancelOnDrop {
    /// Request supervised cleanup without spawning a destructor task.
    /// Yêu cầu cleanup có supervisor mà không spawn task destructor.
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

impl NativeSupervisor {
    /// Consume current authenticated authority, sign an exact scoped plan and supervise one binary child.
    /// Dùng authority xác thực hiện hành, ký đúng plan scope và giám sát một child binary.
    pub async fn run(
        &mut self,
        issuer: &mut NativeIssuer,
        scope: NativeRunScope,
        token: &str,
        binary: &Path,
        plan: Plan,
        consent: Option<ProviderConsent>,
    ) -> io::Result<WireCompletion> {
        let scope = issuer
            .consume_preflight(scope, token)
            .await
            .map_err(|_| rejected())?;
        let staged = scope.profile == Profile::Staged;
        let mode = plan.mode();
        let plan_sha = digest(&plan)?;
        let live = mode != Mode::Preflight;
        if live && consent.is_none() {
            return Err(rejected());
        }
        let provider_sha = if live {
            match consent.as_ref().and_then(|c| c.provider.as_ref()) {
                Some(provider) => provider.policy.sha().map_err(|_| rejected())?,
                None => {
                    crate::cli::commands::agent_native::host_policy_sha().map_err(|_| rejected())?
                }
            }
        } else {
            String::new()
        };
        let approved = consent
            .as_ref()
            .is_some_and(|c| digest(&(&plan, &provider_sha)).is_ok_and(|d| d == c.digest));
        let provider = consent.and_then(|c| c.provider);
        if !plan.matches(scope.actor, scope.project, staged) || (live && !approved) {
            return Err(rejected());
        }
        let schema = issuer
            .pool
            .connect_options()
            .get_database()
            .map(str::to_owned)
            .ok_or_else(rejected)?;
        // Native acceptance may target only owner-provisioned disposable schemas.
        // Acceptance native chỉ được nhắm schema disposable do owner provision.
        if !disposable_schema(&schema) {
            return Err(rejected());
        }
        let expected = Expected {
            run: scope.run,
            session: scope.session,
            mode,
        };
        let pool = issuer.pool.clone();
        let settings = issuer.settings.clone();
        let binary = FileService::agent_runtime_executable(binary).map_err(|_| rejected())?;
        let token = token.to_owned();
        let (cancel, cancelled) = oneshot::channel();
        let mut guard = CancelOnDrop(Some(cancel));
        #[cfg(test)]
        let after_spawn = self.after_spawn.take();
        self.tasks.push(tokio::spawn(async move {
            worker(
                pool,
                settings,
                scope,
                schema,
                binary,
                plan,
                plan_sha,
                live,
                provider_sha,
                provider,
                token,
                expected,
                cancelled,
                #[cfg(test)]
                after_spawn,
            )
            .await
        }));
        let index = self.tasks.len() - 1;
        let result = (&mut self.tasks[index]).await.map_err(|_| rejected())?;
        guard.0.take(); // Successful/failed worker has already awaited child cleanup.
        self.tasks.swap_remove(index);
        result
    }

    /// Await all retained workers after caller cancellation; no child or pool ownership is abandoned.
    /// Chờ mọi worker giữ lại sau cancel caller; không bỏ ownership child hoặc pool.
    pub async fn shutdown(&mut self) -> io::Result<()> {
        let mut failure = None;
        for task in self.tasks.drain(..) {
            match task.await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => {
                    failure.get_or_insert(error);
                }
                Err(_) => {
                    failure.get_or_insert_with(rejected);
                }
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// Accept only generated disposable schema names, preventing application-schema selection through IPC.
/// Chỉ nhận tên schema disposable đã sinh, ngăn chọn schema ứng dụng qua IPC.
fn disposable_schema(schema: &str) -> bool {
    schema
        .strip_prefix("forgerust_mcp_test_")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Signal/reap only the unreaped child process group created by this worker.
/// Signal/reap riêng process group child chưa reap do worker tạo.
async fn reap(child: &mut tokio::process::Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        if let Some(pid) = child.id() {
            // SAFETY: this PID/group is our unreaped child, created with process_group(0).
            // AN TOÀN: PID/group thuộc child chưa reap, được tạo bằng process_group(0).
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        let _ = child.start_kill();
    }
    child.wait().await?;
    Ok(())
}

/// Own socketpair, child and grant row; cleanup runs on cancellation, framing failure and normal completion.
/// Sở hữu socketpair, child và row grant; cleanup chạy khi cancel, lỗi framing và hoàn tất.
#[allow(clippy::too_many_arguments)]
async fn worker(
    pool: MySqlPool,
    settings: AuthSettings,
    scope: NativeRunScope,
    schema: String,
    binary: std::path::PathBuf,
    plan: Plan,
    plan_sha: String,
    live: bool,
    provider_sha: String,
    provider: Option<HostProvider>,
    token: String,
    expected: Expected,
    mut cancelled: oneshot::Receiver<()>,
    #[cfg(test)] after_spawn: Option<(oneshot::Sender<u32>, oneshot::Receiver<()>)>,
) -> io::Result<WireCompletion> {
    let (parent, child_socket) = std::os::unix::net::UnixStream::pair()?;
    parent.set_nonblocking(true)?;
    let fd = child_socket.as_raw_fd();
    let mut command = Command::new(&binary);
    #[cfg(test)]
    let test_artifact = std::env::current_exe().is_ok_and(|p| p == binary);
    #[cfg(not(test))]
    let test_artifact = false;
    if test_artifact {
        #[cfg(test)]
        command.args([
            "--exact",
            "modules::agent::acceptance::supervisor::tests::native_host_test_child",
            "--nocapture",
        ]);
    } else {
        command.arg("native-host-child");
    }
    command
        .env_remove("ANTHROPIC_API_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command.process_group(0);
    // SAFETY: pre_exec uses only async-signal-safe descriptor operations, with owned socket FD.
    // AN TOÀN: pre_exec chỉ dùng thao tác FD async-signal-safe với FD socket sở hữu.
    unsafe {
        command.pre_exec(move || {
            if fd != FD && libc::dup2(fd, FD) < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::fcntl(FD, libc::F_SETFD, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|_| rejected())?;
    drop(child_socket);
    let mut socket = UnixStream::from_std(parent)?;
    let deadline = scope.deadline;
    let run_id = scope.run.to_string();
    let work = async {
        #[cfg(test)]
        if let Some((spawned, release)) = after_spawn {
            let _ = spawned.send(child.id().ok_or_else(rejected)?);
            let _ = release.await;
        }
        let hello: Hello = receive(&mut socket).await?;
        if hello.version != 1 || hello.challenge.is_nil() || Some(hello.pid) != child.id() {
            return Err(rejected());
        }
        let exp = epoch()?.checked_add(30).ok_or_else(rejected)?;
        sqlx::query("INSERT INTO native_host_grants(run_id,project_id,actor_id,expires_at) VALUES (?,?,?,?)")
            .bind(&run_id).bind(scope.project).bind(scope.actor).bind(exp).execute(&pool).await.map_err(|_| rejected())?;
        let grant = Grant {
            iss: settings.jwt_issuer.clone(),
            aud: AUD.into(),
            exp,
            version: 1,
            run: scope.run,
            session: scope.session,
            actor: scope.actor,
            project: scope.project,
            staged: scope.profile == Profile::Staged,
            schema,
            challenge: hello.challenge,
            pid: hello.pid,
            plan_sha,
            live,
            provider_sha,
        };
        let signed = jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &grant,
            &EncodingKey::from_secret(settings.jwt_secret.as_bytes()),
        )
        .map_err(|_| rejected())?;
        let cancel_case = match &plan {
            Plan::Cancel { scenario: case, .. } => Some(*case),
            _ => None,
        };
        send(
            &mut socket,
            &Request {
                version: 1,
                grant: signed,
                token,
                plan,
                provider,
            },
        )
        .await?;
        socket.shutdown().await?; // No extra request frames are permitted after this exact envelope.
        if let Some(case) = cancel_case {
            let ready: Ready = receive(&mut socket).await?;
            if ready.version != 1
                || ready.run != scope.run
                || ready.session != scope.session
                || ready.case != case
            {
                return Err(rejected());
            }
            // SAFETY: only signal our unreaped owned child after authenticated readiness.
            // AN TOÀN: chỉ signal child sở hữu chưa reap sau readiness đã xác thực.
            if unsafe { libc::kill(child.id().ok_or_else(rejected)? as i32, libc::SIGINT) } != 0 {
                return Err(rejected());
            }
        }
        let stdout = child.stdout.take().ok_or_else(rejected)?;
        let stderr = child.stderr.take().ok_or_else(rejected)?;
        let (wire, (), ()) = tokio::try_join!(
            host_evidence::validate_stream(&mut socket, expected, deadline),
            drain(stdout),
            drain(stderr)
        )?;
        if !child.wait().await?.success() {
            return Err(rejected());
        }
        Ok(wire)
    };
    let result = tokio::select! { biased;
        _ = &mut cancelled => Err(io::Error::other("native_host_cancelled")),
        result = timeout_at(deadline, work) => result.map_err(|_| rejected()).and_then(|r| r),
    };
    let reaped = reap(&mut child).await;
    let removed = sqlx::query(
        "DELETE FROM native_host_grants WHERE run_id=? AND project_id=? AND actor_id=?",
    )
    .bind(&run_id)
    .bind(scope.project)
    .bind(scope.actor)
    .execute(&pool)
    .await
    .map_err(|_| rejected());
    reaped?;
    removed?;
    result
}

/// Bound untrusted output while retaining neither transcript nor a transcript digest.
/// Giới hạn output không tin cậy, không giữ transcript hoặc digest transcript.
async fn drain<R: tokio::io::AsyncRead + Unpin>(reader: R) -> io::Result<()> {
    let count = tokio::io::copy(&mut reader.take(65537), &mut tokio::io::sink()).await?;
    if count > 65536 {
        return Err(rejected());
    }
    Ok(())
}

/// Verify an issuer signature, exact challenge/plan and finite policy before opening any database pool.
/// Xác minh chữ ký issuer, đúng challenge/plan và policy hữu hạn trước mở pool database.
fn verify_request(request: &Request, hello: &Hello, auth: &AuthSettings) -> io::Result<Grant> {
    if request.version != 1 || request.token.len() > 8192 {
        return Err(rejected());
    }
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_issuer(&[&auth.jwt_issuer]);
    validation.set_audience(&[AUD]);
    validation.leeway = 0;
    let grant = jsonwebtoken::decode::<Grant>(
        &request.grant,
        &DecodingKey::from_secret(auth.jwt_secret.as_bytes()),
        &validation,
    )
    .map_err(|_| rejected())?
    .claims;
    if grant.version != 1
        || grant.challenge != hello.challenge
        || grant.pid != hello.pid
        || grant.run.is_nil()
        || grant.session.is_nil()
        || grant.actor == 0
        || grant.project == 0
        || grant.exp > epoch()?.saturating_add(30)
        || !disposable_schema(&grant.schema)
        || grant.plan_sha != digest(&request.plan)?
        || !request
            .plan
            .matches(grant.actor, grant.project, grant.staged)
        || (request.plan.mode() != Mode::Preflight && !grant.live)
    {
        return Err(rejected());
    }
    Ok(grant)
}

/// Enter the production child using FD 3 only for transport; signed authority and DB one-shot admission are mandatory.
/// Vào child production qua FD 3 chỉ để transport; bắt buộc authority đã ký và admission DB dùng một lần.
#[cfg(unix)]
pub(crate) async fn child_entry() -> io::Result<()> {
    // Check descriptor kind before taking ownership; arbitrary regular files/stdout are refused.
    // Kiểm tra loại descriptor trước lấy ownership; từ chối file thường/stdout tùy ý.
    let mut kind: libc::c_int = 0;
    let mut len = std::mem::size_of_val(&kind) as libc::socklen_t;
    // SAFETY: pointers refer to valid stack values of the specified lengths.
    // AN TOÀN: pointer trỏ vào giá trị stack hợp lệ đúng length.
    if unsafe {
        libc::getsockopt(
            FD,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&mut kind as *mut libc::c_int).cast(),
            &mut len,
        )
    } != 0
        || kind != libc::SOCK_STREAM
    {
        return Err(rejected());
    }
    // SAFETY: the inherited socket is uniquely owned by this child endpoint.
    // AN TOÀN: socket kế thừa thuộc duy nhất endpoint child này.
    let raw = unsafe { std::os::unix::net::UnixStream::from_raw_fd(FD) };
    raw.set_nonblocking(true)?;
    let mut socket = UnixStream::from_std(raw)?;
    let hello = Hello {
        version: 1,
        pid: std::process::id(),
        challenge: Uuid::new_v4(),
    };
    send(&mut socket, &hello).await?;
    let request: Request = timeout(Duration::from_secs(3), receive(&mut socket))
        .await
        .map_err(|_| rejected())??;
    // Require request EOF before accepting the envelope: extra frames cannot race admission.
    // Yêu cầu EOF request trước nhận envelope: frame dư không thể race admission.
    match timeout(Duration::from_secs(1), socket.read_u8())
        .await
        .map_err(|_| rejected())?
    {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
        _ => return Err(rejected()),
    }
    let settings = Settings::from_env().map_err(|_| rejected())?;
    let grant = verify_request(&request, &hello, &settings.auth)?;
    if grant.live
        && match request.provider.as_ref() {
            Some(p) => p.policy.sha().map_err(|_| rejected())?,
            None => {
                crate::cli::commands::agent_native::host_policy_sha().map_err(|_| rejected())?
            }
        } != grant.provider_sha
    {
        return Err(rejected());
    }
    let options = MySqlConnectOptions::from_str(&settings.database.url)
        .map_err(|_| rejected())?
        .database(&grant.schema);
    let pool = MySqlPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(options)
        .await
        .map_err(|_| rejected())?;
    let requests = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let observed = requests.clone();
    let result = timeout(
        Duration::from_secs(30),
        crate::modules::agent::observer::monitor(
            child_bound(&pool, &settings.auth, &grant, request, &mut socket),
            std::sync::Arc::new(move |e| {
                if matches!(e, crate::modules::agent::observer::Event::Request) {
                    observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }),
        ),
    )
    .await;
    timeout(Duration::from_secs(5), pool.close())
        .await
        .map_err(|_| rejected())?;
    let (events, complete) = result.map_err(|_| rejected())?;
    if !complete {
        return Err(rejected());
    }
    let events = events?;
    // All frames come from the trusted owner after awaited terminal cleanup, never from model text.
    // Mọi frame từ owner tin cậy sau khi await cleanup terminal, không từ text model.
    for (i, event) in events.iter().enumerate() {
        let mode = grant_mode(&events);
        let frame = serde_json::json!({"version":1,"run":grant.run,"session":grant.session,"mode":mode,"sequence":i+1,"event":event});
        let mut frame = frame;
        if *event == "done" {
            frame["requests"] =
                serde_json::json!(requests.load(std::sync::atomic::Ordering::Relaxed));
        }
        let mut bytes = serde_json::to_vec(&frame).map_err(|_| rejected())?;
        bytes.push(b'\n');
        socket.write_all(&bytes).await?;
    }
    socket.shutdown().await
}

/// Determine the finite mode from the owner-selected completed event sequence.
/// Xác định mode hữu hạn từ sequence event hoàn tất do owner chọn.
fn grant_mode(events: &[&str]) -> &'static str {
    if events.contains(&"read_pass") {
        "read"
    } else if events.contains(&"entry_absent") {
        "staged"
    } else if events.contains(&"cancel_sse") {
        "cancel_sse"
    } else if events.contains(&"cancel_rpc") {
        "cancel_rpc"
    } else {
        "preflight"
    }
}

/// Atomically consume the signed one-use grant, reauthenticate current principal and run the fixed case.
/// Dùng nguyên tử grant đã ký một lần, xác thực lại principal hiện hành và chạy ca cố định.
async fn child_bound(
    pool: &MySqlPool,
    auth: &AuthSettings,
    grant: &Grant,
    request: Request,
    socket: &mut UnixStream,
) -> io::Result<Vec<&'static str>> {
    let principal = authenticate_principal(pool, auth, &request.token)
        .await
        .map_err(|_| rejected())?;
    if principal.actor() != grant.actor || !principal.is_admin() {
        return Err(rejected());
    }
    let consumed = sqlx::query("UPDATE native_host_grants SET consumed=TRUE WHERE run_id=? AND project_id=? AND actor_id=? AND consumed=FALSE AND expires_at>=?")
        .bind(grant.run.to_string()).bind(grant.project).bind(grant.actor).bind(epoch()?)
        .execute(pool).await.map_err(|_| rejected())?.rows_affected();
    if consumed != 1 {
        return Err(rejected());
    }
    let files = FileService::new(pool.clone());
    let metadata = files
        .read_project_metadata(grant.project)
        .await
        .map_err(|_| rejected())?;
    let meta: serde_json::Value =
        serde_json::from_slice(&metadata.content).map_err(|_| rejected())?;
    let root = files
        .resolve_search_scope(grant.project, None)
        .await
        .map_err(|_| rejected())?
        .project_root;
    let components: Vec<_> = root.components().map(|c| c.as_os_str()).collect();
    if meta["id"].as_u64() != Some(grant.project)
        || !components
            .windows(2)
            .any(|p| p[0] == ".forgerust" && p[1] == "tmp")
    {
        return Err(rejected());
    }
    let binding = crate::cli::commands::agent_native::Binding {
        actor: grant.actor,
        project: grant.project,
        staged: grant.staged,
    };
    let selected = request.provider;
    match request.plan {
        Plan::Preflight { .. } => {
            let budget = crate::modules::agent::orchestrator::TurnBudget {
                timeout: Duration::from_secs(5),
                ..Default::default()
            };
            let mut runner =
                crate::cli::commands::agent_native::bind(pool.clone(), binding, budget)
                    .await
                    .map_err(|_| rejected())?;
            runner.close().await.map_err(|_| rejected())?;
            Ok(vec![
                "bound",
                "prepared",
                "session_closed",
                "pool_closed",
                "done",
            ])
        }
        Plan::Read { contract, prompt } => {
            let verdict = verify_execution(contract, async {
                let Ok(execution_pool) = MySqlPoolOptions::new()
                    .max_connections(3)
                    .connect_with((*pool.connect_options()).clone())
                    .await
                else {
                    return false;
                };
                crate::cli::commands::agent_native::execute_host_selected(
                    &prompt,
                    20,
                    binding,
                    execution_pool,
                    &grant.provider_sha,
                    selected.as_ref(),
                )
                .await
                .is_ok()
            })
            .await;
            if verdict != ReadVerdict::Pass {
                return Err(rejected());
            }
            Ok(vec![
                "bound",
                "end_turn",
                "session_closed",
                "pool_closed",
                "read_pass",
                "done",
            ])
        }
        Plan::Cancel {
            scenario: case,
            prompt,
        } => {
            let proof = std::sync::Arc::new(std::sync::Mutex::new(CancelProof::new(case)));
            let observed = proof.clone();
            let (ready, notified) = oneshot::channel();
            let ready = std::sync::Mutex::new(Some(ready));
            let monitor = std::sync::Arc::new(move |e: &crate::modules::agent::observer::Event| {
                if observed.lock().is_ok_and(|mut p| p.event(e)) {
                    if let Ok(mut tx) = ready.lock() {
                        if let Some(tx) = tx.take() {
                            let _ = tx.send(());
                        }
                    }
                }
            });
            let execution = crate::cli::commands::agent_native::execute_host_selected(
                &prompt,
                15,
                binding,
                pool.clone(),
                &grant.provider_sha,
                selected.as_ref(),
            );
            #[cfg(test)]
            let execution = crate::modules::mcp::native_operation::TEST_HOLD_ON_CANCEL
                .scope(case == CancelCase::Rpc, execution);
            let running = crate::modules::agent::observer::monitor(execution, monitor);
            let notifying = async {
                notified.await.map_err(|_| rejected())?;
                send(
                    socket,
                    &Ready {
                        version: 1,
                        run: grant.run,
                        session: grant.session,
                        case,
                    },
                )
                .await
            };
            let ((execution, complete), notified) = tokio::join!(running, notifying);
            notified?;
            if !complete || execution.is_ok() || !proof.lock().is_ok_and(|p| p.confirmed()) {
                return Err(rejected());
            }
            Ok(vec![
                "bound",
                if case == CancelCase::Sse {
                    "cancel_sse"
                } else {
                    "cancel_rpc"
                },
                "session_closed",
                "pool_closed",
                "cancel_confirmed",
                "done",
            ])
        }
        Plan::Staged { contract, prompt } => {
            if !staged_evidence::verify(contract, files, async {
                let Ok(execution_pool) = MySqlPoolOptions::new()
                    .max_connections(3)
                    .connect_with((*pool.connect_options()).clone())
                    .await
                else {
                    return false;
                };
                crate::cli::commands::agent_native::execute_host_selected(
                    &prompt,
                    20,
                    binding,
                    execution_pool,
                    &grant.provider_sha,
                    selected.as_ref(),
                )
                .await
                .is_ok()
            })
            .await
            {
                return Err(rejected());
            }
            Ok(vec![
                "bound",
                "staged_readback",
                "entry_present",
                "end_turn",
                "session_closed",
                "pool_closed",
                "entry_absent",
                "done",
            ])
        }
    }
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;
