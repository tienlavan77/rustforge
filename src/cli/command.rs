//! Command-line interface definitions for ForgeRust server and project tools.
//! Định nghĩa các command CLI cho server ForgeRust và công cụ quản lý project.

use clap::{Parser, Subcommand};

/// ForgeRust command-line interface.
#[derive(Debug, Parser)]
#[command(name = "forgerust", version, about = "ForgeRust application CLI")]
pub struct Cli {
    /// Select the installation project containing .env.
    /// Chọn dự án installation chứa .env.
    #[arg(long, global = true)]
    pub project_root: Option<std::path::PathBuf>,
    #[command(subcommand)]
    pub command: Option<CliCommand>,
}

/// Supported standalone CLI commands.
#[derive(Debug, Subcommand)]
pub enum CliCommand {
    /// Bootstrap database, project config and the first Admin before starting HTTP.
    /// Bootstrap database, cấu hình dự án và Admin đầu tiên trước khi mở HTTP.
    Setup {
        #[arg(long)]
        no_start: bool,
    },
    /// Commit release sources and push the branch/tag to publish through GitHub Actions.
    /// Commit source release và push branch/tag để phát hành qua GitHub Actions.
    Release {
        version: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Install a newer signed release and restart a running managed server.
    /// Cài release có chữ ký mới hơn và restart server được quản lý đang chạy.
    Update {
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        check: bool,
    },
    /// Restore a previous authenticated installed release.
    /// Khôi phục release đã cài trước đó có xác thực.
    Rollback {
        #[arg(long)]
        version: Option<String>,
    },
    #[command(hide = true)]
    DistributionSchema,
    #[command(hide = true)]
    DistributionLayout,
    #[command(hide = true)]
    DistributionVerifySchema,

    /// Open persistent chat or manage session metadata.
    /// Mở chat bền vững hoặc quản lý metadata session.
    Chat {
        #[arg(long, global = true)]
        project_id: Option<u64>,
        #[arg(long)]
        session_id: Option<String>,
        #[command(subcommand)]
        command: Option<ChatCommand>,
    },
    /// Log in interactively and emit exports for the calling shell.
    /// Đăng nhập tương tác và xuất biến cho shell gọi lệnh.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Enter the authenticated inherited native IPC endpoint; no caller-selected arguments.
    /// Vào endpoint IPC native kế thừa đã xác thực; không có argument caller tự chọn.
    #[command(hide = true)]
    NativeHostChild,

    /// Proxy only the parent-issued ACP MCP session over stdio.
    /// Chỉ proxy session MCP ACP do parent cấp qua stdio.
    #[command(hide = true)]
    AgentMcpBridge,
    /// Run one bounded ACP prompt through a fixed Codex or Claude adapter.
    /// Chạy một prompt ACP bounded qua adapter Codex hoặc Claude cố định.
    Agent {
        #[command(subcommand)]
        command: AgentCommand,
    },
    /// Run the local MCP stdio server for the trusted project context.
    /// Chạy MCP stdio server cục bộ với project context đáng tin cậy.
    #[command(
        long_about = "Run MCP over stdio. Without options, bind the registered current directory or use global skills only if it is unregistered. Invalid or ambiguous projects are rejected."
    )]
    McpServer {
        #[arg(
            long,
            conflicts_with = "project_id",
            help = "Bind the exact registered project root; an unregistered root is rejected"
        )]
        project_root: Option<String>,
        #[arg(
            long = "project-id",
            help = "Bind one registered project by ID, independent of the current directory"
        )]
        project_id: Option<u64>,
    },
    /// Manage the persistent MCP control plane from a trusted operator shell.
    /// Quản lý control plane MCP persistent từ shell operator tin cậy.
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
    /// Manage the skill catalog through shared ingest adapters.
    /// Quản lý skill catalog qua adapter ingest dùng chung.
    Skills {
        #[command(subcommand)]
        command: SkillsCommand,
    },
    /// Run an isolated worker for one project.
    /// Chạy worker được cô lập cho một project.
    Worker {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Manage projects.
    Project {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    /// Initialize Git metadata for a registered project.
    /// Khởi tạo metadata Git cho project đã đăng ký.
    Git {
        #[command(subcommand)]
        command: GitCommand,
    },
    /// Start, stop or restart the local HTTP server.
    /// Khởi động, dừng hoặc khởi động lại HTTP server cục bộ.
    Server {
        #[command(subcommand)]
        command: Option<ServerCommand>,
    },
    /// Start the local HTTP server and follow logs across restarts.
    /// Khởi động HTTP server cục bộ và xem log liên tục qua restart.
    Start,
    /// Restart the local ForgeRust HTTP server (alias for `server restart`).
    /// Khởi động lại HTTP server ForgeRust cục bộ (bí danh của `server restart`).
    Restart,
    /// Stop the local ForgeRust HTTP server (alias for `server stop`).
    /// Dừng HTTP server ForgeRust cục bộ (bí danh của `server stop`).
    Stop,

    /// Run pending database migrations.
    Migrate,

    /// Install a production executable; development builds are refused, including --force.
    /// Cài executable production; từ chối bản dev kể cả khi có --force.
    InstallBin {
        /// Replace an existing installation.
        #[arg(long)]
        force: bool,
    },

    /// Display application and database status.
    Status,

    /// Display application version.
    Version,
}

/// Local ForgeRust server lifecycle operations.
/// Các thao tác lifecycle server ForgeRust cục bộ.
#[derive(Debug, Subcommand)]
pub enum ServerCommand {
    #[command(hide = true)]
    Launch,
    Start,
    Restart,
    Stop,
    Status,
}

/// Persistent session management commands.
/// Lệnh quản lý session bền vững.
#[derive(Debug, Subcommand)]
pub enum ChatCommand {
    /// Manage project-scoped conversation sessions.
    /// Quản lý session hội thoại theo project.
    Session {
        #[command(subcommand)]
        command: ChatSessionCommand,
    },
}

/// Explicit create/list/open/close/reopen lifecycle.
/// Lifecycle create/list/open/close/reopen tường minh.
#[derive(Debug, Subcommand)]
pub enum ChatSessionCommand {
    Create {
        #[arg(long)]
        profile_id: u64,
        #[arg(long)]
        title: Option<String>,
    },
    List {
        #[arg(long, default_value_t = 1)]
        page: u64,
    },
    Open {
        #[arg(long)]
        session_id: String,
    },
    Close {
        #[arg(long)]
        session_id: String,
    },
    Reopen {
        #[arg(long)]
        session_id: String,
    },
}

/// Interactive authentication without persisting passwords or tokens.
/// Xác thực tương tác không lưu mật khẩu hoặc token.
#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Use eval "$(forgerust auth login --shell bash)" to load JWTs into this terminal.
    /// Dùng eval "$(forgerust auth login --shell bash)" để nạp JWT vào terminal này.
    Login {
        #[arg(long, value_parser = ["bash"])]
        shell: String,
        #[arg(long)]
        username: Option<String>,
    },
}

/// Explicit native or ACP agent operations without backend fallback.
/// Thao tác agent native hoặc ACP tường minh, không fallback backend.
#[derive(Debug, Subcommand)]
pub enum AgentCommand {
    /// Invoke a database-backed profile through the Admin HTTP route.
    /// Gọi profile trong database qua route HTTP dành cho Admin.
    Invoke {
        #[arg(long = "profile-id")]
        profile_id: u64,
        #[arg(long = "project-id")]
        project_id: u64,
        #[arg(long)]
        message: String,
        #[arg(long, default_value = "FORGERUST_ADMIN_TOKEN")]
        token_env: String,
    },
    /// Manage persistent agent profiles from a trusted operator shell.
    /// Quản lý profile agent bền vững từ shell operator tin cậy.
    Profile {
        #[command(subcommand)]
        command: AgentProfileCommand,
    },
    /// Preflight isolated native acceptance; live requires separate interactive exact-manifest approval.
    /// Preflight nghiệm thu native cô lập; live cần approval tương tác riêng đúng manifest.
    NativeAcceptance {
        #[arg(long)]
        binary_sha256: String,
        #[arg(long)]
        source_manifest_sha256: String,
        /// Absolute source inventory path, rehashed before every child spawn.
        /// Path inventory source tuyệt đối, hash lại trước từng lần spawn child.
        #[arg(long)]
        source_manifest: std::path::PathBuf,
        #[arg(long)]
        provider_config: std::path::PathBuf,
        #[arg(long)]
        max_cost_microusd: u64,
        #[arg(long)]
        provider_budget_reference: String,
        #[arg(long, default_value_t = false)]
        live: bool,
    },
    /// Stream one bounded turn and close its native session or ACP adapter.
    /// Stream một turn bounded rồi đóng session native hoặc adapter ACP.
    Run {
        #[arg(long, value_parser = ["codex", "claude", "native-anthropic"])]
        backend: String,
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value_t = 30)]
        timeout_secs: u64,
    },
}

/// CRUD commands for server-owned agent profiles.
/// Các lệnh CRUD cho profile agent thuộc server.
#[derive(Debug, Subcommand)]
pub enum AgentProfileCommand {
    /// Create one disabled-by-default agent profile.
    /// Tạo một profile agent mặc định bị vô hiệu hóa.
    Create {
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_parser = ["anthropic", "openai"])]
        provider: Option<String>,
        #[arg(long)]
        gateway: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long = "secret-ref", alias = "api-key")]
        secret_ref: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long, default_value_t = false)]
        enabled: bool,
    },
    /// List redacted agent profiles.
    /// Liệt kê profile agent đã lọc secret.
    List {
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
    },
    /// Show one redacted agent profile.
    /// Hiển thị một profile agent đã lọc secret.
    Get { id: u64 },
    /// Update one profile using its current optimistic version.
    /// Cập nhật profile bằng version lạc quan hiện tại.
    Update {
        #[arg(long)]
        id: u64,
        #[arg(long)]
        version: u64,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_parser = ["anthropic", "openai"])]
        provider: Option<String>,
        #[arg(long)]
        gateway: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long = "secret-ref", alias = "api-key")]
        secret_ref: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long)]
        enabled: bool,
    },
    /// Delete one profile by ID.
    /// Xóa một profile theo ID.
    Delete { id: u64 },
}

/// Persistent MCP administration commands shared with the HTTP control plane.
/// Các command quản trị MCP persistent dùng chung semantics với HTTP.
#[derive(Debug, Subcommand)]
pub enum McpCommand {
    /// Run the bounded local code-read daemon owning one authoritative cache.
    /// Chạy daemon code-read cục bộ bounded sở hữu một cache authoritative.
    Daemon {
        #[arg(long = "project-id")]
        project_id: u64,
        #[arg(long, default_value = ".forgerust/tmp/code-read.sock")]
        socket: String,
    },
    /// Send one bounded code request to the local cache daemon.
    /// Gửi một request code bounded tới daemon cache cục bộ.
    Bridge {
        #[arg(long = "project-id")]
        project_id: u64,
        #[arg(long, default_value = ".forgerust/tmp/code-read.sock")]
        socket: String,
        #[arg(long)]
        request: String,
    },
    /// Inspect or operate the server tool catalog through the trusted control plane.
    /// Xem hoặc thao tác catalog tool qua control plane đáng tin cậy.
    Tools {
        #[command(subcommand)]
        command: McpToolsCommand,
    },
    /// Manage project exposure only when a persistent exposure policy is available.
    /// Quản lý exposure project khi có policy persistent tương ứng.
    Project {
        #[command(subcommand)]
        command: McpProjectCommand,
    },
    /// Manage project-local Claude Code and Codex MCP settings.
    /// Quản lý cấu hình MCP project-local của Claude Code và Codex.
    Client {
        #[command(subcommand)]
        command: McpClientCommand,
    },
    /// Authenticate against the running server control plane.
    /// Xác thực với control plane của server đang chạy.
    Admin {
        #[arg(long, default_value = "127.0.0.1:3300")]
        address: std::net::SocketAddr,
        #[command(subcommand)]
        command: McpAdminCommand,
    },
}

/// Project-scoped MCP exposure commands with explicit safe refusal semantics.
/// Lệnh exposure MCP theo project với semantics từ chối an toàn rõ ràng.
#[derive(Debug, Subcommand)]
pub enum McpProjectCommand {
    Tools {
        #[command(subcommand)]
        command: McpProjectToolsCommand,
    },
}

/// Project tool exposure operations.
/// Các thao tác exposure tool cho project.
#[derive(Debug, Subcommand)]
pub enum McpProjectToolsCommand {
    List {
        #[arg(long = "project-id")]
        project_id: u64,
        #[arg(long)]
        json: bool,
    },
    Add(ProjectToolArgs),
    Remove(ProjectToolArgs),
}

/// Bounded project tool identity and confirmation options.
/// Identity tool project có giới hạn và tùy chọn xác nhận.
#[derive(Debug, clap::Args)]
pub struct ProjectToolArgs {
    #[arg(long = "project-id")]
    pub project_id: u64,
    #[arg(long)]
    pub name: String,
    #[arg(long)]
    pub version: String,
    #[arg(long)]
    pub yes: bool,
    #[arg(long)]
    pub json: bool,
}

/// Project-local MCP settings operations for supported agent clients.
/// Các thao tác settings MCP project-local cho client agent được hỗ trợ.
#[derive(Debug, Subcommand)]
pub enum McpClientCommand {
    /// Install or replace the ForgeRust stdio entry in project settings.
    /// Cài hoặc thay entry stdio ForgeRust trong settings project.
    Install(ClientArgs),
    /// Show the ForgeRust entry status without exposing secrets.
    /// Hiển thị trạng thái entry ForgeRust mà không lộ bí mật.
    Status(ClientArgs),
    /// Validate the project-local settings and executable.
    /// Kiểm tra settings project-local và executable.
    Doctor(ClientArgs),
    /// Enable the project-local ForgeRust entry.
    /// Bật entry ForgeRust project-local.
    Enable(ClientArgs),
    /// Disable the project-local ForgeRust entry.
    /// Tắt entry ForgeRust project-local.
    Disable(ClientArgs),
    /// Remove only the ForgeRust-owned entry.
    /// Xóa riêng entry do ForgeRust sở hữu.
    Remove(ClientArgs),
    /// Inspect or change client-side tool filtering when the client supports it.
    /// Kiểm tra hoặc đổi lọc tool phía client khi client hỗ trợ.
    Tools {
        #[command(subcommand)]
        command: McpClientToolsCommand,
    },
}

/// Project-local client tool policy commands.
/// Các lệnh policy tool project-local phía client.
#[derive(Debug, Subcommand)]
pub enum McpClientToolsCommand {
    /// List the client filtering capability and configured policy.
    /// Liệt kê khả năng lọc và policy đã cấu hình.
    List(ClientToolArgs),
    /// Request a client allowlist entry.
    /// Yêu cầu thêm tool vào allowlist client.
    Allow(ClientToolArgs),
    /// Request a client denylist entry.
    /// Yêu cầu thêm tool vào denylist client.
    Deny(ClientToolArgs),
}

/// Client tool policy arguments with one bounded tool name.
/// Đối số policy tool với một tên tool có giới hạn.
#[derive(Debug, clap::Args)]
pub struct ClientToolArgs {
    #[command(flatten)]
    pub client: ClientArgs,
    #[arg(long)]
    pub name: Option<String>,
}

/// Common project/client selection options for MCP settings operations.
/// Tùy chọn chọn project/client dùng chung cho thao tác MCP settings.
#[derive(Debug, clap::Args)]
pub struct ClientArgs {
    #[arg(long, conflicts_with = "project_id")]
    pub project_root: Option<String>,
    #[arg(long = "project-id", conflicts_with = "project_root")]
    pub project_id: Option<u64>,
    #[arg(long, value_parser = ["claude", "codex", "all"])]
    pub client: String,
    #[arg(long)]
    pub json: bool,
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Subcommand)]
pub enum McpAdminCommand {
    Tools {
        #[command(subcommand)]
        command: McpToolsCommand,
    },
    Audit {
        #[command(subcommand)]
        command: McpAuditCommand,
    },
    Reconcile {
        #[arg(long, required = true)]
        dry_run: bool,
    },
    Metrics,
    Approval {
        #[arg(value_parser = ["request", "grant"])]
        step: String,
        #[arg(long, value_parser = ["drain", "disable", "remove"])]
        operation: String,
        #[command(flatten)]
        target: McpTransitionArgs,
    },
}

#[derive(Debug, Subcommand)]
pub enum McpAuditCommand {
    List {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Debug, Subcommand)]
pub enum McpToolsCommand {
    /// List built-in handler keys that are safe for registry registration.
    /// Liệt kê handler built-in an toàn để đăng ký registry.
    Handlers {
        #[command(subcommand)]
        command: McpHandlersCommand,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Register {
        #[arg(long)]
        manifest: String,
        #[command(flatten)]
        mutation: McpMutationArgs,
    },
    /// Register one trusted built-in handler through the admin control plane.
    /// Đăng ký một handler built-in đáng tin cậy qua control plane admin.
    RegisterBuiltin {
        #[arg(long)]
        builtin: String,
        #[arg(long)]
        yes: bool,
    },
    Publish(McpTransitionArgs),
    Enable(McpTransitionArgs),
    Drain(McpTransitionArgs),
    Disable(McpTransitionArgs),
    Remove(McpTransitionArgs),
}

/// Built-in handler catalog commands.
/// Các lệnh catalog handler built-in.
#[derive(Debug, Subcommand)]
pub enum McpHandlersCommand {
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, clap::Args)]
pub struct McpTransitionArgs {
    #[arg(long)]
    pub name: String,
    #[arg(long)]
    pub version: String,
    #[command(flatten)]
    pub mutation: McpMutationArgs,
}

#[derive(Debug, clap::Args)]
pub struct McpMutationArgs {
    #[arg(long)]
    pub expected_revision: u64,
    /// Use a fresh UUID for each lifecycle step; reuse only for an exact retry.
    /// Dùng UUID mới cho mỗi bước lifecycle; chỉ dùng lại khi retry đúng tham số.
    #[arg(
        long,
        help = "Fresh UUID for each lifecycle step; reuse only for an exact retry / UUID mới cho mỗi bước; chỉ dùng lại khi retry đúng nguyên lệnh"
    )]
    pub mutation_id: uuid::Uuid,
    #[arg(long, default_value = "maintenance", value_parser = ["maintenance", "release", "validation"])]
    pub reason_code: String,
}

/// Skill catalog commands exposed by the ForgeRust CLI.
/// Các command catalog skill được expose qua CLI ForgeRust.
#[derive(Debug, Subcommand)]
pub enum SkillsCommand {
    /// Search active skills through the shared search domain.
    /// Tìm skill active qua domain search dùng chung.
    Search {
        #[arg(long)]
        scope: Option<String>,
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        query: String,
        #[arg(long)]
        language: Option<String>,
        #[arg(long)]
        task: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: u16,
        #[arg(long)]
        json: bool,
    },
    /// Scan a project skill folder and optionally ingest discovered skills.
    /// Quét thư mục skill của project và tùy chọn ingest các skill được phát hiện.
    Scan {
        #[arg(long)]
        root: String,
        #[arg(long, conflicts_with = "project_id")]
        scope: Option<String>,
        #[arg(long = "project-id", conflicts_with = "scope")]
        project_id: Option<u64>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Ingest one skill from stdin or a project file through the shared service.
    /// Ingest một skill từ stdin hoặc file project qua service dùng chung.
    Add {
        #[arg(long, conflicts_with = "project_id")]
        scope: Option<String>,
        #[arg(long = "project-id", conflicts_with = "scope")]
        project_id: Option<u64>,
        #[arg(long)]
        slug: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        description: String,
        #[arg(long, default_value = "1")]
        version: String,
        #[arg(long = "content-file")]
        content_file: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

/// Git lifecycle commands exposed by the ForgeRust CLI.
/// Các command vòng đời Git được expose qua CLI ForgeRust.
#[derive(Debug, Subcommand)]
pub enum GitCommand {
    /// Initialize project-local Git metadata without committing or pushing.
    /// Khởi tạo metadata Git trong project mà không commit hoặc push.
    Install {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        remote: Option<String>,
        #[arg(long, default_value = "origin")]
        remote_name: String,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        inspect_user_ssh: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    /// Create a project and its local ForgeRust metadata file.
    Create {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        slug: Option<String>,
        #[arg(long = "root-path")]
        root_path: Option<String>,
        #[arg(long = "git-repository-url")]
        git_repository_url: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        language: Option<String>,
    },

    /// Activate the current or explicitly selected project worker.
    /// Kích hoạt worker của project hiện tại hoặc project được chỉ định.
    Activate {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Deactivate the current or explicitly selected project worker.
    /// Tắt worker của project hiện tại hoặc project được chỉ định.
    Deactivate {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Restart the current or explicitly selected project worker.
    /// Khởi động lại worker của project hiện tại hoặc project được chỉ định.
    Restart {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Show the current or explicitly selected project worker status.
    /// Xem trạng thái worker của project hiện tại hoặc project được chỉ định.
    Worker {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },

    /// Manage project filesystem excerpt patterns.
    /// Quản lý các pattern ngoại lệ filesystem của project.
    Excerpt {
        #[command(subcommand)]
        command: ExcerptCommand,
    },

    /// Manage watcher and code-index exclusion patterns.
    /// Quản lý các pattern loại trừ watcher và code index.
    Exclude {
        #[command(subcommand)]
        command: ExcludeCommand,
    },

    /// Build and inspect the project code index.
    /// Xây dựng và xem code index của project.
    Index {
        #[command(subcommand)]
        command: IndexCommand,
    },
    /// Search indexed project files and symbols deterministically.
    /// Tìm file và symbol đã index theo cách deterministic.
    Search {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        query: String,
        #[arg(long)]
        language: Option<String>,
        #[arg(long = "path")]
        path_prefix: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: u32,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        include_related: bool,
        #[arg(long)]
        relation: Option<String>,
        #[arg(long, default_value_t = 10)]
        related_limit: u32,
        #[arg(long)]
        include_non_resolved: bool,
    },
    /// Read one indexed symbol through the project-scoped FileService path.
    /// Đọc một symbol đã index qua đường FileService theo project.
    Read {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        path: String,
        #[arg(long)]
        symbol: String,
        #[arg(long)]
        expected_sha256: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

/// Project code-index operations exposed by the CLI.
/// Các thao tác code-index của project được expose qua CLI.
#[derive(Debug, Subcommand)]
pub enum IndexCommand {
    /// Rebuild the project index.
    /// Xây dựng lại index của project.
    Rebuild {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        clean: bool,
    },
    /// Show index status.
    /// Hiển thị trạng thái index.
    Status {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// List indexed files.
    /// Liệt kê các file đã index.
    Files {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
}

/// Project exclusion operations exposed by the CLI.
/// Các thao tác loại trừ của project được expose qua CLI.
#[derive(Debug, Subcommand)]
pub enum ExcludeCommand {
    /// List excluded paths.
    /// Liệt kê các path đang bị loại trừ.
    List {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Add an excluded path pattern.
    /// Thêm pattern path loại trừ.
    Add {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        path: String,
    },
    /// Remove an excluded path pattern.
    /// Xóa pattern path loại trừ.
    Remove {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        path: String,
    },
    /// Clear all excluded paths after explicit confirmation.
    /// Xóa toàn bộ path loại trừ sau khi xác nhận rõ ràng.
    Clear {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        yes: bool,
    },
}

/// Project excerpt operations exposed by the CLI.
/// Các thao tác excerpt của project được expose qua CLI.
#[derive(Debug, Subcommand)]
pub enum ExcerptCommand {
    /// List configured excerpt patterns.
    /// Liệt kê các pattern excerpt đã cấu hình.
    List {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
    },
    /// Add an excerpt pattern.
    /// Thêm một pattern excerpt.
    Add {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        pattern: String,
    },
    /// Remove an excerpt pattern.
    /// Xóa một pattern excerpt.
    Remove {
        #[arg(long = "project-id")]
        project_id: Option<u64>,
        #[arg(long)]
        pattern: String,
    },
}

/// Parse command-line arguments.
pub fn parse() -> Cli {
    Cli::parse()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_without_command() {
        let cli = Cli::try_parse_from(["forgerust"]).unwrap();

        assert!(cli.command.is_none());
    }

    /// Parse the bare lifecycle namespace without selecting a server action.
    /// Parse namespace lifecycle không chọn thao tác server cụ thể.
    #[test]
    fn parse_server_command() {
        let cli = Cli::try_parse_from(["forgerust", "server"]).unwrap();

        assert!(matches!(
            cli.command,
            Some(CliCommand::Server { command: None })
        ));
    }

    #[test]
    fn parse_migrate_command() {
        let cli = Cli::try_parse_from(["forgerust", "migrate"]).unwrap();

        assert!(matches!(cli.command, Some(CliCommand::Migrate)));
    }

    #[test]
    fn parse_status_command() {
        let cli = Cli::try_parse_from(["forgerust", "status"]).unwrap();

        assert!(matches!(cli.command, Some(CliCommand::Status)));
    }

    #[test]
    fn parse_version_command() {
        let cli = Cli::try_parse_from(["forgerust", "version"]).unwrap();

        assert!(matches!(cli.command, Some(CliCommand::Version)));
    }

    #[test]
    fn parse_project_create_command() {
        let cli = Cli::try_parse_from([
            "forgerust",
            "project",
            "create",
            "--name",
            "Demo",
            "--root-path",
            "/tmp/demo",
        ])
        .unwrap();

        assert!(matches!(cli.command, Some(CliCommand::Project { .. })));
    }

    /// Parse the project-local Git installation command and its safety flags.
    /// Parse command cài Git trong project và các cờ an toàn.
    #[test]
    fn parse_git_install_command() {
        let cli = Cli::try_parse_from([
            "forgerust",
            "git",
            "install",
            "--project-id",
            "7",
            "--remote",
            "https://github.com/example/project.git",
            "--branch",
            "main",
            "--yes",
            "--json",
        ])
        .unwrap();

        assert!(matches!(cli.command, Some(CliCommand::Git { .. })));
    }
}
