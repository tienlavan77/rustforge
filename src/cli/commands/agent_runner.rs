//! Linux namespace ACP runner and bounded host-side gateway/MCP broker ownership.
//! Runner ACP Linux namespace và ownership broker gateway/MCP bounded phía host.

use crate::modules::files::{agent_workspace::AgentWorkspace, service::FileService};
use serde_json::json;
use std::{
    io,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

const BROKER: &str = include_str!("agent_broker.py");
const NAMESPACE: &str = include_str!("agent_namespace.py");

/// Redacted, expiring evidence for the exact namespace policy, not an environment marker.
/// Evidence có hạn, không chứa secret cho policy namespace chính xác, không phải env marker.
pub struct RunnerCapabilities {
    pub backend: &'static str,
    pub adapter_version: &'static str,
    pub filesystem_policy: &'static str,
    pub network_policy: &'static str,
    pub credential_policy: &'static str,
    pub process_policy: &'static str,
    created: Instant,
    expires: Instant,
}

impl RunnerCapabilities {
    /// Fail closed after expiry or if the evidence does not belong to the Codex namespace profile.
    /// Chặn khi hết hạn hoặc evidence không thuộc profile namespace Codex.
    pub fn verify(&self) -> io::Result<()> {
        if self.backend != "codex"
            || self.created > Instant::now()
            || Instant::now() >= self.expires
        {
            return Err(io::Error::other("runner_unavailable"));
        }
        Ok(())
    }
}

/// Own the broker and its private FileService directory for one immutable host-selected run.
/// Sở hữu broker và directory FileService private cho một run bất biến do host chọn.
pub struct AgentRunner {
    broker: Child,
    socket: PathBuf,
    workspace: Option<AgentWorkspace>,
    runtime: PathBuf,
    node: PathBuf,
    node_root: PathBuf,
    model: String,
    mcp_port: Option<u16>,
    capabilities: RunnerCapabilities,
}

impl AgentRunner {
    /// Select only an operator-approved provider from a bounded host profile through FileService.
    /// Chọn riêng provider operator đã duyệt từ host profile bounded qua FileService.
    pub async fn prepare_codex_from_profile(
        runtime: &Path,
        node: &Path,
        profile: &Path,
        mcp: Option<SocketAddr>,
        lifetime: Duration,
    ) -> io::Result<Self> {
        let (gateway, secret, model) = FileService::agent_gateway_profile(profile)?;
        Self::prepare_codex(runtime, node, &gateway, &secret, &model, mcp, lifetime).await
    }

    /// Validate host inputs, prove namespace availability and start a credential-holding broker.
    /// Kiểm tra input host, xác minh namespace hoạt động rồi mở broker giữ credential.
    /// Inputs come from a trusted embedding host, never ACP or tool arguments.
    /// Input đến từ host embedding tin cậy, không từ argument ACP hoặc tool.
    pub async fn prepare_codex(
        runtime: &Path,
        node: &Path,
        gateway: &str,
        secret: &str,
        model: &str,
        mcp: Option<SocketAddr>,
        lifetime: Duration,
    ) -> io::Result<Self> {
        if !cfg!(target_os = "linux") || lifetime.is_zero() || lifetime > Duration::from_secs(600) {
            return Err(io::Error::other("runner_unavailable"));
        }
        let origin =
            url::Url::parse(gateway).map_err(|_| io::Error::other("gateway_policy_invalid"))?;
        if origin.scheme() != "https"
            || origin.host_str().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !matches!(origin.path(), "" | "/" | "/v1" | "/v1/")
        {
            return Err(io::Error::other("gateway_policy_invalid"));
        }
        if secret.is_empty()
            || secret.len() > 8192
            || secret.chars().any(char::is_control)
            || model.is_empty()
            || model.len() > 128
            || model.chars().any(char::is_control)
        {
            return Err(io::Error::other("missing_auth_profile"));
        }
        if mcp.is_some_and(|address| {
            !address.ip().is_loopback() || !address.is_ipv4() || address.port() == 18080
        }) {
            return Err(io::Error::other("mcp_route_invalid"));
        }
        let runtime = FileService::agent_runtime_directory(runtime)?;
        let node = FileService::agent_runtime_executable(node)?;
        let node_root = node
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("runner_runtime_invalid"))?
            .to_path_buf();
        if node_root != Path::new("/usr") && node_root.parent() != Some(Path::new("/opt")) {
            return Err(io::Error::other("runner_runtime_invalid"));
        }
        let adapter = runtime.join("@agentclientprotocol/codex-acp/dist/index.js");
        let adapter_version = Self::version(
            &node,
            &[
                adapter
                    .to_str()
                    .ok_or_else(|| io::Error::other("runner_runtime_invalid"))?,
                "--version",
            ],
        )
        .await?;
        let codex_version = Self::version(
            &runtime.join("@openai/codex-linux-x64/vendor/x86_64-unknown-linux-musl/bin/codex"),
            &["--version"],
        )
        .await?;
        if adapter_version != "@agentclientprotocol/codex-acp 2.13.0"
            || codex_version != "codex-cli 0.172.0"
        {
            return Err(io::Error::other("unsupported_version"));
        }
        let mut probe = Self::namespace_base();
        probe.args(["/usr/bin/python3", "-c", "import os,socket; assert not os.path.exists('/home/tienlavan'); s=socket.socket(); assert s.connect_ex(('1.1.1.1',443)) != 0"]);
        let status = timeout(
            Duration::from_secs(10),
            probe
                .stderr(Stdio::null())
                .stdout(Stdio::null())
                .kill_on_drop(true)
                .status(),
        )
        .await
        .map_err(|_| io::Error::other("runner_unavailable"))??;
        if !status.success() {
            return Err(io::Error::other("runner_unavailable"));
        }
        let workspace = FileService::agent_workspace()?;
        let socket = workspace.path().join("b");
        let mut broker = Command::new("/usr/bin/python3");
        broker
            .args(["-I", "-u", "-c", BROKER])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut broker = broker
            .spawn()
            .map_err(|_| io::Error::other("broker_unavailable"))?;
        let config = json!({"socket":socket,"gateway":gateway,"key":secret,"mcp":mcp.map(|a|a.port()),"lifetime":lifetime.as_secs()});
        let mut input = broker
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("broker_unavailable"))?;
        input.write_all(config.to_string().as_bytes()).await?;
        input.write_all(b"\n").await?;
        drop(input);
        let mut output = BufReader::new(
            broker
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("broker_unavailable"))?,
        );
        let mut ready = String::new();
        timeout(Duration::from_secs(5), output.read_line(&mut ready))
            .await
            .map_err(|_| io::Error::other("broker_unavailable"))??;
        if ready != "ready\n" {
            return Err(io::Error::other("broker_unavailable"));
        }
        let created = Instant::now();
        Ok(Self {
            broker,
            socket,
            workspace: Some(workspace),
            runtime,
            node,
            node_root,
            model: model.into(),
            mcp_port: mcp.map(|a| a.port()),
            capabilities: RunnerCapabilities {
                backend: "codex",
                adapter_version: "2.13.0",
                filesystem_policy: "bwrap-private-root",
                network_policy: "unix-pinned-gateway-and-mcp",
                credential_policy: "host-broker-only",
                process_policy: "pid-namespace-init",
                created,
                expires: created + lifetime,
            },
        })
    }

    /// Return immutable evidence for this runner; no token or raw host mount path is exposed.
    /// Trả evidence bất biến của runner; không lộ token hoặc host mount path thô.
    pub fn capabilities(&self) -> &RunnerCapabilities {
        &self.capabilities
    }

    /// Construct the only namespace launcher used by the existing ACP transport.
    /// Tạo launcher namespace duy nhất dùng trong transport ACP hiện có.
    pub(crate) fn command(&self, bridge: Option<&Path>) -> io::Result<Command> {
        self.capabilities.verify()?;
        let mut command = Self::namespace_base();
        command
            .args(["--ro-bind"])
            .arg(&self.runtime)
            .arg("/runtime/node_modules")
            .arg("--ro-bind")
            .arg(&self.node_root)
            .arg(&self.node_root)
            .arg("--ro-bind")
            .arg(&self.socket)
            .arg("/run/forgerust-broker");
        if let Some(bridge) = bridge {
            let source = FileService::agent_runtime_executable(bridge)?;
            command.arg("--ro-bind").arg(source).arg(bridge);
        }
        command
            .arg("/usr/bin/python3")
            .args(["-I", "-u", "-c", NAMESPACE])
            .arg(json!({"node":self.node,"model":self.model,"mcp":self.mcp_port}).to_string());
        Ok(command)
    }

    /// Deny host mounts/network and create a PID namespace whose init kills detached descendants.
    /// Chặn mount/network host, tạo PID namespace có init thu hồi descendant đã tách session.
    fn namespace_base() -> Command {
        let mut command = Command::new("/usr/bin/bwrap");
        command.args([
            "--die-with-parent",
            "--unshare-all",
            "--new-session",
            "--ro-bind",
            "/usr",
            "/usr",
            "--ro-bind",
            "/lib",
            "/lib",
            "--ro-bind",
            "/lib64",
            "/lib64",
            "--symlink",
            "usr/bin",
            "/bin",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--dir",
            "/work",
            "--dir",
            "/home/agent",
            "--dir",
            "/home/agent/.codex",
            "--dir",
            "/run",
            "--chdir",
            "/work",
            "--clearenv",
            "--setenv",
            "PATH",
            "/usr/local/bin:/usr/bin:/bin",
            "--setenv",
            "HOME",
            "/home/agent",
            "--setenv",
            "CODEX_HOME",
            "/home/agent/.codex",
            "--setenv",
            "TMPDIR",
            "/tmp",
        ]);
        command
    }

    /// Read at most the known short version output under a deadline without inheriting secrets.
    /// Đọc output version ngắn đã biết trong deadline, không kế thừa secret.
    async fn version(executable: &Path, args: &[&str]) -> io::Result<String> {
        use tokio::io::AsyncReadExt;
        let mut child = Command::new(executable)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut bytes = Vec::new();
        let status = timeout(Duration::from_secs(10), async {
            child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("unsupported_version"))?
                .take(257)
                .read_to_end(&mut bytes)
                .await?;
            if bytes.len() > 256 {
                return Err(io::Error::other("unsupported_version"));
            }
            child.wait().await
        })
        .await;
        let success = matches!(status,Ok(Ok(ref exit)) if exit.success());
        if !success {
            let _ = child.start_kill();
            let _ = timeout(Duration::from_secs(2), child.wait()).await;
            return Err(io::Error::other("unsupported_version"));
        }
        String::from_utf8(bytes)
            .map(|v| v.trim().to_owned())
            .map_err(|_| io::Error::other("unsupported_version"))
    }

    /// Close the broker route, reap its leader and remove this run's socket directory.
    /// Đóng route broker, reap leader và xóa directory socket của run này.
    pub async fn close(mut self) -> io::Result<()> {
        self.broker.start_kill()?;
        timeout(Duration::from_secs(5), self.broker.wait())
            .await
            .map_err(|_| io::Error::other("broker_cleanup_timeout"))??;
        if let Some(workspace) = self.workspace.take() {
            workspace.close()?;
        }
        tracing::info!(target:"forgerust::agent",broker_closed=true,scratch_cleaned=true,"runner_cleanup");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enforce real namespace filesystem/network boundaries and reap a setsid descendant at init exit.
    /// Cưỡng chế boundary filesystem/network namespace thật và dọn descendant setsid khi init thoát.
    #[tokio::test]
    async fn agent_runner_namespace_boundaries_and_detached_cleanup() {
        let mut command = AgentRunner::namespace_base();
        let script = r#"
import os,pathlib,socket,subprocess,sys
assert not pathlib.Path('/home/tienlavan').exists()
assert not pathlib.Path('/home/data').exists()
assert not pathlib.Path('/etc').exists()
assert 'RUNNER_SENTINEL' not in os.environ
pathlib.Path('/work/ok').write_text('fixture')
try: pathlib.Path('/usr/outside').write_text('fixture'); raise AssertionError()
except OSError: pass
pathlib.Path('/work/link').symlink_to('/home/tienlavan/.codex/config.toml')
assert not pathlib.Path('/work/link').exists()
s=socket.socket()
assert s.connect_ex(('1.1.1.1',443)) != 0
p=subprocess.Popen([sys.executable,'-c','import os,time; os.setsid(); print("detached-ready",flush=True); time.sleep(60)'])
import time
time.sleep(.2)
print('namespace-pass',flush=True)
"#;
        command
            .args(["/usr/bin/python3", "-I", "-u", "-c", script])
            .env("RUNNER_SENTINEL", "private-test-marker")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let output = timeout(Duration::from_secs(10), command.output())
            .await
            .expect("namespace descendants must close stdout")
            .unwrap();
        assert!(
            output.status.success(),
            "namespace unavailable; do not claim isolation"
        );
        assert!(
            output
                .stdout
                .windows(b"namespace-pass".len())
                .any(|w| w == b"namespace-pass")
        );
        assert!(
            output
                .stdout
                .windows(b"detached-ready".len())
                .any(|w| w == b"detached-ready")
        );
        assert!(
            !output
                .stdout
                .windows(b"private-test-marker".len())
                .any(|w| w == b"private-test-marker")
        );
    }

    /// Account for namespace containment and pipe closure after every owned leader exit path.
    /// Kiểm kê containment namespace và đóng pipe sau mọi nhánh thoát leader sở hữu.
    #[tokio::test]
    async fn agent_runner_detached_exit_matrix() {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt};
        let script = r#"
import os,sys,subprocess
code = """import os,time,pathlib
os.setsid()
pathlib.Path('/work/descendant').write_text('fixture')
try: pathlib.Path('/usr/escape').write_text('fixture'); os._exit(31)
except OSError: pass
print('detached-ready',flush=True)
time.sleep(60)
"""
child=subprocess.Popen([sys.executable,'-I','-u','-c',code])
mode=sys.argv[1]
if mode=='success' or mode=='error':
    assert sys.stdin.buffer.read(1)==b'x'
    sys.exit(0 if mode=='success' else 17)
import time
time.sleep(60)
"#;
        for mode in ["success", "error", "timeout", "cancel", "caller-abort"] {
            let mut command = AgentRunner::namespace_base();
            command
                .args(["/usr/bin/python3", "-I", "-u", "-c", script, mode])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let mut child = command.spawn().unwrap();
            let mut stdout = BufReader::new(child.stdout.take().unwrap());
            let mut stderr = child.stderr.take().unwrap();
            let mut ready = String::new();
            timeout(Duration::from_secs(5), stdout.read_line(&mut ready))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                ready, "detached-ready\n",
                "{mode}: descendant must prove setsid and confinement"
            );
            if matches!(mode, "success" | "error") {
                child.stdin.take().unwrap().write_all(b"x").await.unwrap();
            }
            let status = match mode {
                "timeout" => {
                    assert!(
                        timeout(Duration::from_millis(100), child.wait())
                            .await
                            .is_err()
                    );
                    child.start_kill().unwrap();
                    Some(
                        timeout(Duration::from_secs(5), child.wait())
                            .await
                            .unwrap()
                            .unwrap(),
                    )
                }
                "cancel" => {
                    child.start_kill().unwrap();
                    Some(
                        timeout(Duration::from_secs(5), child.wait())
                            .await
                            .unwrap()
                            .unwrap(),
                    )
                }
                "caller-abort" => {
                    drop(child);
                    None
                }
                _ => Some(
                    timeout(Duration::from_secs(5), child.wait())
                        .await
                        .unwrap()
                        .unwrap(),
                ),
            };
            let mut tail = Vec::new();
            timeout(Duration::from_secs(5), stdout.read_to_end(&mut tail))
                .await
                .expect("detached descendant must not keep stdout alive")
                .unwrap();
            let mut diagnostic = Vec::new();
            timeout(Duration::from_secs(5), stderr.read_to_end(&mut diagnostic))
                .await
                .expect("detached descendant must not keep stderr alive")
                .unwrap();
            if mode == "success" {
                assert!(status.unwrap().success());
            }
            if mode == "error" {
                assert_eq!(status.unwrap().code(), Some(17));
            }
            // Closed inherited pipes prove containment of this fixture, not host-wide waitpid reap.
            // Pipe kế thừa đã đóng chứng minh containment fixture này, không phải reap waitpid toàn host.
            assert!(tail.is_empty());
        }
    }

    /// Exercise production HTTP admission without making a network request or exposing a credential.
    /// Kiểm tra admission HTTP production không gửi network request hoặc lộ credential.
    #[tokio::test]
    async fn agent_runner_broker_rejects_proxy_and_framing() {
        let script = format!(
            "{}\n{}",
            BROKER.split("if __name__").next().unwrap(),
            r#"
class Peer:
    # Supply only test bytes to the production parser.
    # Cấp riêng byte test cho parser production.
    def __init__(self, data): self.data=bytearray(data)
    # Return a bounded fragment just like a socket.
    # Trả fragment bounded như socket.
    def recv(self,n):
        part=bytes(self.data[:n]);del self.data[:n];return part
assert read_request(Peer(b'GET /v1/models HTTP/1.1\r\nHost: internal\r\n\r\n'))==('GET','/v1/models',b'')
for raw in [
 b'CONNECT external:443 HTTP/1.1\r\n\r\n',
 b'GET https://external/v1/models HTTP/1.1\r\n\r\n',
 b'GET //external HTTP/1.1\r\n\r\n',
 b'GET /v1/models?redirect=evil HTTP/1.1\r\n\r\n',
 b'POST /v1/responses HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 0\r\n\r\nx',
 b'POST /v1/responses HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n',
 b'POST /v1/responses HTTP/1.1\r\nContent-Length: 2097153\r\n\r\n',
 b'POST /v1/responses HTTP/1.1\r\nContent-Length: -1\r\n\r\n',
 b'GET /v1/models HTTP/1.1\r\nContent-Length: 1\r\n\r\nx',
 b'GET /v1/models HTTP/1.1\r\nExpect: 100-continue\r\n\r\n',
 b'GET /v1/models HTTP/1.1\r\nX: '+b'a'*32768+b'\r\n\r\n',
]:
    try:read_request(Peer(raw));raise AssertionError('request admitted')
    except ValueError:pass
print('broker-admission-pass')
"#
        );
        let result = Command::new("/usr/bin/python3")
            .args(["-I", "-c", &script])
            .env_clear()
            .stderr(Stdio::null())
            .output()
            .await
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"broker-admission-pass\n");
    }

    /// Prove the broker pins origins, replaces credentials, streams bytes and refuses redirects.
    /// Chứng minh broker cố định origin, thay credential, stream byte và từ chối redirect.
    #[tokio::test]
    async fn agent_runner_broker_pinned_credential_and_redirect_policy() {
        let script = format!(
            "{}\n{}",
            BROKER.split("if __name__").next().unwrap(),
            r#"
class Peer:
    # Capture only fixture response bytes.
    # Chỉ giữ byte response fixture.
    def __init__(self): self.data=bytearray(b'POST /v1/responses HTTP/1.1\r\nAuthorization: Bearer caller-secret\r\nContent-Length: 2\r\n\r\n{}');self.output=bytearray()
    # Emulate bounded socket reads.
    # Mô phỏng đọc socket bounded.
    def recv(self,n): r=bytes(self.data[:n]);del self.data[:n];return r
    # Capture transport output without logging it.
    # Giữ output transport không log.
    def sendall(self,b): self.output.extend(b)
class Response:
    status=200
    # Return only fixed allowed content type.
    # Trả riêng content type cố định được phép.
    def getheader(self,name,default=''): return 'text/event-stream'
    # Stream two fixed chunks then EOF.
    # Stream hai chunk cố định rồi EOF.
    def read1(self,n): return chunks.pop(0)
class Connection:
    # Observe the exact trusted origin.
    # Quan sát origin tin cậy chính xác.
    def __init__(self,host,port,**kwargs): assert (host,port)==('gateway.test',443);calls.append('connect')
    # Verify the caller cannot choose route or authorization.
    # Xác minh caller không chọn được route hoặc authorization.
    def request(self,method,path,body,headers):
        assert method=='POST' and path=='/v1/responses' and body==b'{}'
        assert headers['Authorization']=='Bearer fixture-host-key'
        assert 'caller-secret' not in str(headers)
    # Return the fake upstream response.
    # Trả response upstream giả.
    def getresponse(self): return Response()
    # Mark the host connection closed.
    # Đánh dấu connection host đã đóng.
    def close(self): calls.append('close')
http.client.HTTPSConnection=Connection
config={'gateway':'https://gateway.test/v1','key':'fixture-host-key'}
calls=[];chunks=[b'data: one\n\n',b'data: two\n\n',b'']
peer=Peer();gateway(peer,config,time.monotonic()+3)
assert b'data: one\n\n' in peer.output and b'data: two\n\n' in peer.output
assert b'fixture-host-key' not in peer.output
assert calls==['connect','close']
calls=[];Response.status=302;peer=Peer();gateway(peer,config,time.monotonic()+3)
assert peer.output.startswith(b'HTTP/1.1 502') and calls==['connect','close']
print('pinned-gateway-pass')
"#
        );
        let result = Command::new("/usr/bin/python3")
            .args(["-I", "-c", &script])
            .env_clear()
            .stderr(Stdio::null())
            .output()
            .await
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"pinned-gateway-pass\n");
    }

    /// Reject arbitrary origins and missing auth before runtime probing, namespace or broker spawn.
    /// Từ chối origin tùy ý và thiếu auth trước probe runtime, namespace hoặc spawn broker.
    #[tokio::test]
    async fn agent_runner_profile_validation() {
        for origin in [
            "http://example.test/v1",
            "https://user:secret@example.test/v1",
            "https://example.test/v1?redirect=x",
            "https://example.test/other",
            "file:///etc/passwd",
        ] {
            let result = AgentRunner::prepare_codex(
                Path::new("/missing"),
                Path::new("/missing"),
                origin,
                "sentinel",
                "model",
                None,
                Duration::from_secs(30),
            )
            .await;
            assert!(matches!(result,Err(ref e) if e.to_string()=="gateway_policy_invalid"));
        }
        let result = AgentRunner::prepare_codex(
            Path::new("/missing"),
            Path::new("/missing"),
            "https://example.test/v1",
            "",
            "model",
            None,
            Duration::from_secs(30),
        )
        .await;
        assert!(matches!(result,Err(ref e) if e.to_string()=="missing_auth_profile"));
    }
}

impl Drop for AgentRunner {
    /// Revoke routes on caller abort; normal awaited close supplies explicit reap evidence.
    /// Thu hồi route khi caller abort; close được await cung cấp evidence reap rõ ràng.
    fn drop(&mut self) {
        let _ = self.broker.start_kill();
    }
}
