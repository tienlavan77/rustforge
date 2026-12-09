//! Production FileService integration tests for the shared code-read domain.
//! Test integration FileService production cho domain code-read dùng chung.

use std::{error::Error, time::Duration};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        code_index::{
            file_scanner::parse_scanned_file, index_repository::replace_file,
            parser_registry::ParserRegistry, scope::CodeIndexScope,
        },
        files::{checksum, error::FileServiceError, service::FileService},
        tools::{
            code_read::{
                CodeCache, CodeReadError, MAX_FULL_FILE_BYTES, MAX_READ_LINES, ReadCodeRequest,
                read, read_indexed_with_cache, read_with_cache,
            },
            code_search::{SearchRequest, search},
        },
    },
};
use sqlx::MySqlPool;
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Create a disposable project row and its root through the FileService boundary.
/// Tạo project disposable và root qua boundary FileService.
async fn project(pool: &MySqlPool, files: &FileService) -> TestResult<u64> {
    let name = format!("code-read-{}", Uuid::new_v4().simple());
    let root = std::env::current_dir()?.join(".forgerust/tmp").join(&name);
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,TRUE,'active')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_string_lossy().as_ref())
    .execute(pool)
    .await?
    .last_insert_id();
    files.create_project_root(id).await?;
    Ok(id)
}

/// Remove a disposable project and its root after a production-path test.
/// Xóa project disposable và root sau test qua production path.
async fn cleanup(pool: &MySqlPool, files: &FileService, ids: &[u64]) -> TestResult {
    for id in ids {
        let _ = files.remove_project_root(*id).await;
        sqlx::query("DELETE FROM projects WHERE id=?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Verify FileService reads, checksum freshness, line ranges, and project isolation.
/// Kiểm tra đọc qua FileService, checksum hiện tại, range dòng và isolation project.
#[tokio::test]
async fn reads_current_bounded_source_through_fileservice() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let first = project(&pool, &files).await?;
    let second = project(&pool, &files).await?;
    let source = b"one\ntwo\nthree\n";
    files.write_file(first, "src/lib.rs", source, None).await?;
    files
        .write_file(second, "src/lib.rs", b"other project\n", None)
        .await?;
    let expected = checksum::calculate(source);
    let response = read(
        &files,
        ReadCodeRequest {
            project_id: first,
            path: "src\\lib.rs".into(),
            start_line: Some(2),
            end_line: Some(3),
            expected_sha256: Some(expected.clone()),
        },
    )
    .await?;
    assert_eq!(response.path, "src/lib.rs");
    assert_eq!(response.content, "two\nthree\n");
    assert_eq!(response.total_lines, 3);
    assert_eq!(response.sha256, expected);
    assert!(!response.stale_against_expected);
    assert_eq!(
        read(
            &files,
            ReadCodeRequest {
                project_id: second,
                path: "src/lib.rs".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None
            }
        )
        .await?
        .content,
        "other project\n"
    );
    cleanup(&pool, &files, &[first, second]).await
}

/// Reject indexed reads when the FileService checksum no longer matches.
/// Từ chối đọc indexed khi checksum FileService không còn khớp.
#[tokio::test]
async fn indexed_read_rejects_stale_snapshot() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    let first = files.write_file(id, "src/stale.rs", b"old\n", None).await?;
    sqlx::query("INSERT INTO code_index_files (project_id,path,language,sha256,size_bytes,indexed_at,index_version) VALUES (?,?,?, ?, ?, CURRENT_TIMESTAMP(6),1)")
        .bind(id).bind("src/stale.rs").bind("rust").bind(&first.checksum).bind(first.bytes_written as u64)
        .execute(&pool).await?;
    files
        .write_file(id, "src/stale.rs", b"new\n", Some(&first.checksum))
        .await?;
    let result = read_indexed_with_cache(
        &files,
        &CodeCache::new(),
        ReadCodeRequest {
            project_id: id,
            path: "src/stale.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await;
    assert!(matches!(result, Err(CodeReadError::StaleIndex { .. })));
    cleanup(&pool, &files, &[id]).await
}

/// Reject indexed reads until the worker has published a file row.
/// Từ chối đọc indexed cho tới khi worker publish row của file.
#[tokio::test]
async fn indexed_read_requires_index_row() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files
        .write_file(id, "src/unindexed.rs", b"source\n", None)
        .await?;
    let result = read_indexed_with_cache(
        &files,
        &CodeCache::new(),
        ReadCodeRequest {
            project_id: id,
            path: "src/unindexed.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await;
    assert!(matches!(result, Err(CodeReadError::IndexFileNotFound)));
    cleanup(&pool, &files, &[id]).await
}

/// Verify stale search evidence reports the actual current checksum.
/// Kiểm tra search evidence stale trả checksum hiện tại của file.
#[tokio::test]
async fn reports_stale_expected_checksum_without_stale_content() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/main.rs", b"new\n", None).await?;
    let response = read(
        &files,
        ReadCodeRequest {
            project_id: id,
            path: "src/main.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: Some(checksum::calculate(b"old\n")),
        },
    )
    .await?;
    assert_eq!(response.content, "new\n");
    assert_eq!(response.sha256, checksum::calculate(b"new\n"));
    assert!(response.stale_against_expected);
    cleanup(&pool, &files, &[id]).await
}

/// Verify production code-search metadata can be passed directly to code-read.
/// Kiểm tra metadata code-search production truyền trực tiếp được vào code-read.
#[tokio::test]
async fn search_metadata_handoff_reads_symbol_excerpt() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    let source = b"//! Auth module.\npub struct AuthService;\nimpl AuthService {\n    pub fn login(&self) {}\n}\n";
    files.write_file(id, "src/auth.rs", source, None).await?;
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/auth.rs",
        checksum::calculate(source),
        source,
    )?;
    replace_file(CodeIndexScope::new(id)?, &pool, &scanned).await?;
    sqlx::query("UPDATE code_index_metadata SET status='ready',index_version=1 WHERE project_id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    let found = search(
        &pool,
        SearchRequest {
            project_id: id,
            query: "login".into(),
            language: Some("rust".into()),
            path_prefix: Some("src".into()),
            kind: Some("method".into()),
            limit: 10,
            include_related: false,
            relation: None,
            related_limit: 10,
            include_non_resolved: false,
        },
    )
    .await?;
    let hit = found
        .results
        .first()
        .ok_or("code_search returned no symbol")?;
    let response = read(
        &files,
        ReadCodeRequest {
            project_id: id,
            path: hit.path.clone(),
            start_line: hit.start_line,
            end_line: hit.end_line,
            expected_sha256: Some(hit.sha256.clone()),
        },
    )
    .await?;
    assert!(response.content.contains("login"));
    assert_eq!(response.sha256, checksum::calculate(source));
    assert!(!response.stale_against_expected);
    cleanup(&pool, &files, &[id]).await
}

/// Verify cache miss/hit preserves full content for multiple ranges and projects.
/// Kiểm tra cache miss/hit giữ toàn bộ content cho nhiều range và project.
#[tokio::test]
async fn shared_cache_reuses_full_file_without_cross_project_leak() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let first = project(&pool, &files).await?;
    let second = project(&pool, &files).await?;
    files
        .write_file(first, "src/lib.rs", b"one\ntwo\nthree\n", None)
        .await?;
    files
        .write_file(second, "src/lib.rs", b"other\n", None)
        .await?;
    let cache = CodeCache::with_capacity(4096, MAX_FULL_FILE_BYTES);
    let first_line = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: first,
            path: "src/lib.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            expected_sha256: None,
        },
    )
    .await?;
    let third_line = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: first,
            path: "src/lib.rs".into(),
            start_line: Some(3),
            end_line: Some(3),
            expected_sha256: None,
        },
    )
    .await?;
    let other = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: second,
            path: "src/lib.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await?;
    assert_eq!(first_line.content, "one\n");
    assert_eq!(third_line.content, "three\n");
    assert_eq!(other.content, "other\n");
    assert_eq!(cache.len(), 2);
    assert!(cache.bytes_used() <= 4096);
    cleanup(&pool, &files, &[first, second]).await
}

/// Verify an external FileService edit invalidates cached content by fingerprint.
/// Kiểm tra sửa file qua FileService làm cache stale theo fingerprint.
#[tokio::test]
async fn cache_reloads_after_fingerprint_change() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/lib.rs", b"old\n", None).await?;
    let cache =
        CodeCache::with_capacity_and_ttl(4096, MAX_FULL_FILE_BYTES, Duration::from_secs(300));
    let first = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: id,
            path: "src/lib.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await?;
    files
        .write_file(id, "src/lib.rs", b"new\n", Some(&first.sha256))
        .await?;
    let second = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: id,
            path: "src/lib.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await?;
    assert_eq!(first.content, "old\n");
    assert_eq!(second.content, "new\n");
    assert_ne!(first.sha256, second.sha256);
    cleanup(&pool, &files, &[id]).await
}

/// Verify TTL zero expires entries without relying on the sweeper.
/// Kiểm tra TTL zero làm entry hết hạn mà không phụ thuộc sweeper.
#[tokio::test]
async fn cache_ttl_zero_forces_reload() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/lib.rs", b"first\n", None).await?;
    let cache = CodeCache::with_capacity_and_ttl(4096, MAX_FULL_FILE_BYTES, Duration::ZERO);
    let first = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: id,
            path: "src/lib.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await?;
    files
        .write_file(id, "src/lib.rs", b"second\n", Some(&first.sha256))
        .await?;
    let second = read_with_cache(
        &files,
        &cache,
        ReadCodeRequest {
            project_id: id,
            path: "src/lib.rs".into(),
            start_line: None,
            end_line: None,
            expected_sha256: None,
        },
    )
    .await?;
    assert_eq!(second.content, "second\n");
    assert_eq!(cache.sweep_expired(10), 1);
    cleanup(&pool, &files, &[id]).await
}

/// Verify exclusion, traversal, missing-file, and full-file limit policies.
/// Kiểm tra policy exclude, traversal, file thiếu và giới hạn full-file.
#[tokio::test]
async fn enforces_fileservice_path_policy_and_read_bounds() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files
        .write_file(id, "secret.env", b"hidden\n", None)
        .await?;
    files.add_exclude(id, "secret.env").await?;
    assert!(matches!(
        read(
            &files,
            ReadCodeRequest {
                project_id: id,
                path: "secret.env".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None
            }
        )
        .await,
        Err(CodeReadError::ExcludedPath)
    ));
    assert!(matches!(
        read(
            &files,
            ReadCodeRequest {
                project_id: id,
                path: "../outside.rs".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None
            }
        )
        .await,
        Err(CodeReadError::FileService(
            FileServiceError::PathTraversalNotAllowed
        ))
    ));
    assert!(matches!(
        read(
            &files,
            ReadCodeRequest {
                project_id: id,
                path: "missing.rs".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None
            }
        )
        .await,
        Err(CodeReadError::FileService(FileServiceError::FileNotFound))
    ));
    let oversized = vec![b'x'; MAX_FULL_FILE_BYTES + 1];
    files.write_file(id, "large.bin", &oversized, None).await?;
    assert!(matches!(
        read(
            &files,
            ReadCodeRequest {
                project_id: id,
                path: "large.bin".into(),
                start_line: None,
                end_line: None,
                expected_sha256: None
            }
        )
        .await,
        Err(CodeReadError::FileService(
            FileServiceError::ReadLimitExceeded
        ))
    ));
    cleanup(&pool, &files, &[id]).await
}

/// Verify symbol-based indexed read resolves lines internally and rejects unknown or ambiguous symbols.
/// Kiểm tra đọc indexed theo symbol tự resolve dòng nội bộ và từ chối symbol thiếu hoặc mơ hồ.
#[tokio::test]
async fn indexed_symbol_read_resolves_lines_and_handles_ambiguity() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    let source = b"pub struct First;\nimpl First {\n    pub fn run(&self) -> u32 { 1 }\n}\npub struct Second;\nimpl Second {\n    pub fn run(&self) -> u32 { 2 }\n}\npub fn unique_helper() -> u32 { 3 }\n";
    let written = files.write_file(id, "src/symbols.rs", source, None).await?;
    let scanned = parse_scanned_file(
        &ParserRegistry::with_supported_languages(),
        "src/symbols.rs",
        written.checksum.clone(),
        source,
    )?;
    replace_file(CodeIndexScope::new(id)?, &pool, &scanned).await?;
    let cache = CodeCache::new();
    let unique = forgerust::modules::tools::code_read::read_indexed_symbol_with_cache(
        &files,
        &cache,
        id,
        "src/symbols.rs",
        "unique_helper",
        Some(written.checksum.clone()),
    )
    .await?;
    assert!(unique.content.contains("unique_helper"));
    assert_eq!(unique.start_line, 9);
    assert_eq!(unique.end_line, 9);
    assert!(!unique.stale_against_index);

    let ambiguous = forgerust::modules::tools::code_read::read_indexed_symbol_with_cache(
        &files,
        &cache,
        id,
        "src/symbols.rs",
        "run",
        None,
    )
    .await;
    assert!(matches!(
        ambiguous,
        Err(CodeReadError::AmbiguousSymbol { .. })
    ));

    let disambiguated = forgerust::modules::tools::code_read::read_indexed_symbol_with_cache(
        &files,
        &cache,
        id,
        "src/symbols.rs",
        "src/symbols.rs::Second::run",
        None,
    )
    .await?;
    assert!(disambiguated.content.contains("-> u32 { 2 }"));

    let missing = forgerust::modules::tools::code_read::read_indexed_symbol_with_cache(
        &files,
        &cache,
        id,
        "src/symbols.rs",
        "missing_fn",
        None,
    )
    .await;
    assert!(matches!(missing, Err(CodeReadError::SymbolNotFound)));
    cleanup(&pool, &files, &[id]).await
}

/// Verify the bounded line contract remains explicit for the next cache phase.
/// Kiểm tra contract dòng bounded vẫn rõ ràng cho phase cache tiếp theo.
#[test]
fn phase_one_line_bound_is_explicit() {
    assert_eq!(MAX_READ_LINES, 300);
}
