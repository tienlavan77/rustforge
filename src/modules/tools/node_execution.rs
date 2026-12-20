//! Validated Node/npm test actions and project-confined execution context.
//! Action test Node/npm đã kiểm tra và context thực thi giới hạn trong project.

use crate::modules::files::service::FileService;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

/// Validate typed arguments and construct argv without invoking a shell.
/// Kiểm tra tham số đúng kiểu và dựng argv không thông qua shell.
pub(super) fn argv(tool: &str, args: &Value) -> Result<Vec<String>, &'static str> {
    let object = args.as_object().ok_or("arguments_required")?;
    let action = args["action"].as_str().ok_or("action_required")?;
    let allowed: &[&str] = match (tool, action) {
        ("node", "test") => &["action", "cwd", "files", "name_pattern", "concurrency"],
        ("npm", "test") => &["action", "cwd", "args"],
        ("npm", "run") => &["action", "cwd", "script", "args"],
        _ => return Err("invalid_action"),
    };
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("unsupported_argument");
    }
    cwd(args)?;
    let mut result = Vec::new();
    if tool == "node" {
        result.push("--test".into());
        if let Some(pattern) = args.get("name_pattern") {
            let pattern = pattern.as_str().ok_or("invalid_name_pattern")?;
            if pattern.len() > 512 || pattern.chars().any(char::is_control) {
                return Err("invalid_name_pattern");
            }
            result.push(format!("--test-name-pattern={pattern}"));
        }
        if let Some(count) = args.get("concurrency") {
            let count = count
                .as_u64()
                .filter(|n| (1..=16).contains(n))
                .ok_or("invalid_concurrency")?;
            result.push(format!("--test-concurrency={count}"));
        }
        if let Some(files) = args.get("files") {
            let files = files
                .as_array()
                .filter(|v| v.len() <= 64)
                .ok_or("invalid_files")?;
            for file in files {
                let file = file.as_str().ok_or("invalid_files")?;
                relative(file)?;
                if file.starts_with('-') || file.contains(['*', '?', '[', ']']) {
                    return Err("invalid_test_file");
                }
                result.push(file.to_owned());
            }
        }
    } else {
        result.push(action.into());
        if action == "run" {
            let script = args["script"].as_str().ok_or("script_required")?;
            if script.len() > 128
                || !(script == "test" || script.starts_with("test:"))
                || !script
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b":_-./".contains(&c))
            {
                return Err("invalid_test_script");
            }
            result.push(script.into());
        }
        if let Some(arguments) = args.get("args") {
            let arguments = arguments
                .as_array()
                .filter(|v| v.len() <= 64)
                .ok_or("invalid_args")?;
            let mut total = 0;
            if !arguments.is_empty() {
                result.push("--".into());
            }
            for argument in arguments {
                let argument = argument.as_str().ok_or("invalid_args")?;
                total += argument.len();
                if argument.len() > 1024 || total > 16384 || argument.chars().any(char::is_control)
                {
                    return Err("invalid_args");
                }
                let (flag, value) = argument.split_once('=').unwrap_or((argument, "true"));
                if ["--watch", "--watchAll", "--watch-all", "-w"].contains(&flag)
                    && !["false", "0"].contains(&value)
                {
                    return Err("watch_not_supported");
                }
                result.push(argument.into());
            }
        }
    }
    Ok(result)
}

/// Validate a project-relative path without traversal or platform-specific escapes.
/// Kiểm tra path tương đối project, không traversal hoặc escape theo nền tảng.
fn relative(value: &str) -> Result<(), &'static str> {
    if value.is_empty()
        || value.len() > 512
        || value.contains(['\\', ':'])
        || value.chars().any(char::is_control)
        || Path::new(value).is_absolute()
        || Path::new(value)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("invalid_execution_path");
    }
    Ok(())
}

/// Return a validated relative working directory, defaulting to project root.
/// Trả cwd tương đối đã kiểm tra, mặc định root project.
pub(super) fn cwd(args: &Value) -> Result<&str, &'static str> {
    let value = match args.get("cwd") {
        Some(v) => v.as_str().ok_or("invalid_cwd")?,
        None => ".",
    };
    relative(value)?;
    Ok(value)
}

/// Resolve the actual directory/files and require a local npm package and test script.
/// Phân giải directory/file thực và yêu cầu package npm cùng script test ngay tại cwd.
pub(super) async fn context(
    files: &FileService,
    project: u64,
    tool: &str,
    args: &Value,
) -> Result<PathBuf, &'static str> {
    let cwd = cwd(args)?;
    let root = files
        .execution_path(project, cwd, true)
        .await
        .map_err(|_| "execution_cwd_unavailable")?;
    if tool == "node" {
        if let Some(selected) = args["files"].as_array() {
            for file in selected {
                let path = format!("{cwd}/{}", file.as_str().ok_or("invalid_files")?);
                files
                    .execution_path(project, &path, false)
                    .await
                    .map_err(|_| "test_file_unavailable")?;
            }
        }
    } else {
        let path = format!("{cwd}/package.json");
        let bytes = files
            .read_file_bounded(project, &path, 1024 * 1024)
            .await
            .map_err(|_| "package_json_unavailable")?;
        let package: Value = serde_json::from_slice(&bytes).map_err(|_| "package_json_invalid")?;
        let script = if args["action"] == "test" {
            "test"
        } else {
            args["script"].as_str().ok_or("script_required")?
        };
        if !package["scripts"][script]
            .as_str()
            .is_some_and(|v| !v.trim().is_empty())
        {
            return Err("test_script_missing");
        }
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Preserve exact framework arguments and reject invalid types/options before spawning.
    /// Giữ nguyên argument framework và từ chối kiểu/option sai trước spawn.
    #[test]
    fn exact_test_argv_and_rejections() {
        assert_eq!(argv("node", &json!({"action":"test","files":["tests/a.test.js"],"concurrency":2,"name_pattern":"two words"})).unwrap(), ["--test","--test-name-pattern=two words","--test-concurrency=2","tests/a.test.js"]);
        assert_eq!(
            argv(
                "npm",
                &json!({"action":"run","script":"test:unit","args":["--filter","two words"]})
            )
            .unwrap(),
            ["run", "test:unit", "--", "--filter", "two words"]
        );
        for (tool, input) in [
            ("node", json!({"action":"test","concurrency":"2"})),
            ("node", json!({"action":"test","files":["../a.js"]})),
            ("node", json!({"action":"test","files":["--help"]})),
            ("node", json!({"action":"test","cwd":"/tmp"})),
            ("npm", json!({"action":"run","script":"install"})),
            ("npm", json!({"action":"test","args":["--watch=true"]})),
            ("npm", json!({"action":"test","args":null})),
            ("npm", json!({"action":"test","command":"echo bad"})),
        ] {
            assert!(argv(tool, &input).is_err(), "{tool}: {input}");
        }
    }
}
