use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

use crate::{
    cli::command::ProjectCommand,
    config::Settings,
    infrastructure::database::pool::create_pool,
    modules::projects::{
        model::CreateProjectInput,
        service::{METADATA_PATH, create_project, validate_root_path},
    },
};

/// Execute the project CLI command.
/// Thực thi command quản lý project từ CLI.
pub async fn execute(command: ProjectCommand) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = read_input(command)?;
    // Check the filesystem before loading database settings so path errors are
    // reported even when DATABASE_URL is missing or invalid.
    input.root_path = validate_root_path(&input.root_path)?;
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database)
        .await
        .map_err(|_| io::Error::other("Could not connect to the project database"))?;
    let result = create_project(&pool, input).await;
    pool.close().await;
    let project = result?;

    println!("Project created successfully.");
    println!("ID: {}", project.id);
    println!("Name: {}", project.name);
    println!("Slug: {}", project.slug);
    println!("Root: {}", project.root_path);
    println!(
        "Metadata: {}",
        Path::new(&project.root_path).join(METADATA_PATH).display()
    );
    Ok(())
}

/// Collect project metadata from command options or interactive prompts.
/// Thu thập metadata project từ option hoặc prompt tương tác.
fn read_input(command: ProjectCommand) -> io::Result<CreateProjectInput> {
    let ProjectCommand::Create {
        name,
        slug,
        root_path,
        git_repository_url,
        description,
        language,
    } = command;
    let mut stdin = io::stdin().lock();
    let mut stderr = io::stderr().lock();
    let mut prompt =
        |value, label, required| read_field(value, label, required, &mut stdin, &mut stderr);
    let name = prompt(name, "Project name", true)?;
    let slug = prompt(slug, "Slug (optional; blank to generate)", false)?;
    let root_path = match root_path {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        Some(_) | None => std::env::current_dir()?,
    };
    let git_repository_url = prompt(git_repository_url, "Git repository URL (optional)", false)?;
    let description = prompt(description, "Description (optional)", false)?;
    let language = prompt(language, "Language (optional)", false)?;
    Ok(CreateProjectInput {
        name,
        root_path,
        slug: Some(slug),
        git_repository_url: Some(git_repository_url),
        description: Some(description),
        language: Some(language),
    })
}

/// Read one required or optional value from an option or standard input.
/// Đọc một giá trị bắt buộc hoặc tùy chọn từ option hay stdin.
fn read_field(
    value: Option<String>,
    label: &str,
    required: bool,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> io::Result<String> {
    let value = match value {
        Some(value) => value,
        None => {
            write!(output, "{label}: ")?;
            output.flush()?;
            let mut value = String::new();
            input.read_line(&mut value)?;
            value.trim_end_matches(['\n', '\r']).to_owned()
        }
    };
    if required && value.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} is required"),
        ));
    }
    Ok(value)
}
