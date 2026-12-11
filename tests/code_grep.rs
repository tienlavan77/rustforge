//! Production integration tests for project-scoped code grep.
//! Kiểm thử integration production cho code grep theo project.

use std::{
    collections::HashMap,
    error::Error,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use forgerust::{
    config::Settings,
    infrastructure::database::{migration::run_migrations, pool::create_pool},
    modules::{
        files::{error::FileServiceError, service::FileService},
        tools::{
            code_grep::{CodeGrepError, GrepMode, GrepRequest, GrepSource, grep},
            edit_overlay::{EditOverlaySource, NoopEditOverlay, OverlaySnapshot, StagedEntry},
        },
    },
};
use sqlx::MySqlPool;
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Create a disposable project row and root through the production FileService boundary.
/// Tạo project disposable và root qua boundary FileService production.
async fn project(pool: &MySqlPool, files: &FileService) -> TestResult<u64> {
    let name = format!("code-grep-{}", Uuid::new_v4().simple());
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

/// Remove only disposable projects and roots owned by this test.
/// Xóa đúng project và root disposable do test này sở hữu.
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

/// Build a bounded production request with deterministic defaults.
/// Tạo request production bounded với mặc định deterministic.
fn request(project_id: u64, path: Option<&str>, pattern: Option<&str>) -> GrepRequest {
    GrepRequest {
        project_id,
        workspace_id: Some("workspace-test".into()),
        mode: if pattern.is_some() {
            GrepMode::Matches
        } else {
            GrepMode::Files
        },
        pattern: pattern.map(str::to_owned),
        patterns: Vec::new(),
        fixed_strings: true,
        case_mode: Default::default(),
        word: false,
        line_regexp: false,
        invert_match: false,
        only_matching: false,
        multiline: false,
        multiline_dotall: false,
        crlf: false,
        sort: forgerust::modules::tools::code_grep::SortMode::Path,
        sort_desc: false,
        stats: false,
        path: path.map(str::to_owned),
        glob: Vec::new(),
        paths: Vec::new(),
        iglob: Vec::new(),
        file_type: Vec::new(),
        type_not: Vec::new(),
        include_hidden: false,
        respect_gitignore: true,
        max_depth: None,
        max_filesize: None,
        context_lines: 0,
        before_context: None,
        after_context: None,
        limit: 20,
        max_per_file: 10,
        max_columns: 240,
        include_overlay: true,
    }
}

#[derive(Clone)]
struct MockOverlay {
    snapshot: OverlaySnapshot,
    observed_workspace: Arc<Mutex<Option<String>>>,
}

impl EditOverlaySource for MockOverlay {
    /// Return the fixture snapshot and record the workspace selected by production grep.
    /// Trả snapshot fixture và ghi nhận workspace production grep đã chọn.
    fn snapshot(&self, _project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot {
        if let Ok(mut observed) = self.observed_workspace.lock() {
            *observed = workspace_id.map(str::to_owned);
        }
        self.snapshot.clone()
    }
}

/// Verify production grep resolves project roots and keeps two projects isolated.
/// Kiểm tra grep production resolve root và cách ly hai project.
#[tokio::test]
async fn production_grep_is_project_scoped() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let first = project(&pool, &files).await?;
    let second = project(&pool, &files).await?;
    files
        .write_file(first, "src/lib.rs", b"needle from A\n", None)
        .await?;
    files
        .write_file(second, "src/lib.rs", b"different project\n", None)
        .await?;

    let first_result = grep(
        &files,
        &NoopEditOverlay,
        request(first, Some("src/lib.rs"), Some("needle")),
    )
    .await?;
    assert_eq!(first_result.project_id, first);
    assert_eq!(first_result.matches[0].path, "src/lib.rs");
    assert_eq!(first_result.matches[0].source, GrepSource::Disk);
    assert!(!first_result.matches[0].dirty);
    assert!(
        grep(
            &files,
            &NoopEditOverlay,
            request(second, Some("src/lib.rs"), Some("needle"))
        )
        .await?
        .matches
        .is_empty()
    );
    cleanup(&pool, &files, &[first, second]).await
}

/// Verify production FileService errors and security categories remain stable.
/// Kiểm tra nhóm lỗi FileService và bảo mật qua production ổn định.
#[tokio::test]
async fn production_grep_rejects_missing_and_unsafe_scopes() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;

    assert!(matches!(
        grep(
            &files,
            &NoopEditOverlay,
            request(u64::MAX, Some("src/lib.rs"), Some("x"))
        )
        .await,
        Err(CodeGrepError::FileService(
            FileServiceError::ProjectNotFound
        ))
    ));
    for path in ["../outside.rs", "/etc/passwd"] {
        assert!(matches!(
            grep(&files, &NoopEditOverlay, request(id, Some(path), Some("x"))).await,
            Err(CodeGrepError::InvalidPath(_))
        ));
    }
    for path in [".env", ".git/config"] {
        assert!(matches!(
            grep(&files, &NoopEditOverlay, request(id, Some(path), Some("x"))).await,
            Err(CodeGrepError::DeniedPath(_))
        ));
    }
    cleanup(&pool, &files, &[id]).await
}

/// Verify Modified, Created, Deleted and disabled overlay behavior through async grep.
/// Kiểm tra Modified, Created, Deleted và tắt overlay qua grep async.
#[tokio::test]
async fn production_grep_applies_overlay_states() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/lib.rs", b"old\n", None).await?;
    files
        .write_file(id, "src/deleted.rs", b"needle\n", None)
        .await?;

    let observed = Arc::new(Mutex::new(None));
    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "src/lib.rs".into(),
                    StagedEntry::Modified {
                        content: Arc::from(&b"needle-new\n"[..]),
                        base_sha256: "base".into(),
                        staged_sha256: "staged".into(),
                    },
                ),
                (
                    "src/created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle-created\n"[..]),
                        staged_sha256: "staged".into(),
                    },
                ),
                (
                    "src/deleted.rs".into(),
                    StagedEntry::Deleted {
                        base_sha256: "sha256:test".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::clone(&observed),
    };
    let result = grep(&files, &overlay, request(id, None, Some("needle"))).await?;
    assert_eq!(result.matches.len(), 2);
    assert!(
        result
            .matches
            .iter()
            .all(|item| item.source == GrepSource::EditOverlay && item.dirty)
    );
    assert_eq!(observed.lock().unwrap().as_deref(), Some("workspace-test"));

    let mut disk_request = request(id, Some("src/lib.rs"), Some("old"));
    disk_request.include_overlay = false;
    assert_eq!(grep(&files, &overlay, disk_request).await?.matches.len(), 1);
    cleanup(&pool, &files, &[id]).await
}

/// Verify a project row with a missing root reports ProjectRootMissing.
/// Kiểm tra project có root không tồn tại trả ProjectRootMissing.
#[tokio::test]
async fn production_grep_reports_missing_project_root() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let name = format!("code-grep-missing-{}", Uuid::new_v4().simple());
    let root = std::env::current_dir()?.join(".forgerust/tmp").join(&name);
    let id = sqlx::query(
        "INSERT INTO projects(name,slug,root_path,is_active,status) VALUES (?,?,?,FALSE,'inactive')",
    )
    .bind(&name)
    .bind(&name)
    .bind(root.to_string_lossy().as_ref())
    .execute(&pool)
    .await?
    .last_insert_id();
    let result = grep(&files, &NoopEditOverlay, request(id, None, Some("x"))).await;
    assert!(matches!(
        result,
        Err(CodeGrepError::FileService(
            FileServiceError::ProjectRootMissing
        ))
    ));
    sqlx::query("DELETE FROM projects WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Verify traversal validation and bounded multiline production behavior.
/// Kiểm tra validation traversal và hành vi multiline bounded trên production.
#[tokio::test]
async fn production_grep_validates_scopes_and_supports_multiline() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;

    let mut paths = request(id, None, Some("needle"));
    paths.paths = vec!["src".into()];
    assert!(grep(&files, &NoopEditOverlay, paths).await.is_err());

    files
        .write_file(id, "multi.rs", b"before\nneedle\nvalue\nafter\n", None)
        .await?;
    let mut multiline = request(id, None, Some("needle\\nvalue"));
    multiline.fixed_strings = false;
    multiline.multiline = true;
    let multiline_result = grep(&files, &NoopEditOverlay, multiline).await?;
    assert_eq!(multiline_result.matches[0].line, 2);

    cleanup(&pool, &files, &[id]).await
}

/// Verify equal-mtime modified ordering across all six modes and both directions.
/// Kiểm tra thứ tự modified khi mtime bằng nhau trên sáu mode và hai chiều.
#[tokio::test]
async fn production_grep_equal_mtime_matrix_is_deterministic() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    for path in [
        "src/same-b.rs",
        "src/same-a.rs",
        "src/old.rs",
        "src/new.rs",
        "src/modified.rs",
        "src/deleted.rs",
    ] {
        files.write_file(id, path, b"needle\n", None).await?;
    }
    let fixed = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    for path in [
        "src/same-b.rs",
        "src/same-a.rs",
        "src/old.rs",
        "src/new.rs",
        "src/modified.rs",
        "src/deleted.rs",
    ] {
        let checksum = files.read_file(id, path).await?.checksum;
        let timestamp = if path == "src/old.rs" {
            fixed - Duration::from_secs(60)
        } else if path == "src/new.rs" {
            fixed + Duration::from_secs(60)
        } else {
            fixed
        };
        files
            .set_file_modified(id, path, &checksum, timestamp)
            .await?;
        assert_eq!(
            files.file_fingerprint(id, path).await?.modified_at,
            Some(timestamp)
        );
    }
    assert!(matches!(
        files
            .set_file_modified(id, "src/same-a.rs", "wrong", fixed)
            .await,
        Err(FileServiceError::ChecksumMismatch { .. })
    ));
    assert!(
        files
            .set_file_modified(id, "../outside", "wrong", fixed)
            .await
            .is_err()
    );
    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "src/modified.rs".into(),
                    StagedEntry::Modified {
                        content: Arc::from(&b"needle\n"[..]),
                        base_sha256: "base".into(),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "src/created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle\n"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "src/deleted.rs".into(),
                    StagedEntry::Deleted {
                        base_sha256: "sha256:test".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };
    for (mode, pattern) in [
        (GrepMode::Matches, Some("needle")),
        (GrepMode::FilesWithMatches, Some("needle")),
        (GrepMode::FilesWithoutMatch, Some("missing")),
        (GrepMode::Count, Some("needle")),
        (GrepMode::CountMatches, Some("needle")),
        (GrepMode::Files, None),
    ] {
        let mut ascending = request(id, None, pattern);
        ascending.mode = mode;
        ascending.sort = forgerust::modules::tools::code_grep::SortMode::Modified;
        ascending.paths = vec!["src".into(), "src/same-a.rs".into()];
        let response = grep(&files, &overlay, ascending).await?;
        let paths: Vec<&str> = if mode == GrepMode::Matches {
            response
                .matches
                .iter()
                .map(|item| item.path.as_str())
                .collect()
        } else {
            response
                .files
                .iter()
                .map(|item| item.path.as_str())
                .collect()
        };
        assert_eq!(
            paths,
            vec![
                "src/old.rs",
                "src/same-a.rs",
                "src/same-b.rs",
                "src/new.rs",
                "src/created.rs",
                "src/modified.rs"
            ]
        );

        let mut descending = request(id, None, pattern);
        descending.mode = mode;
        descending.sort = forgerust::modules::tools::code_grep::SortMode::Modified;
        descending.sort_desc = true;
        let response = grep(&files, &overlay, descending).await?;
        let paths: Vec<&str> = if mode == GrepMode::Matches {
            response
                .matches
                .iter()
                .map(|item| item.path.as_str())
                .collect()
        } else {
            response
                .files
                .iter()
                .map(|item| item.path.as_str())
                .collect()
        };
        assert_eq!(
            paths,
            vec![
                "src/modified.rs",
                "src/created.rs",
                "src/new.rs",
                "src/same-b.rs",
                "src/same-a.rs",
                "src/old.rs"
            ]
        );
        for limit in [5, 6] {
            let mut bounded = request(id, None, pattern);
            bounded.mode = mode;
            bounded.sort = forgerust::modules::tools::code_grep::SortMode::Modified;
            bounded.limit = limit;
            let result = grep(&files, &overlay, bounded).await?;
            assert_eq!(result.truncated, limit == 5, "mode={mode:?}, limit={limit}");
            let paths: Vec<&str> = if mode == GrepMode::Matches {
                result.matches.iter().map(|m| m.path.as_str()).collect()
            } else {
                result.files.iter().map(|m| m.path.as_str()).collect()
            };
            assert_eq!(
                paths,
                [
                    "src/old.rs",
                    "src/same-a.rs",
                    "src/same-b.rs",
                    "src/new.rs",
                    "src/created.rs",
                    "src/modified.rs"
                ][..limit]
            );
        }
    }
    cleanup(&pool, &files, &[id]).await
}

/// Exercise the Phase 2 production matrix across modes, overlapping roots, filters and overlays.
/// Kiểm tra matrix production Phase 2 qua các mode, root chồng lấn, filter và overlay.
#[tokio::test]
async fn production_grep_phase_two_matrix() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/a.rs", b"needle\n", None).await?;
    files.write_file(id, "src/b.rs", b"other\n", None).await?;
    files
        .write_file(id, "docs/readme.md", b"needle docs\n", None)
        .await?;
    files
        .write_file(id, "config/app.json", b"{}\n", None)
        .await?;
    files
        .write_file(id, "nested/deep.rs", b"needle deep\n", None)
        .await?;

    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "src/a.rs".into(),
                    StagedEntry::Modified {
                        content: Arc::from(&b"needle modified\n"[..]),
                        base_sha256: "base".into(),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "src/generated.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle generated\n"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "src/b.rs".into(),
                    StagedEntry::Deleted {
                        base_sha256: "sha256:test".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };

    for mode in [
        GrepMode::Matches,
        GrepMode::FilesWithMatches,
        GrepMode::FilesWithoutMatch,
        GrepMode::Count,
        GrepMode::CountMatches,
        GrepMode::Files,
    ] {
        let mut req = request(id, None, (mode != GrepMode::Files).then_some("needle"));
        req.paths = vec![".".into(), "src".into()];
        req.stats = true;
        req.sort_desc = true;
        let response = grep(&files, &overlay, req).await?;
        assert!(response.matches.iter().all(|item| item.path != "src/b.rs"));
        if mode != GrepMode::Files {
            assert!(
                response
                    .stats
                    .as_ref()
                    .is_some_and(|stats| stats.bytes_searched > 0)
            );
        }
        assert!(response.files.iter().all(|item| item.path != "src/b.rs"));
    }

    let mut rust_only = request(id, Some("src"), Some("needle"));
    rust_only.file_type = vec!["rust".into()];
    rust_only.include_overlay = false;
    let response = grep(&files, &NoopEditOverlay, rust_only).await?;
    assert!(
        response
            .matches
            .iter()
            .all(|item| item.path.ends_with(".rs"))
    );
    cleanup(&pool, &files, &[id]).await
}

/// Verify production hidden and gitignore policies across disk and created overlays.
/// Kiểm tra policy hidden và gitignore production trên disk và overlay Created.
#[tokio::test]
async fn production_grep_filter_policy_matrix() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files
        .write_file(
            id,
            "nested/.gitignore",
            b"ignored.rs\nignored-created.rs\n",
            None,
        )
        .await?;
    files
        .write_file(id, "nested/ignored.rs", b"needle ignored\n", None)
        .await?;
    files
        .write_file(id, "nested/keep.rs", b"needle keep\n", None)
        .await?;
    files
        .write_file(id, ".github/ci.yml", b"needle hidden\n", None)
        .await?;

    let mut hidden = request(id, None, Some("needle"));
    hidden.include_hidden = true;
    let hidden_response = grep(&files, &NoopEditOverlay, hidden).await?;
    assert!(
        hidden_response
            .matches
            .iter()
            .any(|item| item.path == ".github/ci.yml")
    );

    let mut ignored = request(id, None, Some("needle"));
    ignored.respect_gitignore = true;
    let ignored_response = grep(&files, &NoopEditOverlay, ignored).await?;
    assert!(
        ignored_response
            .matches
            .iter()
            .all(|item| item.path != "nested/ignored.rs")
    );

    let mut unignored = request(id, None, Some("needle"));
    unignored.respect_gitignore = false;
    let unignored_response = grep(&files, &NoopEditOverlay, unignored).await?;
    assert!(
        unignored_response
            .matches
            .iter()
            .any(|item| item.path == "nested/ignored.rs")
    );

    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "nested/created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle created\n"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "nested/ignored-created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle ignored created\n"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };
    let mut overlay_request = request(id, None, Some("needle"));
    overlay_request.respect_gitignore = true;
    let overlay_response = grep(&files, &overlay, overlay_request).await?;
    assert!(
        overlay_response
            .matches
            .iter()
            .any(|item| item.path == "nested/created.rs")
    );
    assert!(
        overlay_response
            .matches
            .iter()
            .all(|item| item.path != "nested/ignored-created.rs")
    );
    cleanup(&pool, &files, &[id]).await
}

/// Verify modified sort, depth, size and Created-only type filters through production grep.
/// Kiểm tra modified sort, depth, size và type Created-only qua grep production.
#[tokio::test]
async fn production_grep_revision_twelve_matrix() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files
        .write_file(id, "src/old.rs", b"needle old\n", None)
        .await?;
    files
        .write_file(id, "src/new.rs", b"needle new\n", None)
        .await?;
    files
        .write_file(id, "nested/deep.rs", b"needle deep\n", None)
        .await?;
    files
        .write_file(id, "docs/readme.md", b"needle docs\n", None)
        .await?;

    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "src/created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle created\n"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "nested/oversize.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&vec![b'x'; 256][..]),
                        staged_sha256: "new".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };

    for mode in [
        GrepMode::Matches,
        GrepMode::FilesWithMatches,
        GrepMode::FilesWithoutMatch,
        GrepMode::Count,
        GrepMode::CountMatches,
        GrepMode::Files,
    ] {
        let mut req = request(id, None, (mode != GrepMode::Files).then_some("needle"));
        req.sort = forgerust::modules::tools::code_grep::SortMode::Modified;
        req.sort_desc = true;
        req.stats = true;
        req.max_depth = Some(2);
        req.max_filesize = Some(128);
        if mode == GrepMode::Files {
            req.pattern = None;
        }
        let result = grep(&files, &overlay, req).await?;
        assert!(
            result
                .matches
                .iter()
                .all(|m| m.path != "nested/oversize.rs")
        );
        assert!(result.files.iter().all(|f| f.path != "nested/oversize.rs"));
        assert!(result.stats.is_some());
    }

    let mut rust_created = request(id, None, Some("needle"));
    rust_created.file_type = vec!["rust".into()];
    rust_created.max_depth = Some(1);
    let result = grep(&files, &overlay, rust_created).await?;
    assert!(result.matches.iter().all(|m| m.path.ends_with(".rs")));
    assert!(result.matches.iter().all(|m| !m.path.contains("deep.rs")));
    cleanup(&pool, &files, &[id]).await
}

/// Verify cross-line matching uses the same disk and overlay view in every mode.
/// Kiểm tra match xuyên dòng dùng cùng view đĩa và overlay trong mọi mode.
#[tokio::test]
async fn production_grep_multiline_overlay_mode_matrix() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    for path in ["a.rs", "changed.rs", "deleted.rs"] {
        files
            .write_file(id, path, b"head\nneedle\nvalue\ntail", None)
            .await?;
    }
    files.write_file(id, "none.rs", b"nothing", None).await?;
    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "changed.rs".into(),
                    StagedEntry::Modified {
                        content: Arc::from(&b"needle\nvalue"[..]),
                        base_sha256: "base".into(),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "created.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle\nvalue"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "deleted.rs".into(),
                    StagedEntry::Deleted {
                        base_sha256: "sha256:test".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };
    for mode in [
        GrepMode::Matches,
        GrepMode::FilesWithMatches,
        GrepMode::FilesWithoutMatch,
        GrepMode::Count,
        GrepMode::CountMatches,
        GrepMode::Files,
    ] {
        let mut req = request(
            id,
            None,
            (mode != GrepMode::Files).then_some("needle\\nvalue"),
        );
        req.mode = mode;
        req.fixed_strings = false;
        req.multiline = true;
        req.only_matching = true;
        req.stats = true;
        let result = grep(&files, &overlay, req).await?;
        let paths: Vec<&str> = if mode == GrepMode::Matches {
            assert_eq!(
                result
                    .matches
                    .iter()
                    .map(|m| (m.line, m.column))
                    .collect::<Vec<_>>(),
                vec![(2, 1), (1, 1), (1, 1)]
            );
            assert!(result.matches.iter().all(|m| m.text == "needle\nvalue"));
            result.matches.iter().map(|m| m.path.as_str()).collect()
        } else {
            result.files.iter().map(|m| m.path.as_str()).collect()
        };
        let expected = match mode {
            GrepMode::FilesWithoutMatch => vec!["none.rs"],
            GrepMode::Files => vec!["a.rs", "changed.rs", "created.rs", "none.rs"],
            _ => vec!["a.rs", "changed.rs", "created.rs"],
        };
        assert_eq!(paths, expected, "mode={mode:?}");
        if mode == GrepMode::Count {
            assert!(result.files.iter().all(|f| f.match_count == Some(1)));
        }
        if mode == GrepMode::CountMatches {
            assert!(result.files.iter().all(|f| f.occurrence_count == Some(1)));
        }
        if mode != GrepMode::Files {
            assert_eq!(result.stats.unwrap().overlay_files_scanned, 2);
        }
    }
    cleanup(&pool, &files, &[id]).await
}

/// Assert representative type, depth and size interactions with exact scan statistics.
/// Xác nhận tương tác type, depth và size đại diện với thống kê scan chính xác.
#[tokio::test]
async fn production_grep_created_filter_interactions() -> TestResult {
    let settings = Settings::from_env()?;
    let pool = create_pool(&settings.database).await?;
    run_migrations(&pool).await?;
    let files = FileService::new(pool.clone());
    let id = project(&pool, &files).await?;
    files.write_file(id, "src/lib.rs", b"needle", None).await?;
    files
        .write_file(id, "src/deep/nested.rs", b"needle", None)
        .await?;
    let overlay = MockOverlay {
        snapshot: OverlaySnapshot {
            workspace_id: Some("workspace-test".into()),
            entries: HashMap::from([
                (
                    "src/new.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "docs/new.md".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "config/new.json".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "config/new.unknownext".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
                (
                    "src/oversize.rs".into(),
                    StagedEntry::Created {
                        content: Arc::from(&b"needle!"[..]),
                        staged_sha256: "new".into(),
                    },
                ),
            ]),
        },
        observed_workspace: Arc::new(Mutex::new(None)),
    };
    let mut req = request(id, None, Some("needle"));
    req.file_type = vec!["rust".into(), "markdown".into(), "json".into()];
    req.type_not = vec!["markdown".into()];
    req.max_filesize = Some(6);
    req.stats = true;
    let result = grep(&files, &overlay, req).await?;
    assert_eq!(
        result
            .matches
            .iter()
            .map(|m| m.path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "config/new.json",
            "src/deep/nested.rs",
            "src/lib.rs",
            "src/new.rs"
        ]
    );
    let stats = result.stats.unwrap();
    assert_eq!(stats.files_scanned, 4);
    assert_eq!(stats.bytes_searched, 24);
    assert_eq!(stats.overlay_files_scanned, 2);
    for (depth, expected) in [
        (1, vec!["src/lib.rs", "src/new.rs"]),
        (2, vec!["src/deep/nested.rs", "src/lib.rs", "src/new.rs"]),
        (32, vec!["src/deep/nested.rs", "src/lib.rs", "src/new.rs"]),
    ] {
        let mut req = request(id, None, Some("needle"));
        req.file_type = vec!["rust".into()];
        req.max_depth = Some(depth);
        req.max_filesize = Some(6);
        req.paths = vec!["src".into(), "src/lib.rs".into()];
        req.stats = true;
        let result = grep(&files, &overlay, req).await?;
        assert_eq!(
            result
                .matches
                .iter()
                .map(|m| m.path.as_str())
                .collect::<Vec<_>>(),
            expected,
            "depth={depth}"
        );
        assert_eq!(
            result.stats.unwrap().bytes_searched,
            expected.len() as u64 * 6
        );
    }
    let mut invalid = request(id, None, Some("needle"));
    invalid.file_type = vec!["no_such_language".into()];
    assert!(matches!(
        grep(&files, &overlay, invalid).await,
        Err(CodeGrepError::InvalidFileType(_))
    ));
    cleanup(&pool, &files, &[id]).await
}
