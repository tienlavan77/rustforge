//! Signed release distribution and local setup; no HTTP administration routes.
//! Phân phối release có chữ ký và setup cục bộ; không thêm route quản trị HTTP.
mod manager;
mod manifest;
mod release;
mod setup;
pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(crate) use manager::{rollback, update};
pub(crate) use release::release;
pub(crate) use setup::execute as setup;

/// Pin the repository for production release discovery and downloads.
/// Ghim repository dùng tìm và tải release production.
pub(crate) const REPOSITORY: &str = "tienlavan77/rustforge";
/// Trust anchor embedded by the release build; missing configuration fails closed.
/// Trust anchor nhúng khi build release; thiếu cấu hình thì từ chối.
pub(crate) const PUBLIC_KEY: &str = match option_env!("FORGERUST_RELEASE_PUBLIC_KEY") {
    Some(key) => key,
    None => "",
};

#[cfg(test)]
mod tests {
    use crate::cli::command::{Cli, CliCommand};
    use clap::Parser;
    /// Parse the installer/release/update/rollback contracts without executing mutations.
    /// Parse contract installer/release/update/rollback mà không chạy mutation.
    #[test]
    fn distribution_cli_contract() {
        assert!(matches!(
            Cli::try_parse_from(["forgerust", "setup", "--no-start"])
                .unwrap()
                .command,
            Some(CliCommand::Setup { no_start: true })
        ));
        assert!(matches!(
            Cli::try_parse_from(["forgerust", "update", "--check"])
                .unwrap()
                .command,
            Some(CliCommand::Update { check: true, .. })
        ));
        for args in [
            vec!["forgerust", "release", "1.0.0", "--dry-run"],
            vec![
                "forgerust",
                "--project-root",
                "/tmp/project",
                "rollback",
                "--version",
                "1.0.0",
            ],
            vec!["forgerust", "update", "--version", "1.1.0"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
    }
}
