//! Tests for checksum, excerpt parsing, and project-root path confinement.
//! Kiểm thử checksum, parse excerpt và giới hạn đường dẫn trong project root.

use forgerust::modules::code_index::{
    documentation,
    model::{ResolutionConfidence, ResolutionStatus},
    parser::LanguageParser,
    parser_registry::ParserRegistry,
    parsers::css::CssParser,
    parsers::{rust::RustParser, tree_sitter::TreeSitterParser},
    scope::CodeIndexScope,
};
use forgerust::modules::files::{checksum, excerpt, path_policy};
use std::{fs, path::PathBuf};
use uuid::Uuid;

/// Verify that checksum output is stable and uses the SHA-256 prefix.
/// Kiểm tra checksum ổn định và có prefix SHA-256.
#[test]
fn checksum_is_stable() {
    assert_eq!(checksum::calculate(b"hello"), checksum::calculate(b"hello"));
    assert!(checksum::calculate(b"hello").starts_with("sha256:"));
}

/// Verify that excerpt parser ignores comments and blank lines.
/// Kiểm tra parser excerpt bỏ qua comment và dòng trống.
#[test]
fn excerpt_parser_ignores_comments() {
    let patterns = excerpt::parse("# comment\n.env\n\nconfig/local.toml\n").unwrap();
    assert_eq!(patterns.len(), 2);
    assert_eq!(patterns[0].pattern, ".env");
}

/// Reject absolute and parent-traversal paths before filesystem access.
/// Từ chối absolute path và traversal trước khi truy cập filesystem.
#[test]
fn path_policy_rejects_escape_attempts() {
    let root = PathBuf::from("/tmp").join(format!("forgerust-file-policy-{}", Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    assert!(path_policy::resolve(&root, "/etc/passwd").is_err());
    assert!(path_policy::resolve(&root, "../outside.txt").is_err());
    fs::remove_dir(root).unwrap();
}

/// Verify documentation summaries are normalized without inventing content.
/// Kiểm tra summary documentation được chuẩn hóa mà không tự tạo nội dung.
#[test]
fn documentation_summary_preserves_bilingual_comments() {
    let summary = documentation::from_comment(Some("/// Read source.\n/// Đọc source."));
    assert_eq!(summary.as_deref(), Some("/// Read source. /// Đọc source."));
    assert_eq!(documentation::from_comment(None), None);
}

/// Verify code index scopes reject zero and preserve a fixed project ID.
/// Kiểm tra code index scope từ chối zero và giữ project ID cố định.
#[test]
fn code_index_scope_is_project_scoped() {
    assert!(CodeIndexScope::new(0).is_err());
    assert_eq!(CodeIndexScope::new(3).unwrap().project_id(), 3);
}

/// Verify the Rust parser extracts documented symbols without inventing summaries.
/// Kiểm tra parser Rust lấy symbol có documentation mà không tự tạo summary.
#[test]
fn rust_parser_extracts_documented_function() {
    let source = b"//! Module summary.\n/// Do work.\n/// Lam viec.\npub fn work() {}";
    let result = RustParser.parse("src/lib.rs", source).unwrap();
    assert_eq!(result.file_summary.as_deref(), Some("Module summary."));
    assert_eq!(result.symbols[0].name, "work");
    assert_eq!(
        result.symbols[0].summary.as_deref(),
        Some("Do work. Lam viec.")
    );
}

/// Verify JavaScript, JSX, TypeScript, TSX, and PHP parser adapters parse declarations.
/// Kiểm tra adapter parser JavaScript, JSX, TypeScript, TSX và PHP parse được declaration.
#[test]
fn tree_sitter_parsers_support_declared_languages() {
    let registry = ParserRegistry::with_supported_languages();
    for (path, source) in [
        ("src/app.js", b"function app() {}".as_slice()),
        ("src/app.jsx", b"function App() {}".as_slice()),
        ("src/app.ts", b"function app(): void {}".as_slice()),
        (
            "src/app.tsx",
            b"function App() { return <div />; }".as_slice(),
        ),
        ("src/app.php", b"<?php function app() {}".as_slice()),
    ] {
        let result = registry.parse(path, source).expect(path);
        assert!(!result.symbols.is_empty(), "no symbols for {path}");
    }
    assert!(TreeSitterParser::javascript().supports("src/app.js"));
    let css = CssParser
        .parse("styles/app.css", b".app { color: red; }")
        .unwrap();
    assert!(!css.symbols.is_empty());
}

/// Verify JavaScript AST imports produce module and local binding facts.
/// Kiểm tra import AST JavaScript tạo module và binding cục bộ.
#[test]
fn tree_sitter_extracts_javascript_import_bindings() {
    let parser = TreeSitterParser::javascript();
    let result = parser
        .parse(
            "src/app.js",
            b"import { run as execute } from './service.js';\nexecute();",
        )
        .unwrap();
    assert_eq!(result.imports.len(), 1);
    assert_eq!(result.imports[0].target.as_deref(), Some("./service.js"));
    assert!(
        result
            .bindings
            .iter()
            .any(|binding| binding.local_name == "execute")
    );
}

/// Verify PHP namespace/use facts remain candidates without dynamic target guessing.
/// Kiểm tra facts namespace/use PHP vẫn là candidate và không đoán target động.
#[test]
fn tree_sitter_extracts_php_namespace_facts() {
    let parser = TreeSitterParser::php();
    let result = parser
        .parse(
            "src/Auth.php",
            b"<?php namespace App\\Auth; use App\\User as User;",
        )
        .unwrap();
    assert!(
        result
            .imports
            .iter()
            .any(|edge| edge.kind == "php_namespace")
    );
    assert!(
        result
            .bindings
            .iter()
            .any(|binding| binding.binding_kind == "php_use")
    );
}

/// Verify CSS imports become stylesheet dependencies, not application calls.
/// Kiểm tra CSS import thành dependency stylesheet, không thành application call.
#[test]
fn css_import_is_a_dependency_candidate() {
    let result = CssParser
        .parse("styles/app.css", b"@import \"base.css\"; .app {} ")
        .unwrap();
    assert!(
        result
            .dependencies
            .iter()
            .any(|edge| edge.kind == "css_import")
    );
    assert!(result.calls.is_empty());
}

/// Verify resolution status and confidence contracts are explicit and comparable.
/// Kiểm tra contract status và confidence resolution rõ ràng, có thể so sánh.
#[test]
fn resolution_contract_covers_hardening_states() {
    assert_ne!(ResolutionStatus::Resolved, ResolutionStatus::Ambiguous);
    assert_ne!(ResolutionStatus::Stale, ResolutionStatus::Unresolved);
    assert_eq!(ResolutionConfidence::High, ResolutionConfidence::High);
}

/// Verify parser output exposes a graph import edge for Rust use declarations.
/// Kiểm tra parser tạo graph import edge cho khai báo use của Rust.
#[test]
fn rust_parser_extracts_import_edges() {
    let result = RustParser
        .parse("src/lib.rs", b"use crate::auth::service;\nfn main() {}")
        .unwrap();
    assert_eq!(result.imports.len(), 1);
    assert_eq!(result.imports[0].kind, "use");
}
