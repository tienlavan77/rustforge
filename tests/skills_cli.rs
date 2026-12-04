//! CLI parser coverage for explicit skill scope and dry-run contracts.
//! Kiểm thử parser CLI cho scope skill rõ ràng và contract dry-run.

use clap::Parser;
use forgerust::cli::command::{Cli, CliCommand, SkillsCommand};

/// Parse a project-scoped skill add command with a content file.
/// Parse command thêm skill project với content file.
#[test]
fn parses_skill_add_project_command() {
    let cli = Cli::try_parse_from([
        "forgerust",
        "skills",
        "add",
        "--project-id",
        "42",
        "--slug",
        "rust",
        "--name",
        "Rust",
        "--description",
        "Rules",
        "--content-file",
        "SKILL.md",
        "--json",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Some(CliCommand::Skills {
            command: SkillsCommand::Add {
                project_id: Some(42),
                ..
            }
        })
    ));
}

/// Reject simultaneous global and project scope flags.
/// Từ chối truyền đồng thời scope global và project.
#[test]
fn rejects_conflicting_skill_scopes() {
    assert!(
        Cli::try_parse_from([
            "forgerust",
            "skills",
            "add",
            "--scope",
            "global",
            "--project-id",
            "42",
            "--slug",
            "rust",
            "--name",
            "Rust",
            "--description",
            "Rules",
        ])
        .is_err()
    );
}

/// Parse a bounded project skill search command with deterministic filters.
/// Parse command search skill project với filter bounded deterministic.
#[test]
fn parses_skill_search_command() {
    let cli = Cli::try_parse_from([
        "forgerust",
        "skills",
        "search",
        "--project-id",
        "42",
        "--query",
        "worker",
        "--language",
        "rust",
        "--task",
        "code",
        "--limit",
        "5",
        "--json",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Some(CliCommand::Skills {
            command: SkillsCommand::Search {
                project_id: Some(42),
                limit: 5,
                ..
            }
        })
    ));
}

/// Parse global scan confirmation flags used by automation.
/// Parse flag xác nhận global scan dùng cho automation.
#[test]
fn parses_global_scan_yes_flag() {
    let cli = Cli::try_parse_from([
        "forgerust",
        "skills",
        "scan",
        "--scope",
        "global",
        "--root",
        "/tmp/skills",
        "--yes",
        "--json",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Some(CliCommand::Skills {
            command: SkillsCommand::Scan {
                yes: true,
                json: true,
                ..
            }
        })
    ));
}
