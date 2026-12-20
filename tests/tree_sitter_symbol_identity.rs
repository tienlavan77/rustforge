//! Regression coverage for parser symbol identity and transactional re-indexing.
//! Regression identity symbol parser và re-index qua transaction.

use forgerust::modules::code_index::parser_registry::ParserRegistry;
use std::collections::BTreeSet;

/// Keep constructors and same-name methods in distinct classes and test callbacks.
/// Giữ constructor và method cùng tên ở class và callback test khác nhau.
#[test]
fn constructors_and_nested_declarations_have_unique_keys() {
    let source = br#"
class First { constructor() {} save() {} }
class Second { constructor() {} save() {} get value() { return 1; } set value(v) {} }
describe("one", () => { class Mock { constructor() {} } function helper() {} });
describe("two", () => { class Mock { constructor() {} } function helper() {} });
"#;
    let registry = ParserRegistry::with_supported_languages();
    for path in [
        "notification-form.test.js",
        "fixture.jsx",
        "fixture.ts",
        "fixture.tsx",
    ] {
        let result = registry.parse(path, source).unwrap();
        let keys: BTreeSet<_> = result.symbols.iter().map(|s| &s.symbol_key).collect();
        assert_eq!(keys.len(), result.symbols.len(), "{path}");
        assert_eq!(
            result
                .symbols
                .iter()
                .filter(|s| s.name == "constructor")
                .count(),
            4
        );
        let again = registry.parse(path, source).unwrap();
        assert_eq!(
            result
                .symbols
                .iter()
                .map(|s| &s.symbol_key)
                .collect::<Vec<_>>(),
            again
                .symbols
                .iter()
                .map(|s| &s.symbol_key)
                .collect::<Vec<_>>()
        );
        assert!(keys.iter().any(|key| key.ends_with("::First::constructor")));
        assert!(
            keys.iter()
                .any(|key| key.ends_with("::Second::constructor"))
        );
    }
}

/// Preserve cfg alternatives and block-local Rust declarations instead of merging them.
/// Giữ các nhánh cfg và khai báo Rust cục bộ thay vì gộp các symbol cùng tên.
#[test]
fn rust_cfg_and_block_declarations_have_unique_keys() {
    let source = br#"
#[cfg(feature = "one")] fn login() {}
#[cfg(not(feature = "one"))] fn login() {}
struct Auth;
impl Auth {
    #[cfg(feature = "one")] fn login() {}
    #[cfg(not(feature = "one"))] fn login() {}
}
fn outer() {
    { fn login() {} }
    { fn login() {} }
}
fn unique() {}
"#;
    let registry = ParserRegistry::with_supported_languages();
    let parsed = registry
        .parse("server/src/modules/auth.rs", source)
        .unwrap();
    let keys: Vec<_> = parsed.symbols.iter().map(|s| &s.symbol_key).collect();
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len());
    assert_eq!(
        parsed.symbols.iter().filter(|s| s.name == "login").count(),
        6
    );
    assert!(
        keys.iter()
            .any(|key| key.as_str() == "server/src/modules/auth.rs::unique")
    );
    let repeated = registry
        .parse("server/src/modules/auth.rs", source)
        .unwrap();
    assert_eq!(
        keys,
        repeated
            .symbols
            .iter()
            .map(|s| &s.symbol_key)
            .collect::<Vec<_>>()
    );
}

mod support {
    pub mod mcp_http;
}

/// Persist multiple constructors through the production transaction on a disposable schema.
/// Lưu nhiều constructor qua transaction production trên schema disposable.
#[tokio::test]
async fn duplicate_constructors_persist_and_reindex() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, index_repository::replace_file, scope::CodeIndexScope,
    };
    use futures_util::FutureExt;
    let fixture = support::mcp_http::Fixture::isolated().await;
    let pool = &fixture.state.db;
    let result = std::panic::AssertUnwindSafe(async {
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES ('symbol-fixture','symbol-fixture','/unused-symbol-fixture',0,'stopped')")
            .execute(pool).await.unwrap().last_insert_id();
        let scope = CodeIndexScope::new(id).unwrap();
        for source in [
            b"class A { constructor() {} } class B { constructor() {} }".as_slice(),
            b"class A { constructor() { return; } } class B { constructor() {} }".as_slice(),
        ] {
            let parsed = parse_scanned_file(
                &ParserRegistry::with_supported_languages(),
                "ui/lib/components/notification-form.test.js",
                forgerust::modules::files::checksum::calculate(source),source,
            ).unwrap();
            replace_file(scope,pool,&parsed).await.unwrap();
            replace_file(scope,pool,&parsed).await.unwrap();
            let (total,unique): (i64,i64) = sqlx::query_as(
                "SELECT COUNT(*),COUNT(DISTINCT symbol_key) FROM code_index_symbols WHERE project_id=?"
            ).bind(id).fetch_one(pool).await.unwrap();
            assert_eq!((total,unique),(4,4));
            let constructors: i64=sqlx::query_scalar(
                "SELECT COUNT(*) FROM code_index_symbols WHERE project_id=? AND name='constructor'"
            ).bind(id).fetch_one(pool).await.unwrap();
            assert_eq!(constructors,2);
        }
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Persist cfg-alternative Rust declarations and replace them idempotently in isolation.
/// Lưu khai báo Rust ở nhánh cfg và thay thế lặp an toàn trên schema riêng.
#[tokio::test]
async fn rust_cfg_declarations_persist_and_reindex() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, index_repository::replace_file, scope::CodeIndexScope,
    };
    use futures_util::FutureExt;
    let fixture = support::mcp_http::Fixture::isolated().await;
    let pool = &fixture.state.db;
    let result = std::panic::AssertUnwindSafe(async {
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES ('rust-symbol-fixture','rust-symbol-fixture','/unused-rust-symbol-fixture',0,'stopped')")
            .execute(pool).await.unwrap().last_insert_id();
        let scope = CodeIndexScope::new(id).unwrap();
        for body in ["", "let _value = 1;"] {
            let source = format!(
                "#[cfg(feature = \"one\")] fn login() {{ {body} }}\n#[cfg(not(feature = \"one\"))] fn login() {{}}\nstruct Auth; impl Auth {{ #[cfg(feature = \"one\")] fn login() {{}} #[cfg(not(feature = \"one\"))] fn login() {{}} }}"
            );
            let parsed = parse_scanned_file(
                &ParserRegistry::with_supported_languages(), "server/src/modules/auth.rs",
                forgerust::modules::files::checksum::calculate(source.as_bytes()), source.as_bytes(),
            ).unwrap();
            replace_file(scope, pool, &parsed).await.unwrap();
            replace_file(scope, pool, &parsed).await.unwrap();
            let (total, unique): (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*),COUNT(DISTINCT symbol_key) FROM code_index_symbols WHERE project_id=?"
            ).bind(id).fetch_one(pool).await.unwrap();
            assert_eq!((total, unique), (5, 5));
            let logins: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM code_index_symbols WHERE project_id=? AND name='login'"
            ).bind(id).fetch_one(pool).await.unwrap();
            assert_eq!(logins, 4);
        }
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Reproduce Login/login collision under legacy collation and verify migration plus re-index.
/// Tái hiện xung đột Login/login trên collation cũ và xác minh migration cùng re-index.
#[tokio::test]
async fn rust_case_distinct_symbols_migrate_and_reindex() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, index_repository::replace_file, scope::CodeIndexScope,
    };
    use futures_util::FutureExt;
    let fixture = support::mcp_http::Fixture::isolated().await;
    let pool = &fixture.state.db;
    let result = std::panic::AssertUnwindSafe(async {
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES ('rust-case-fixture','rust-case-fixture','/unused-rust-case-fixture',0,'stopped')")
            .execute(pool).await.unwrap().last_insert_id();
        let scope = CodeIndexScope::new(id).unwrap();
        let source = b"pub struct Login {} pub async fn login() {} pub struct Register {} pub async fn register() {}";
        let parsed = parse_scanned_file(
            &ParserRegistry::with_supported_languages(), "server/src/modules/auth.rs",
            forgerust::modules::files::checksum::calculate(source), source,
        ).unwrap();
        // Only the disposable fixture is switched back to the legacy schema for reproduction.
        // Chỉ schema fixture disposable được đổi về schema cũ để tái hiện lỗi.
        sqlx::query("ALTER TABLE code_index_symbols MODIFY symbol_key VARCHAR(512) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL")
            .execute(pool).await.unwrap();
        let error = replace_file(scope, pool, &parsed).await.unwrap_err();
        assert!(error.to_string().contains("1062"), "{error}");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM code_index_symbols WHERE project_id=?")
            .bind(id).fetch_one(pool).await.unwrap();
        assert_eq!(count, 0, "failed replacement must roll back");
        sqlx::raw_sql(include_str!("../migrations/20261213000200_case_sensitive_symbol_keys.up.sql"))
            .execute(pool).await.unwrap();
        for source in [
            source.as_slice(),
            b"pub struct Login {} pub async fn login() { let _v = 1; } pub struct Register {} pub async fn register() {}".as_slice(),
        ] {
            let parsed = parse_scanned_file(
                &ParserRegistry::with_supported_languages(), "server/src/modules/auth.rs",
                forgerust::modules::files::checksum::calculate(source), source,
            ).unwrap();
            replace_file(scope, pool, &parsed).await.unwrap();
            replace_file(scope, pool, &parsed).await.unwrap();
            let keys: Vec<String> = sqlx::query_scalar(
                "SELECT symbol_key FROM code_index_symbols WHERE project_id=? ORDER BY BINARY symbol_key"
            ).bind(id).fetch_all(pool).await.unwrap();
            assert_eq!(keys, ["Login", "Register", "login", "register"].map(|name| format!("server/src/modules/auth.rs::{name}")));
        }
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Preserve repeated selector occurrences at top level and inside media/layer rules.
/// Giữ các selector lặp ở top level và trong rule media/layer.
#[tokio::test]
async fn repeated_css_selectors_persist_and_reindex() {
    use forgerust::modules::code_index::{
        file_scanner::parse_scanned_file, index_repository::replace_file, scope::CodeIndexScope,
    };
    use futures_util::FutureExt;
    let fixture = support::mcp_http::Fixture::isolated().await;
    let pool = &fixture.state.db;
    let result = std::panic::AssertUnwindSafe(async {
        let id = sqlx::query("INSERT INTO projects(name,slug,root_path,is_active,status) VALUES ('css-fixture','css-fixture','/unused-css-fixture',0,'stopped')")
            .execute(pool).await.unwrap().last_insert_id();
        let scope = CodeIndexScope::new(id).unwrap();
        for source in [
            b"*, *::before, *::after { box-sizing: border-box; }\n*, *::before, *::after { margin: 0; }\n@media (min-width: 1px) { *, *::before, *::after { padding: 0; } }\n@layer base { *, *::before, *::after { color: red; } }".as_slice(),
            b"*, *::before, *::after { box-sizing: inherit; }\n*, *::before, *::after { margin: 0; }\n@media (min-width: 1px) { *, *::before, *::after { padding: 0; } }\n@layer base { *, *::before, *::after { color: blue; } }".as_slice(),
        ] {
            let registry = ParserRegistry::with_supported_languages();
            let parsed = parse_scanned_file(&registry,"ui/lib/styles/theme.css",
                forgerust::modules::files::checksum::calculate(source),source).unwrap();
            let again = registry.parse("ui/lib/styles/theme.css",source).unwrap();
            let keys: Vec<_> = parsed.parse_result.symbols.iter().map(|s| &s.symbol_key).collect();
            assert_eq!(keys,again.symbols.iter().map(|s| &s.symbol_key).collect::<Vec<_>>());
            assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(),4);
            replace_file(scope,pool,&parsed).await.unwrap();
            replace_file(scope,pool,&parsed).await.unwrap();
            let (total,unique): (i64,i64)=sqlx::query_as(
                "SELECT COUNT(*),COUNT(DISTINCT symbol_key) FROM code_index_symbols WHERE project_id=?"
            ).bind(id).fetch_one(pool).await.unwrap();
            assert_eq!((total,unique),(4,4));
        }
    }).catch_unwind().await;
    fixture.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
