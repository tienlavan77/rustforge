//! Tree-sitter parser adapters for JavaScript-family and PHP source files.
//! Adapter parser Tree-sitter cho source JavaScript-family và PHP.

use tree_sitter::{Language, Node, Parser};

use crate::modules::code_index::{
    documentation,
    error::CodeIndexError,
    model::{GraphEdge, ParseResult, SymbolIndex},
    parser::LanguageParser,
};

/// A Tree-sitter language adapter with extension-based support.
/// Adapter ngôn ngữ Tree-sitter với kiểm tra theo extension.
pub struct TreeSitterParser {
    language_name: &'static str,
    extensions: &'static [&'static str],
    language: Language,
}

impl TreeSitterParser {
    /// Create a parser adapter for one Tree-sitter grammar.
    /// Tạo adapter parser cho một grammar Tree-sitter.
    pub fn new(
        language_name: &'static str,
        extensions: &'static [&'static str],
        language: Language,
    ) -> Self {
        Self {
            language_name,
            extensions,
            language,
        }
    }

    /// Create the JavaScript parser for `.js` files.
    /// Tạo parser JavaScript cho file `.js`.
    pub fn javascript() -> Self {
        Self::new(
            "javascript",
            &["js", "mjs", "cjs"],
            tree_sitter_javascript::LANGUAGE.into(),
        )
    }

    /// Create the JSX parser using the JavaScript JSX grammar.
    /// Tạo parser JSX dùng grammar JSX của JavaScript.
    pub fn jsx() -> Self {
        Self::new("jsx", &["jsx"], tree_sitter_javascript::LANGUAGE.into())
    }

    /// Create the TypeScript parser for `.ts` files.
    /// Tạo parser TypeScript cho file `.ts`.
    pub fn typescript() -> Self {
        Self::new(
            "typescript",
            &["ts"],
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        )
    }

    /// Create the TSX parser for `.tsx` files.
    /// Tạo parser TSX cho file `.tsx`.
    pub fn tsx() -> Self {
        Self::new("tsx", &["tsx"], tree_sitter_typescript::LANGUAGE_TSX.into())
    }

    /// Create the PHP parser for `.php` files.
    /// Tạo parser PHP cho file `.php`.
    pub fn php() -> Self {
        Self::new("php", &["php"], tree_sitter_php::LANGUAGE_PHP.into())
    }
}

impl LanguageParser for TreeSitterParser {
    /// Return the canonical language identifier.
    /// Trả về định danh ngôn ngữ chuẩn.
    fn language(&self) -> &'static str {
        self.language_name
    }

    /// Check whether the parser supports a project-relative extension.
    /// Kiểm tra parser có hỗ trợ extension của relative path hay không.
    fn supports(&self, path: &str) -> bool {
        self.extensions
            .iter()
            .any(|extension| path.ends_with(&format!(".{extension}")))
    }

    /// Parse declarations and documentation comments with Tree-sitter.
    /// Parse declaration và documentation comment bằng Tree-sitter.
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, CodeIndexError> {
        let mut parser = Parser::new();
        parser
            .set_language(&self.language)
            .map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?;
        let tree = parser.parse(source, None).ok_or_else(|| {
            CodeIndexError::InvalidSource("Tree-sitter returned no syntax tree".into())
        })?;
        let mut symbols = Vec::new();
        collect_symbols(tree.root_node(), path, source, &mut symbols);
        let mut calls = Vec::new();
        let mut references = Vec::new();
        collect_edges(tree.root_node(), source, &mut calls, &mut references);
        let mut imports = Vec::new();
        let mut bindings = Vec::new();
        collect_import_facts(tree.root_node(), source, &mut imports, &mut bindings);
        if self.language_name == "php" {
            collect_php_facts(tree.root_node(), source, &mut imports, &mut bindings);
        }
        Ok(ParseResult {
            file_summary: None,
            symbols,
            imports: imports.clone(),
            calls,
            references,
            dependencies: imports.clone(),
            tests: Vec::new(),
            scopes: Vec::new(),
            bindings,
        })
    }
}

/// Extract PHP namespace and use alias facts without resolving dynamic dispatch.
/// Trích xuất namespace và use alias PHP mà không resolve dynamic dispatch.
fn collect_php_facts(
    node: Node<'_>,
    source: &[u8],
    imports: &mut Vec<GraphEdge>,
    bindings: &mut Vec<crate::modules::code_index::model::BindingCandidate>,
) {
    if matches!(
        node.kind(),
        "namespace_definition" | "namespace_use_declaration"
    ) {
        if let Ok(text) = node.utf8_text(source) {
            let clean = text.trim().trim_end_matches(';').to_string();
            let name = clean
                .split_whitespace()
                .last()
                .unwrap_or_default()
                .to_string();
            if !name.is_empty() {
                let line = Some(node.start_position().row as u32 + 1);
                imports.push(GraphEdge {
                    name: name.clone(),
                    target: Some(name.clone()),
                    line,
                    kind: "php_namespace".into(),
                });
                bindings.push(crate::modules::code_index::model::BindingCandidate {
                    local_name: name.rsplit('\\').next().unwrap_or(&name).to_string(),
                    binding_kind: "php_use".into(),
                    target_module: Some(name),
                    target_name: None,
                    scope_hint: None,
                    line,
                });
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_php_facts(child, source, imports, bindings);
    }
}

/// Extract JavaScript/TypeScript import and require facts from AST nodes.
/// Trích xuất facts import và require JavaScript/TypeScript từ node AST.
fn collect_import_facts(
    node: Node<'_>,
    source: &[u8],
    imports: &mut Vec<GraphEdge>,
    bindings: &mut Vec<crate::modules::code_index::model::BindingCandidate>,
) {
    let is_import = node.kind() == "import_statement";
    let is_require = node.kind() == "call_expression"
        && node
            .child_by_field_name("function")
            .is_some_and(|function| function.utf8_text(source).ok() == Some("require"));
    if is_import || is_require {
        let literal = if is_import {
            node.child_by_field_name("source")
        } else {
            node.child_by_field_name("arguments").and_then(|args| {
                let mut cursor = args.walk();
                let mut children = args
                    .named_children(&mut cursor)
                    .filter(|node| !node.is_extra());
                let only = children.next()?;
                children.next().is_none().then_some(only)
            })
        };
        let module = literal
            .filter(|node| node.kind() == "string")
            .and_then(|node| node.utf8_text(source).ok())
            .filter(|text| !text.contains('\\'))
            .map(|text| text[1..text.len() - 1].to_owned());
        if let Some(module) = module {
            let line = Some(node.start_position().row as u32 + 1);
            imports.push(GraphEdge {
                name: module.clone(),
                target: Some(module.clone()),
                line,
                kind: if is_require { "require" } else { "import" }.into(),
            });
            for name in identifier_names(node, source) {
                if name != module {
                    bindings.push(crate::modules::code_index::model::BindingCandidate {
                        local_name: name,
                        binding_kind: if is_require { "require" } else { "import" }.into(),
                        target_module: Some(module.clone()),
                        target_name: None,
                        scope_hint: None,
                        line,
                    });
                }
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_import_facts(child, source, imports, bindings);
    }
}

/// Collect identifier names used by an import clause without inventing targets.
/// Thu thập tên identifier trong import clause mà không đoán target.
fn identifier_names(node: Node<'_>, source: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    collect_identifier_names(node, source, &mut names);
    names.sort();
    names.dedup();
    names
}

/// Recursively collect identifier nodes from one import AST subtree.
/// Đệ quy thu thập node identifier từ một subtree import AST.
fn collect_identifier_names(node: Node<'_>, source: &[u8], names: &mut Vec<String>) {
    if matches!(
        node.kind(),
        "identifier" | "shorthand_property_identifier_pattern"
    ) {
        if let Ok(name) = node.utf8_text(source) {
            names.push(name.to_string());
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_identifier_names(child, source, names);
    }
}

/// Collect call and identifier candidates with exact Tree-sitter line positions.
/// Thu thập candidate call và identifier cùng vị trí dòng chính xác từ Tree-sitter.
fn collect_edges(
    node: Node<'_>,
    source: &[u8],
    calls: &mut Vec<GraphEdge>,
    references: &mut Vec<GraphEdge>,
) {
    if node.kind() == "call_expression" {
        if let Some(function) = node.child_by_field_name("function") {
            if let Ok(name) = function.utf8_text(source) {
                calls.push(GraphEdge {
                    name: name.rsplit(['.', ':']).next().unwrap_or(name).to_string(),
                    target: Some(name.to_string()),
                    line: Some(node.start_position().row as u32 + 1),
                    kind: "call".into(),
                });
            }
        }
    } else if matches!(node.kind(), "identifier" | "property_identifier")
        && node.parent().is_some_and(is_reference_context)
    {
        if let Ok(name) = node.utf8_text(source) {
            references.push(GraphEdge {
                name: name.to_string(),
                target: Some(name.to_string()),
                line: Some(node.start_position().row as u32 + 1),
                kind: "reference".into(),
            });
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_edges(child, source, calls, references);
    }
}

/// Keep identifiers that occur in executable expressions and exclude declarations/imports.
/// Giữ identifier trong expression thực thi và loại declaration/import.
fn is_reference_context(node: Node<'_>) -> bool {
    !matches!(
        node.kind(),
        "function_declaration"
            | "function_definition"
            | "method_definition"
            | "method_declaration"
            | "class_declaration"
            | "class_definition"
            | "import_statement"
            | "export_statement"
            | "variable_declarator"
            | "formal_parameters"
    )
}

/// Recursively collect named declaration nodes as index symbols.
/// Đệ quy thu thập node declaration có tên thành symbol index.
fn collect_symbols(node: Node<'_>, path: &str, source: &[u8], symbols: &mut Vec<SymbolIndex>) {
    let kind = node.kind();
    let symbol_kind = match kind {
        "function_declaration"
        | "function_definition"
        | "method_definition"
        | "method_declaration" => Some("function"),
        "class_declaration" | "class_definition" => Some("class"),
        "interface_declaration" | "trait_declaration" => Some("interface"),
        "lexical_declaration" | "variable_declaration" | "const_element" => Some("constant"),
        _ => None,
    };
    if let Some(symbol_kind) = symbol_kind {
        if let Some(name) = node
            .child_by_field_name("name")
            .or_else(|| node.child_by_field_name("declarator"))
        {
            let name = name.utf8_text(source).unwrap_or("<anonymous>").to_string();
            let mut symbol_key = scoped_symbol_key(node, path, &name, source);
            // Preserve overloads, accessors and legal duplicate declarations without dropping evidence.
            // Giữ overload, accessor và declaration trùng hợp lệ, không bỏ evidence.
            if symbols.iter().any(|symbol| symbol.symbol_key == symbol_key) {
                symbol_key.push_str(&format!("@{}", node.start_byte()));
            }
            symbols.push(SymbolIndex {
                project_id: 0,
                file_id: 0,
                symbol_key,
                name,
                kind: symbol_kind.to_string(),
                start_line: Some(node.start_position().row as u32 + 1),
                end_line: Some(node.end_position().row as u32 + 1),
                summary: preceding_comment(node, source),
                signature: None,
                content_sha256: None,
            });
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_symbols(child, path, source, symbols);
    }
}

/// Derive identity from lexical AST owners, including anonymous blocks and callable scopes.
/// Suy identity từ owner AST lexical, gồm block và scope callable vô danh.
fn scoped_symbol_key(node: Node<'_>, path: &str, name: &str, source: &[u8]) -> String {
    let mut owners = Vec::new();
    let mut parent = node.parent();
    while let Some(owner) = parent {
        if matches!(
            owner.kind(),
            "class_declaration"
                | "class_definition"
                | "class"
                | "function_declaration"
                | "function_definition"
                | "function_expression"
                | "arrow_function"
                | "method_definition"
                | "method_declaration"
                | "namespace_definition"
                | "internal_module"
                | "statement_block"
        ) {
            let label = owner
                .child_by_field_name("name")
                .and_then(|n| n.utf8_text(source).ok())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("<{}@{}>", owner.kind(), owner.start_byte()));
            owners.push(label);
        }
        parent = owner.parent();
    }
    owners.reverse();
    owners.push(name.to_owned());
    format!("{path}::{}", owners.join("::"))
}

/// Extract the nearest preceding comment as a bilingual symbol summary.
/// Trích xuất comment gần nhất phía trước làm summary symbol song ngữ.
fn preceding_comment(node: Node<'_>, source: &[u8]) -> Option<String> {
    let previous = node.prev_sibling()?;
    if previous.kind().contains("comment") {
        return documentation::from_comment(previous.utf8_text(source).ok());
    }
    None
}
