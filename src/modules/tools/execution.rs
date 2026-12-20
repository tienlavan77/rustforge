//! Allowlisted Cargo/Git/Node/npm execution tools bound to a ForgeRust project root.
//! Tool thực thi Cargo/Git/Node/npm allowlist, gắn với root project ForgeRust.

use crate::modules::files::service::FileService;
use serde_json::{Value, json};
use sqlx::MySqlPool;
use std::time::Duration;
use tokio::process::Command;

/// Run one validated project execution action and return bounded execution evidence.
/// Chạy action thực thi project đã kiểm tra và trả bằng chứng bounded.
pub async fn run(
    pool: &MySqlPool,
    files: &FileService,
    project_id: u64,
    tool: &str,
    args: &Value,
) -> Result<Value, &'static str> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .ok_or("action_required")?;
    let _configured_root: String =
        sqlx::query_scalar("SELECT root_path FROM projects WHERE id=? AND is_active=1")
            .bind(project_id)
            .fetch_optional(pool)
            .await
            .map_err(|_| "project_unavailable")?
            .ok_or("project_unavailable")?;
    let mut root = files
        .execution_root(project_id)
        .await
        .map_err(|_| "project_root_unavailable")?;
    let (program, argv) = if matches!(tool, "node" | "npm") {
        let argv = super::node_execution::argv(tool, args)?;
        root = super::node_execution::context(files, project_id, tool, args).await?;
        (tool, argv)
    } else {
        command_argv(tool, args)?
    };
    if tool == "git" {
        let top = Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(&root)
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|_| "repository_unavailable")?;
        let top = String::from_utf8_lossy(&top.stdout).trim().to_owned();
        if !top.is_empty() && std::path::Path::new(&top) != root {
            return Err("repository_project_mismatch");
        }
        if top.is_empty() {
            return Err("repository_unavailable");
        }
    }

    let started = std::time::Instant::now();
    let mut head_sha256 = None;
    if tool == "git" && !matches!(action, "commit" | "push") {
        let head = Command::new("git")
            .args(["rev-parse", "--verify", "HEAD"])
            .current_dir(&root)
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|_| "head_unavailable")?;
        if head.status.success() {
            head_sha256 = Some(String::from_utf8_lossy(&head.stdout).trim().to_owned());
        }
    }
    if tool == "git" && matches!(action, "commit" | "push") {
        let expected = args["expected_head"]
            .as_str()
            .ok_or("expected_head_required")?;
        if expected.len() != 40 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid_expected_head");
        }
        let head = Command::new("git")
            .args(["rev-parse", "--verify", "HEAD"])
            .current_dir(&root)
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|_| "head_unavailable")?;
        if !head.status.success() || String::from_utf8_lossy(&head.stdout).trim() != expected {
            return Err("head_changed");
        }
    }
    let timeout = if matches!(tool, "node" | "npm")
        || tool == "cargo" && action == "test" && args["target"] == "all-targets"
    {
        Duration::from_secs(1800)
    } else {
        Duration::from_secs(295)
    };
    let mut result = execute(program, &argv, &root, timeout).await?;
    result["tool"] = json!(tool);
    result["action"] = json!(action);
    result["project_id"] = json!(project_id);
    result["cwd"] = json!(if matches!(tool, "node" | "npm") {
        super::node_execution::cwd(args)?
    } else {
        "."
    });
    result["head"] = json!(head_sha256);
    result["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
    Ok(result)
}

/// Kill the dedicated process group when an execution future is cancelled or completes.
/// Kill process group riêng khi future thực thi bị hủy hoặc hoàn tất.
#[cfg(unix)]
struct ProcessGroup(i32);
#[cfg(unix)]
impl Drop for ProcessGroup {
    /// Terminate remaining descendants without running asynchronous work in Drop.
    /// Dừng descendant còn lại, không chạy tác vụ async trong Drop.
    fn drop(&mut self) {
        // SAFETY: the positive PID was obtained from our child after process_group(0).
        // PID dương lấy từ child do chúng ta tạo trong group riêng.
        unsafe {
            libc::kill(-self.0, libc::SIGKILL);
        }
    }
}

/// Run an internal validated command with bounded pipes and process-group cancellation.
/// Chạy command nội bộ đã kiểm tra, pipe bounded và hủy toàn bộ process group.
async fn execute(
    program: &str,
    argv: &[String],
    root: &std::path::Path,
    timeout: Duration,
) -> Result<Value, &'static str> {
    #[cfg(not(unix))]
    {
        let _ = (program, argv, root, timeout);
        return Err("process_tree_cleanup_unsupported");
    }
    #[cfg(unix)]
    {
        let mut command = Command::new(program);
        command
            .args(argv)
            .current_dir(root)
            .kill_on_drop(true)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let allowed = [
            "PATH",
            "HOME",
            "CARGO_HOME",
            "RUSTUP_HOME",
            "RUSTUP_TOOLCHAIN",
            "SSH_AUTH_SOCK",
        ];
        let env: Vec<_> = allowed
            .iter()
            .filter_map(|key| std::env::var_os(key).map(|value| (*key, value)))
            .collect();
        command
            .env_clear()
            .envs(env)
            .env("CARGO_TERM_COLOR", "never")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_PAGER", "cat")
            .env("NO_COLOR", "1");
        command.process_group(0);
        let mut child = command.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "executable_not_found"
            } else {
                "execution_spawn_failed"
            }
        })?;
        let group = ProcessGroup(child.id().ok_or("execution_pid_unavailable")? as i32);
        let stdout = child.stdout.take().ok_or("stdout_unavailable")?;
        let stderr = child.stderr.take().ok_or("stderr_unavailable")?;
        let output = async {
            let (status, stdout, stderr) =
                tokio::join!(child.wait(), capture(stdout), capture(stderr));
            Ok::<_, &'static str>((
                status.map_err(|_| "execution_wait_failed")?,
                stdout?,
                stderr?,
            ))
        };
        let display = std::iter::once(program.to_owned())
            .chain(argv.iter().map(|v| {
                if v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_/.:=".contains(c))
                {
                    v.clone()
                } else {
                    format!("{v:?}")
                }
            }))
            .collect::<Vec<_>>()
            .join(" ");
        tokio::pin!(output);
        let result = tokio::time::timeout(timeout, &mut output).await;
        drop(group);
        let (status, stdout, stderr) = match result {
            Ok(value) => value?,
            Err(_) => {
                let cleanup = tokio::time::timeout(Duration::from_secs(5), &mut output).await;
                let (stdout, stderr, truncated, reaped) = match cleanup {
                    Ok(Ok((_, stdout, stderr))) => (stdout.0, stderr.0, stdout.1 || stderr.1, true),
                    _ => (String::new(), String::new(), false, false),
                };
                return Ok(
                    json!({"status":"timeout","isError":true,"display_command":display,"argv":argv,"exit_code":null,"stdout":stdout,"stderr":stderr,"output_truncated":truncated,"cleanup":if reaped {"group_signalled_child_reaped"} else {"unconfirmed"}}),
                );
            }
        };
        Ok(
            json!({"status":if status.success(){"passed"}else{"failed"},"isError":!status.success(),"display_command":display,"argv":argv,"exit_code":status.code(),"stdout":stdout.0,"stderr":stderr.0,"output_truncated":stdout.1||stderr.1,"cleanup":"group_signalled_child_reaped"}),
        )
    }
}

/// Compile validated action parameters into exact argv, rejecting unrelated fields.
/// Biên dịch tham số action thành argv chính xác, từ chối field không phù hợp.
fn command_argv<'a>(tool: &'a str, args: &Value) -> Result<(&'a str, Vec<String>), &'static str> {
    let action = args["action"].as_str().ok_or("action_required")?;
    let allowed: &[&str] = match (tool, action) {
        ("cargo", "fmt") => &["action", "check", "all"],
        ("cargo", "check" | "build" | "clippy") => &["action", "target", "bin", "all_features"],
        ("cargo", "test") => &[
            "action",
            "target",
            "bin",
            "test",
            "filter",
            "test_threads",
            "nocapture",
        ],
        ("git", "status" | "branch") => &["action"],
        ("git", "diff") => &["action", "path"],
        ("git", "log") => &["action", "limit"],
        ("git", "show") => &["action", "revision"],
        ("git", "commit") => &["action", "message", "expected_head"],
        ("git", "push") => &["action", "remote", "branch", "expected_head"],
        _ => return Err("invalid_action"),
    };
    if args
        .as_object()
        .ok_or("arguments_required")?
        .keys()
        .any(|key| !allowed.contains(&key.as_str()))
    {
        return Err("unsupported_argument");
    }
    if args.get("bin").is_some() && args.get("target").is_some() && args["target"] != "bin" {
        return Err("conflicting_target");
    }
    if args["target"] == "bin" && args.get("bin").is_none() {
        return Err("bin_required");
    }
    let mut argv = Vec::new();
    let program = match tool {
        "cargo" => {
            argv.push(action.to_owned());
            match action {
                "fmt" => {
                    if args.get("all").and_then(Value::as_bool).unwrap_or(true) {
                        argv.push("--all".into());
                    }
                    if args.get("check").and_then(Value::as_bool).unwrap_or(false) {
                        argv.push("--check".into());
                    }
                }
                "check" | "build" | "clippy" => {
                    if let Some(bin) = args.get("bin").and_then(Value::as_str) {
                        argv.extend(["--bin".into(), validated_name(bin)?]);
                    } else if let Some(target) = args.get("target").and_then(Value::as_str) {
                        match target {
                            "lib" => argv.push("--lib".into()),
                            "bins" => argv.push("--bins".into()),
                            "all-targets" => argv.push("--all-targets".into()),
                            _ => return Err("invalid_target"),
                        }
                    }
                    if args["all_features"] == true {
                        argv.push("--all-features".into());
                    }
                }
                "test" => {
                    if let Some(test) = args.get("test").and_then(Value::as_str) {
                        argv.extend(["--test".into(), validated_name(test)?]);
                    }
                    if let Some(bin) = args["bin"].as_str() {
                        argv.extend(["--bin".into(), validated_name(bin)?]);
                    }
                    match args["target"].as_str() {
                        Some("lib") => argv.push("--lib".into()),
                        Some("bins") => argv.push("--bins".into()),
                        Some("all-targets") => argv.push("--all-targets".into()),
                        Some("bin") | None => {}
                        _ => return Err("invalid_target"),
                    }
                    if let Some(filter) = args["filter"].as_str() {
                        if filter.starts_with('-') || filter.len() > 256 {
                            return Err("invalid_filter");
                        }
                        argv.push(filter.into());
                    }
                    let threads = args
                        .get("test_threads")
                        .and_then(Value::as_u64)
                        .unwrap_or(1);
                    if !(1..=16).contains(&threads) {
                        return Err("invalid_test_threads");
                    }
                    argv.extend(["--".into(), format!("--test-threads={threads}")]);
                    if args
                        .get("nocapture")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                    {
                        argv.push("--nocapture".into());
                    }
                }

                _ => return Err("invalid_action; read src/modules/tools/tool-usage/cargo.md"),
            }
            "cargo"
        }
        "git" => {
            match action {
                "status" => argv.extend(["status".into(), "--short".into()]),
                "diff" => {
                    argv.push("diff".into());
                    if let Some(path) = args.get("path").and_then(Value::as_str) {
                        argv.extend(["--".into(), validated_path(path)?]);
                    }
                }
                "log" => {
                    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(5);
                    if !(1..=50).contains(&limit) {
                        return Err("invalid_limit");
                    }
                    argv.extend(["log".into(), format!("-{limit}"), "--oneline".into()]);
                }
                "branch" => argv.extend(["branch".into(), "--list".into()]),
                "show" => {
                    argv.extend(["show".into(), "--stat".into(), "--oneline".into()]);
                    let rev = args
                        .get("revision")
                        .and_then(Value::as_str)
                        .ok_or("revision_required")?;
                    argv.push(validated_revision(rev)?);
                }
                "commit" => {
                    let msg = args
                        .get("message")
                        .and_then(Value::as_str)
                        .ok_or("message_required")?;
                    if msg.trim().is_empty() || msg.len() > 200 || msg.chars().any(char::is_control)
                    {
                        return Err("message_required");
                    }
                    argv.extend([
                        "commit".into(),
                        "-m".into(),
                        msg.chars().take(200).collect(),
                    ]);
                }
                "push" => {
                    if args.get("remote").and_then(Value::as_str) != Some("origin") {
                        return Err("remote_not_allowlisted");
                    }
                    let branch = args
                        .get("branch")
                        .and_then(Value::as_str)
                        .ok_or("branch_required")?;
                    argv.extend(["push".into(), "origin".into(), validated_branch(branch)?]);
                }
                _ => return Err("invalid_action; read src/modules/tools/tool-usage/git.md"),
            }
            "git"
        }
        _ => return Err("unknown_execution_tool"),
    };
    Ok((program, argv))
}

/// Validate a simple executable/name token.
/// Kiểm tra token tên đơn giản.
fn validated_name(value: &str) -> Result<String, &'static str> {
    if value.is_empty()
        || value.starts_with('-')
        || value.len() > 128
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err("invalid_name; read usage guide");
    }
    Ok(value.into())
}
/// Validate a project-relative path.
/// Kiểm tra path tương đối project.
fn validated_path(value: &str) -> Result<String, &'static str> {
    if value.is_empty() || value.starts_with('/') || value.contains("..") {
        return Err("invalid_path; read usage guide");
    }
    Ok(value.into())
}
/// Validate a revision token.
/// Kiểm tra token revision.
fn validated_revision(value: &str) -> Result<String, &'static str> {
    validated_name(value)
}
/// Drain pipes while retaining at most 64 KiB per stream.
/// Đọc hết pipe nhưng chỉ giữ tối đa 64 KiB mỗi stream.
async fn capture(
    mut reader: impl tokio::io::AsyncRead + Unpin,
) -> Result<(String, bool), &'static str> {
    use tokio::io::AsyncReadExt;
    let mut saved = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = reader
            .read(&mut buffer)
            .await
            .map_err(|_| "output_read_failed")?;
        if n == 0 {
            break;
        }
        let kept = n.min((64 * 1024usize).saturating_sub(saved.len()));
        saved.extend_from_slice(&buffer[..kept]);
        truncated |= kept < n;
    }
    Ok((String::from_utf8_lossy(&saved).into_owned(), truncated))
}

/// Accept branch names with slashes while rejecting refspec and option injection.
/// Cho phép branch chứa slash, từ chối refspec và option injection.
fn validated_branch(value: &str) -> Result<String, &'static str> {
    if value.is_empty()
        || value.starts_with('-')
        || value.len() > 128
        || value.contains("..")
        || value.contains("//")
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-/.".contains(c))
    {
        return Err("invalid_branch");
    }
    Ok(value.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Preserve exact Cargo flags and reject unsupported parameter injection.
    /// Giữ flag Cargo chính xác và từ chối parameter injection.
    #[test]
    fn exact_argv_and_invalid_arguments() {
        assert_eq!(
            command_argv("cargo", &json!({"action":"fmt","check":true}))
                .unwrap()
                .1,
            ["fmt", "--all", "--check"]
        );
        assert_eq!(
            command_argv("cargo", &json!({"action":"check","bin":"forgerust"}))
                .unwrap()
                .1,
            ["check", "--bin", "forgerust"]
        );
        assert!(command_argv("cargo", &json!({"action":"check","command":"rm"})).is_err());
        assert!(command_argv("cargo", &json!({"action":"check","bin":"--help"})).is_err());
        assert!(
            command_argv(
                "git",
                &json!({"action":"push","remote":"origin","branch":"--all"})
            )
            .is_err()
        );
    }
    /// Verify actual Node success/failure and retain output when terminating a timed-out process.
    /// Xác minh Node thật pass/fail và giữ output khi dừng process quá hạn.
    #[cfg(unix)]
    #[tokio::test]
    async fn node_execution_results_and_timeout() {
        let root = std::env::current_dir().unwrap();
        let passed = execute(
            "node",
            &["-e".into(), "console.log('fixture pass')".into()],
            &root,
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(passed["status"], "passed");
        assert_eq!(passed["exit_code"], 0);
        let failed = execute(
            "node",
            &[
                "-e".into(),
                "console.error('fixture fail');process.exit(3)".into(),
            ],
            &root,
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(failed["exit_code"], 3);
        assert_eq!(failed["isError"], true);
        let timeout = execute(
            "node",
            &[
                "-e".into(),
                "console.log('before timeout');setInterval(()=>{},1000)".into(),
            ],
            &root,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert_eq!(timeout["status"], "timeout");
        assert!(
            timeout["stdout"]
                .as_str()
                .unwrap()
                .contains("before timeout")
        );
        assert_eq!(timeout["cleanup"], "group_signalled_child_reaped");
    }

    /// Timeout and outer-future abort must stop the real runner's child and grandchild.
    /// Timeout và abort future ngoài phải dừng child/grandchild của runner thực.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn process_group_kills_descendant() {
        use tokio::io::AsyncReadExt;
        for abort in [false, true] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let script = format!(
                "const c=require('node:child_process').spawn(process.execPath,['-e','setInterval(()=>{{}},1000)'],{{stdio:'ignore'}});const s=require('node:net').connect({port},'127.0.0.1',()=>s.end(JSON.stringify([process.pid,c.pid])));setInterval(()=>{{}},1000)"
            );
            let root = std::env::current_dir().unwrap();
            let task = tokio::spawn(async move {
                execute(
                    "node",
                    &["-e".into(), script],
                    &root,
                    Duration::from_secs(2),
                )
                .await
            });
            let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut bytes = Vec::new();
            tokio::time::timeout(Duration::from_secs(5), socket.read_to_end(&mut bytes))
                .await
                .unwrap()
                .unwrap();
            let pids: Vec<i32> = serde_json::from_slice(&bytes).unwrap();
            if abort {
                task.abort();
                assert!(task.await.unwrap_err().is_cancelled());
            } else {
                assert_eq!(task.await.unwrap().unwrap()["status"], "timeout");
            }
            for pid in pids {
                let mut stopped = false;
                for _ in 0..100 {
                    // System process telemetry only; project fixture files still use FileService.
                    // Chỉ đọc telemetry process hệ thống; file fixture project vẫn qua FileService.
                    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"));
                    if stat
                        .as_ref()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                        || stat.is_ok_and(|v| {
                            v.split_once(") ")
                                .is_some_and(|(_, tail)| tail.starts_with('Z'))
                        })
                    {
                        stopped = true;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                assert!(stopped, "process {pid} must terminate on abort={abort}");
            }
        }
    }

    /// Retain bounded output while draining excess bytes from the process pipe.
    /// Giữ output bounded nhưng vẫn đọc hết byte thừa từ pipe process.
    #[tokio::test]
    async fn capture_drains_and_bounds_output() {
        let data = vec![b'x'; 100_000];
        let (text, truncated) = capture(data.as_slice()).await.unwrap();
        assert_eq!(text.len(), 65_536);
        assert!(truncated);
    }
}
