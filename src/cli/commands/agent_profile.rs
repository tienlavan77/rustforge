//! Operator CLI for agent profile CRUD backed by the control-plane database.
//! CLI operator CRUD profile agent dùng database control-plane.

use crate::{
    cli::command::AgentProfileCommand,
    config::ControlPlaneSettings,
    infrastructure::database::{migration::verify_migrations, pool::create_pool},
    modules::agent_profiles::{AgentProfileService, CreateAgentProfile, UpdateAgentProfile},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Execute one agent profile CRUD command and print only redacted output.
/// Thực thi một lệnh CRUD profile và chỉ in output đã lọc secret.
pub async fn execute(command: AgentProfileCommand) -> Result<()> {
    let settings = ControlPlaneSettings::load()?;
    let pool = create_pool(&settings.database).await?;
    verify_migrations(&pool).await?;
    let service = AgentProfileService::new(pool.clone());
    let command = prompt_missing_fields(command)?;
    let result = execute_command(&service, command).await;
    pool.close().await;
    result
}

/// Prompt for missing create/update fields when the CLI is attached to a terminal.
/// Hỏi các trường còn thiếu khi CLI đang chạy trong terminal tương tác.
fn prompt_missing_fields(command: AgentProfileCommand) -> Result<AgentProfileCommand> {
    match command {
        AgentProfileCommand::Create {
            name,
            provider,
            gateway,
            model,
            secret_ref,
            effort,
            enabled,
        } => Ok(AgentProfileCommand::Create {
            name: Some(prompt_value("Name", name)?),
            provider: Some(prompt_value("Provider (anthropic/openai)", provider)?),
            gateway: Some(prompt_value("Gateway/base URL", gateway)?),
            model: Some(prompt_value("Model", model)?),
            secret_ref: Some(prompt_secret(secret_ref)?),
            effort: prompt_optional("Effort", effort)?,
            enabled: if enabled {
                true
            } else {
                prompt_bool("Enabled", false)?
            },
        }),
        AgentProfileCommand::Update {
            id,
            version,
            name,
            provider,
            gateway,
            model,
            secret_ref,
            effort,
            enabled,
        } => Ok(AgentProfileCommand::Update {
            id,
            version,
            name: Some(prompt_value("Name", name)?),
            provider: Some(prompt_value("Provider (anthropic/openai)", provider)?),
            gateway: Some(prompt_value("Gateway/base URL", gateway)?),
            model: Some(prompt_value("Model", model)?),
            secret_ref: Some(prompt_secret(secret_ref)?),
            effort: prompt_optional("Effort", effort)?,
            enabled,
        }),
        other => Ok(other),
    }
}

/// Read a required CLI field, preserving a provided option when present.
/// Đọc trường bắt buộc và giữ nguyên option nếu caller đã truyền.
fn prompt_value(label: &str, current: Option<String>) -> Result<String> {
    if let Some(value) = current.filter(|value| !value.trim().is_empty()) {
        return Ok(value);
    }
    prompt_line(&format!("{label}: "))
}

/// Read an optional CLI field, returning None for an empty terminal line.
/// Đọc trường tùy chọn, trả None khi dòng terminal rỗng.
fn prompt_optional(label: &str, current: Option<String>) -> Result<Option<String>> {
    if current.is_some() {
        return Ok(current);
    }
    let value = prompt_line(&format!("{label} (optional): "))?;
    Ok((!value.is_empty()).then_some(value))
}

/// Read an API key without echoing it, then persist it in the profile secret field.
/// Đọc API key không echo, rồi lưu vào trường secret của profile.
fn prompt_secret(current: Option<String>) -> Result<String> {
    if let Some(value) = current.filter(|value| !value.trim().is_empty()) {
        return Ok(value);
    }
    use crossterm::{
        event::{Event, KeyCode, KeyEventKind, read},
        terminal::{disable_raw_mode, enable_raw_mode},
    };
    use std::io::{self, Write};

    print!("API key: ");
    io::stdout().flush()?;
    if enable_raw_mode().is_err() {
        return Ok(rpassword::prompt_password("API key (hidden): ")?);
    }
    let result = (|| -> Result<String> {
        let mut secret = String::new();
        loop {
            match read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Enter => {
                        println!();
                        break;
                    }
                    KeyCode::Backspace => {
                        if secret.pop().is_some() {
                            print!("\u{8} \u{8}");
                            io::stdout().flush()?;
                        }
                    }
                    KeyCode::Char(ch) => {
                        secret.push(ch);
                        print!("*");
                        io::stdout().flush()?;
                    }
                    _ => {}
                },
                Event::Paste(value) => {
                    secret.push_str(&value);
                    print!("{}", "*".repeat(value.chars().count()));
                    io::stdout().flush()?;
                }
                _ => {}
            }
        }
        Ok(secret)
    })();
    let _ = disable_raw_mode();
    result
}

/// Read a boolean field with a safe default.
/// Đọc trường boolean với giá trị mặc định an toàn.
fn prompt_bool(label: &str, default: bool) -> Result<bool> {
    let value = prompt_line(&format!("{label} [y/N]: "))?;
    Ok(
        matches!(value.to_ascii_lowercase().as_str(), "y" | "yes" | "true")
            || (value.is_empty() && default),
    )
}

/// Print one prompt and read one line without echoing secret contents.
/// In prompt và đọc một dòng, không echo nội dung secret.
fn prompt_line(prompt: &str) -> Result<String> {
    use std::io::{self, Write};
    print!("{prompt}");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim().to_owned())
}

/// Dispatch profile CRUD while preserving optimistic version and secret redaction.
/// Điều phối CRUD profile, giữ version lạc quan và lọc secret.
async fn execute_command(
    service: &AgentProfileService,
    command: AgentProfileCommand,
) -> Result<()> {
    match command {
        AgentProfileCommand::Create {
            name,
            provider,
            gateway,
            model,
            secret_ref,
            effort,
            enabled,
        } => {
            let item = service
                .create(&CreateAgentProfile {
                    name: name.ok_or("name is required")?,
                    provider: provider.ok_or("provider is required")?,
                    gateway: gateway.ok_or("gateway is required")?,
                    model: model.ok_or("model is required")?,
                    effort,
                    secret_ref: secret_ref.ok_or("secret-ref is required")?,
                    enabled: Some(enabled),
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&item)?);
        }
        AgentProfileCommand::List { page, limit } => {
            let (items, total, limit) = service.list(page, limit).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"items":items,"page":page.max(1),"limit":limit,"total":total})
                )?
            );
        }
        AgentProfileCommand::Get { id } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&service.find(id).await?)?
            );
        }
        AgentProfileCommand::Update {
            id,
            version,
            name,
            provider,
            gateway,
            model,
            secret_ref,
            effort,
            enabled,
        } => {
            let item = service
                .update(
                    id,
                    &UpdateAgentProfile {
                        name: name.ok_or("name is required")?,
                        provider: provider.ok_or("provider is required")?,
                        gateway: gateway.ok_or("gateway is required")?,
                        model: model.ok_or("model is required")?,
                        effort,
                        secret_ref: secret_ref.ok_or("secret-ref is required")?,
                        enabled,
                        version,
                    },
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&item)?);
        }
        AgentProfileCommand::Delete { id } => {
            service.delete(id).await?;
            println!("{{\"deleted\":true,\"id\":{id}}}");
        }
    }
    Ok(())
}
