//! Tree-sitter CSS parser for stylesheet rule indexing.
//! Parser CSS bằng Tree-sitter cho việc index các rule stylesheet.

use tree_sitter::{Language, Node, Parser};

use crate::modules::code_index::{
    error::CodeIndexError,
    model::{ParseResult, SymbolIndex},
    parser::LanguageParser,
};

/// Parser implementation for CSS stylesheets.
/// Implementation parser cho stylesheet CSS.
#[derive(Debug, Default)]
pub struct CssParser;

impl LanguageParser for CssParser {
    /// Return the canonical CSS language identifier.
    /// Trả về định danh ngôn ngữ CSS chuẩn.
    fn language(&self) -> &'static str {
        "css"
    }

    /// Check whether a path has a CSS extension.
    /// Kiểm tra path có extension CSS hay không.
    fn supports(&self, path: &str) -> bool {
        path.ends_with(".css")
    }

    /// Parse CSS rule sets and expose selectors as index symbols.
    /// Parse CSS rule set và expose selector thành symbol index.
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, CodeIndexError> {
        let mut parser = Parser::new();
        let language: Language = tree_sitter_css::LANGUAGE.into();
        parser
            .set_language(&language)
            .map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?;
        let tree = parser.parse(source, None).ok_or_else(|| {
            CodeIndexError::InvalidSource("Tree-sitter returned no CSS syntax tree".into())
        })?;
        let mut symbols = Vec::new();
        collect_rules(tree.root_node(), path, source, &mut symbols);
        Ok(ParseResult {
            file_summary: None,
            symbols,
            imports: collect_css_imports(tree.root_node(), source),
            calls: Vec::new(),
            references: Vec::new(),
            dependencies: collect_css_imports(tree.root_node(), source),
            tests: Vec::new(),
            scopes: Vec::new(),
            bindings: Vec::new(),
        })
    }
}

/// Extract CSS `@import` rules as stylesheet dependencies only.
/// Trích xuất rule `@import` CSS chỉ như dependency stylesheet.
fn collect_css_imports(
    node: Node<'_>,
    source: &[u8],
) -> Vec<crate::modules::code_index::model::GraphEdge> {
    let mut edges = Vec::new();
    if node.kind() == "import_statement" || node.kind() == "at_import_statement" {
        if let Ok(text) = node.utf8_text(source) {
            let target = text
                .trim()
                .trim_start_matches("@import")
                .trim()
                .trim_matches(['"', '\'', ';'])
                .to_string();
            if !target.is_empty() {
                edges.push(crate::modules::code_index::model::GraphEdge {
                    name: target.clone(),
                    target: Some(target),
                    line: Some(node.start_position().row as u32 + 1),
                    kind: "css_import".into(),
                });
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        edges.extend(collect_css_imports(child, source));
    }
    edges
}

/// Preserve each CSS rule occurrence, including repeated selectors in cascade and nested at-rules.
/// Giữ từng rule CSS, gồm selector lặp trong cascade và at-rule lồng nhau.
fn collect_rules(node: Node<'_>, path: &str, source: &[u8], symbols: &mut Vec<SymbolIndex>) {
    if node.kind() == "rule_set" {
        if let Some(selector) = node
            .child_by_field_name("selectors")
            .or_else(|| node.named_child(0))
        {
            let name = selector
                .utf8_text(source)
                .unwrap_or("<selector>")
                .trim()
                .to_string();
            let base = format!("{path}::{name}");
            let symbol_key = if symbols.iter().any(|s| s.symbol_key == base) {
                format!("{base}@{}", node.start_byte())
            } else {
                base
            };
            symbols.push(SymbolIndex {
                project_id: 0,
                file_id: 0,
                symbol_key,
                name: name.clone(),
                kind: "css_rule".into(),
                start_line: Some(node.start_position().row as u32 + 1),
                end_line: Some(node.end_position().row as u32 + 1),
                summary: None,
                signature: Some(name),
                content_sha256: None,
            });
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_rules(child, path, source, symbols);
    }
}
