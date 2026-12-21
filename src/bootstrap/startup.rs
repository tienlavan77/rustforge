//! HTTP bootstrap, persistent registry validation and graceful shutdown.
//! Khởi động HTTP, kiểm tra registry bền vững và tắt an toàn.

use tokio::{
    net::TcpListener,
    sync::oneshot,
    time::{Duration, timeout},
};

use crate::{
    app_state::AppState,
    config::Settings,
    infrastructure::database::{create_pool, health::check_database, migration::verify_migrations},
    server::router::create_router,
};

/// Khởi tạo cấu hình, logging, database và application state.
/// Initialize configuration, logging, database, and application state.
pub async fn initialize() -> Result<(Settings, AppState), Box<dyn std::error::Error>> {
    // Load application settings.
    let settings = Settings::from_env()?;

    // Initialize logging.
    super::logging::LogService::initialize(&std::env::current_dir()?, &settings.log_level)?;

    tracing::info!(
        environment = %settings.environment,
        "ForgeRust configuration loaded"
    );

    // Create database connection pool.
    let database_pool = create_pool(&settings.database).await?;

    // Check database connection.
    check_database(&database_pool).await?;

    tracing::info!(
        max_connections = settings.database.max_connections,
        "MariaDB connection established"
    );

    // Create shared application state.
    let app_state = AppState::new_with_worker_settings(
        database_pool,
        settings.auth.clone(),
        settings.worker.clone(),
    );

    Ok((settings, app_state))
}

/// Khởi động HTTP server với application state có sẵn.
/// Start HTTP server with an existing application state.
pub async fn run_server(
    settings: Settings,
    app_state: AppState,
) -> Result<(), Box<dyn std::error::Error>> {
    verify_migrations(&app_state.db).await.map_err(|error| {
        tracing::error!(error = %error, "Database migration compatibility check failed");
        std::io::Error::other("schema_incompatible")
    })?;
    // Reconcile the durable MCP registry before binding the public listener.
    // Reconcile registry MCP bền vững trước khi bind listener công khai.
    app_state
        .mcp_http
        .initialize_persistent(&app_state.db)
        .await?;
    // Keep database pool for shutdown cleanup.
    let database_pool = app_state.db.clone();

    // Create HTTP router.
    let app = create_router(app_state.clone());

    // Initialize TCP listener.
    let address = format!("{}:{}", settings.host, settings.port);
    let listener = TcpListener::bind(&address).await?;

    tracing::info!(
        address = %address,
        "ForgeRust server started"
    );
    // Resume only durably checkpointed turns; shutdown abort releases the session locks.
    // Chỉ resume lượt có checkpoint bền vững; abort khi shutdown giải phóng khóa session.
    let chat_service = app_state.chat_sessions.clone();
    chat_service.begin_startup_recovery();
    let chat_recovery = tokio::spawn(async move { chat_service.resume_pending_sessions().await });

    // Run HTTP server.
    let server_result = {
        // Channel used to notify Axum to begin graceful shutdown.
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let server = async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
        };

        tokio::pin!(server);

        tokio::select! {
            // Server exits unexpectedly or encounters an error.
            result = &mut server => {
                Some(result)
            }

            // Receive Ctrl+C or SIGTERM.
            _ = shutdown_signal() => {
                app_state.mcp_http.begin_draining();
                app_state.agent_profiles.begin_invocation_draining();
                tracing::info!(
                    timeout_seconds = 30,
                    "Starting graceful shutdown"
                );

                // Notify Axum to stop accepting new connections.
                let _ = shutdown_tx.send(());

                // Wait for active requests, up to 30 seconds.
                match timeout(Duration::from_secs(30), &mut server).await {
                    Ok(result) => {
                        tracing::info!("All active HTTP requests completed");
                        Some(result)
                    }

                    Err(_) => {
                        tracing::warn!(
                            "Graceful shutdown timeout reached; stopping server"
                        );

                        None
                    }
                }
            }
        }
    };

    // Stop child project workers before closing the shared server pool.
    // Dừng các worker project con trước khi đóng pool dùng chung của server.
    chat_recovery.abort();
    let _ = chat_recovery.await;
    app_state.workers.stop_all().await;
    app_state.agent_profiles.drain_invocations().await;

    // Close database connection pool.
    tracing::info!("Closing database connection pool...");

    database_pool.close().await;

    tracing::info!("Database connection pool closed");

    // Propagate HTTP server errors after cleanup.
    if let Some(result) = server_result {
        result?;
    }

    tracing::info!("ForgeRust server stopped");

    Ok(())
}

/// Khởi động ForgeRust theo chế độ server truyền thống.
/// Start ForgeRust using the traditional server mode.
pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (settings, app_state) = initialize().await?;

    let result = run_server(settings, app_state).await;
    if let Err(error) = &result {
        tracing::error!(error = %error, "ForgeRust server failed");
    }
    result
}

/// Wait for Ctrl+C or SIGTERM.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("Failed to install SIGTERM handler");

        tokio::select! {
            _ = ctrl_c => {}
            _ = terminate.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        ctrl_c.await;
    }

    tracing::info!("Shutdown signal received, shutting down server...");
}
