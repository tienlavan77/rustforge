//! Conservative Rust parser for documented symbols and source line ranges.
//! Parser Rust thận trọng cho symbol có documentation và phạm vi dòng source.

use std::collections::{BTreeMap, BTreeSet};

use quote::ToTokens;
use syn::{Attribute, Expr, Item, ItemUse, spanned::Spanned, visit::Visit};

use crate::modules::code_index::{
    documentation,
    error::CodeIndexError,
    model::{BindingCandidate, GraphEdge, ParseResult, ScopeCandidate, SymbolIndex, TestCandidate},
    parser::LanguageParser,
};

/// Parser implementation for Rust source files.
/// Implementation parser cho file source Rust.
#[derive(Debug, Default)]
pub struct RustParser;

impl LanguageParser for RustParser {
    /// Return the canonical Rust language identifier.
    /// Trả về định danh ngôn ngữ Rust chuẩn.
    fn language(&self) -> &'static str {
        "rust"
    }

    /// Check whether a path has a Rust source extension.
    /// Kiểm tra path có extension source Rust hay không.
    fn supports(&self, path: &str) -> bool {
        path.ends_with(".rs")
    }

    /// Parse Rust syntax and extract documented symbols without inventing summaries.
    /// Parse cú pháp Rust và lấy symbol có documentation mà không tự tạo summary.
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, CodeIndexError> {
        let text = std::str::from_utf8(source)
            .map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?;
        let file = syn::parse_file(text)
            .map_err(|error| CodeIndexError::InvalidSource(error.to_string()))?;
        let mut visitor = RustVisitor {
            path,
            symbols: Vec::new(),
            calls: Vec::new(),
            references: Vec::new(),
            scopes: Vec::new(),
            bindings: Vec::new(),
            imports: Vec::new(),
            parents: Vec::new(),
            aliases: module_aliases(&file.items),
            receiver_types: BTreeMap::new(),
            shadowed: BTreeSet::new(),
        };
        visitor.visit_file(&file);
        disambiguate_declarations(&mut visitor.symbols);

        let tests = file.items.iter().filter_map(test_candidate).collect();
        Ok(ParseResult {
            file_summary: doc_summary(&file.attrs),
            symbols: visitor.symbols,
            imports: visitor.imports,
            calls: visitor.calls,
            references: visitor.references,
            dependencies: Vec::new(),
            tests,
            scopes: visitor.scopes,
            bindings: visitor.bindings,
        })
    }
}

/// Give repeated Rust declarations distinct keys while preserving every source occurrence.
/// Cấp key riêng cho khai báo Rust lặp và giữ đầy đủ từng vị trí source.
/// Syntax parsing includes all cfg branches; a shared name is not proof of one declaration.
/// Parse cú pháp bao gồm mọi nhánh cfg; cùng tên không chứng minh là cùng khai báo.
fn disambiguate_declarations(symbols: &mut [SymbolIndex]) {
    let mut counts = BTreeMap::<String, usize>::new();
    for symbol in symbols.iter() {
        *counts.entry(symbol.symbol_key.clone()).or_default() += 1;
    }
    let mut occurrences = BTreeMap::<String, usize>::new();
    for symbol in symbols {
        if counts[&symbol.symbol_key] > 1 {
            let occurrence = occurrences.entry(symbol.symbol_key.clone()).or_default();
            *occurrence += 1;
            symbol.symbol_key = format!("{}@declaration:{}", symbol.symbol_key, occurrence);
        }
    }
}

/// Extract a Rust test function without claiming which production file it covers.
/// Trích xuất function test Rust mà chưa khẳng định file production được cover.
fn test_candidate(item: &Item) -> Option<TestCandidate> {
    let Item::Fn(function) = item else {
        return None;
    };
    let is_test = function
        .attrs
        .iter()
        .any(|attribute| attribute.path().is_ident("test"));
    if !is_test {
        return None;
    }
    let target_hint = function.attrs.iter().find_map(|attribute| {
        if !attribute.path().is_ident("forgerust_test") {
            return None;
        }
        let syn::Meta::NameValue(value) = &attribute.meta else {
            return None;
        };
        let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(path),
            ..
        }) = &value.value
        else {
            return None;
        };
        Some(path.value())
    });
    Some(TestCandidate {
        name: function.sig.ident.to_string(),
        target_hint,
        line: Some(function.sig.span().start().line as u32),
    })
}

/// Flatten grouped Rust imports into individual path and alias candidates.
/// Tách nhóm use Rust thành các candidate đường dẫn và alias riêng.
fn flatten_use(tree: &syn::UseTree, prefix: &str, out: &mut Vec<(String, Option<String>)>) {
    match tree {
        syn::UseTree::Path(path) => {
            flatten_use(&path.tree, &format!("{prefix}{}::", path.ident), out)
        }
        syn::UseTree::Name(name) => {
            let ident = name.ident.to_string();
            if ident == "self" && !prefix.is_empty() {
                let path = prefix.trim_end_matches("::");
                out.push((path.into(), path.rsplit("::").next().map(str::to_owned)));
            } else {
                out.push((format!("{prefix}{ident}"), Some(ident)));
            }
        }
        syn::UseTree::Rename(rename) => {
            let path = if rename.ident == "self" {
                prefix.trim_end_matches("::").to_owned()
            } else {
                format!("{prefix}{}", rename.ident)
            };
            out.push((path, Some(rename.rename.to_string())));
        }
        syn::UseTree::Glob(_) => out.push((format!("{prefix}*"), None)),
        syn::UseTree::Group(group) => {
            for item in &group.items {
                flatten_use(item, prefix, out);
            }
        }
    }
}

/// Preserve the exact path components of a Rust syntax node.
/// Giữ các thành phần đường dẫn chính xác từ node cú pháp Rust.
fn path_text(path: &syn::Path) -> String {
    let mut text = if path.leading_colon.is_some() {
        "::".to_owned()
    } else {
        String::new()
    };
    text.push_str(
        &path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::"),
    );
    text
}

struct RustVisitor<'a> {
    path: &'a str,
    symbols: Vec<SymbolIndex>,
    calls: Vec<GraphEdge>,
    references: Vec<GraphEdge>,
    scopes: Vec<ScopeCandidate>,
    bindings: Vec<BindingCandidate>,
    imports: Vec<GraphEdge>,
    parents: Vec<String>,
    aliases: BTreeMap<String, Option<String>>,
    receiver_types: BTreeMap<String, String>,
    shadowed: BTreeSet<String>,
}

/// Collect only explicit, unambiguous imports in the current module.
/// Thu thập import rõ ràng và duy nhất trong module hiện tại.
fn module_aliases(items: &[Item]) -> BTreeMap<String, Option<String>> {
    let mut aliases = BTreeMap::new();
    for item in items {
        if let Item::Use(import) = item {
            if import.leading_colon.is_some() || !import.attrs.is_empty() {
                continue;
            }
            let mut leaves = Vec::new();
            flatten_use(&import.tree, "", &mut leaves);
            for (path, name) in leaves {
                if let Some(name) = name {
                    aliases
                        .entry(name)
                        .and_modify(|value| *value = None)
                        .or_insert(Some(path));
                }
            }
        }
    }
    aliases
}

#[derive(Default)]
struct LocalNames(BTreeSet<String>);

impl<'ast> Visit<'ast> for LocalNames {
    /// Collect potential shadows without assuming block or pattern flow.
    /// Thu thập tên có thể che khuất mà không suy đoán luồng của block hoặc pattern.
    fn visit_pat_ident(&mut self, pattern: &'ast syn::PatIdent) {
        self.0.insert(pattern.ident.to_string());
        syn::visit::visit_pat_ident(self, pattern);
    }

    /// Mark local import bindings as potential shadows.
    /// Đánh dấu binding import cục bộ có thể che khuất tên ngoài.
    fn visit_item_use(&mut self, import: &'ast ItemUse) {
        let mut leaves = Vec::new();
        flatten_use(&import.tree, "", &mut leaves);
        self.0.extend(
            leaves
                .into_iter()
                .map(|(_, alias)| alias.unwrap_or_else(|| "*".into())),
        );
    }

    /// Mark names defined by a local item as potential shadows.
    /// Đánh dấu tên do item cục bộ khai báo là tên có thể che khuất.
    fn visit_item(&mut self, item: &'ast Item) {
        let ident = match item {
            Item::Fn(item) => Some(&item.sig.ident),
            Item::Const(item) => Some(&item.ident),
            Item::Static(item) => Some(&item.ident),
            Item::Struct(item) => Some(&item.ident),
            Item::Enum(item) => Some(&item.ident),
            Item::Mod(item) => Some(&item.ident),
            Item::Type(item) => Some(&item.ident),
            _ => None,
        };
        self.0.extend(ident.map(ToString::to_string));
        syn::visit::visit_item(self, item);
    }
}

impl RustVisitor<'_> {
    /// Expand a proven module binding without guessing a local or glob target.
    /// Mở rộng binding module có bằng chứng mà không đoán tên cục bộ hay glob.
    fn expand_alias(&self, expression: String) -> String {
        let first = expression.split("::").next().unwrap_or_default();
        if matches!(first, "crate" | "self" | "super")
            || self.shadowed.contains(first)
            || self.shadowed.contains("*")
        {
            return expression;
        }
        if let Some(Some(path)) = self.aliases.get(first) {
            if matches!(path.split("::").next(), Some("crate" | "self" | "super")) {
                return format!("{path}{}", &expression[first.len()..]);
            }
        }
        expression
    }

    /// Produce a receiver-backed target hint, retaining the original receiver.
    /// Tạo gợi ý đích có bằng chứng kiểu receiver và giữ receiver gốc.
    fn method_target(&self, call: &syn::ExprMethodCall) -> String {
        if let Expr::Path(receiver) = call.receiver.as_ref()
            && let Some(ident) = receiver.path.get_ident()
            && let Some(ty) = self.receiver_types.get(&ident.to_string())
        {
            let target = format!("{ty}::{}", call.method);
            return format!("@typed:{ident}:{target}");
        }
        format!("{}.{}", call.receiver.to_token_stream(), call.method)
    }
}

/// Extract only simple concrete Rust reference and path types.
/// Chỉ lấy kiểu Rust path và tham chiếu đơn giản, cụ thể.
fn concrete_type(ty: &syn::Type) -> Option<&syn::Path> {
    match ty {
        syn::Type::Reference(reference) => concrete_type(&reference.elem),
        syn::Type::Path(path)
            if path.qself.is_none()
                && path
                    .path
                    .segments
                    .iter()
                    .all(|segment| segment.arguments.is_empty()) =>
        {
            Some(&path.path)
        }
        _ => None,
    }
}

impl<'ast> Visit<'ast> for RustVisitor<'_> {
    /// Visit Rust call and path expressions as graph candidates.
    /// Duyệt biểu thức gọi và path Rust thành candidate cho code graph.
    fn visit_expr(&mut self, expression: &'ast Expr) {
        match expression {
            Expr::Call(call) => self.calls.push(GraphEdge {
                name: "call".into(),
                target: Some(match call.func.as_ref() {
                    Expr::Path(path) if path.qself.is_none() => {
                        self.expand_alias(path_text(&path.path))
                    }
                    other => other.to_token_stream().to_string(),
                }),
                line: Some(call.func.span().start().line as u32),
                kind: "call".into(),
            }),
            Expr::MethodCall(call) => self.calls.push(GraphEdge {
                name: call.method.to_string(),
                target: Some(self.method_target(call)),
                line: Some(call.method.span().start().line as u32),
                kind: "method_call".into(),
            }),
            Expr::Path(path)
                if path.qself.is_none()
                    && (path.path.segments.len() > 1
                        || path
                            .path
                            .get_ident()
                            .is_some_and(|name| self.aliases.contains_key(&name.to_string()))) =>
            {
                self.references.push(GraphEdge {
                    name: path
                        .path
                        .segments
                        .last()
                        .map(|segment| segment.ident.to_string())
                        .unwrap_or_default(),
                    target: Some(self.expand_alias(path_text(&path.path))),
                    line: Some(path.path.span().start().line as u32),
                    kind: "reference".into(),
                })
            }
            Expr::Closure(_) => {
                let types = std::mem::take(&mut self.receiver_types);
                syn::visit::visit_expr(self, expression);
                self.receiver_types = types;
                return;
            }
            _ => {}
        }
        syn::visit::visit_expr(self, expression);
    }
    /// Visit Rust items and record their documented symbol metadata.
    /// Duyệt các item Rust và ghi metadata symbol có documentation.
    fn visit_item(&mut self, item: &'ast Item) {
        if let Item::Use(import) = item {
            let ItemUse {
                tree,
                leading_colon,
                ..
            } = import;
            let mut leaves = Vec::new();
            flatten_use(
                tree,
                if leading_colon.is_some() { "::" } else { "" },
                &mut leaves,
            );
            let line = Some(tree.span().start().line as u32);
            for (name, local) in leaves {
                self.imports.push(GraphEdge {
                    name: name.clone(),
                    target: Some(name.clone()),
                    line,
                    kind: "use".into(),
                });
                if let Some(local_name) = local {
                    self.bindings.push(BindingCandidate {
                        local_name,
                        binding_kind: "rust_import".into(),
                        target_module: Some(name),
                        target_name: None,
                        scope_hint: Some(self.parents.join("::")),
                        line,
                    });
                }
            }
            return;
        }
        let prefix = std::iter::once(self.path)
            .chain(self.parents.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("::");
        if let Item::Impl(item_impl) = item {
            let parent_name = item_impl.self_ty.to_token_stream().to_string();
            let identity = item_impl.trait_.as_ref().map_or_else(
                || parent_name.clone(),
                |(_, trait_path, _)| {
                    format!("<{} as {}>", parent_name, trait_path.to_token_stream())
                },
            );
            self.scopes.push(ScopeCandidate {
                parent_name: None,
                name: Some(parent_name.clone()),
                kind: "impl".into(),
                start_line: Some(item_impl.span().start().line as u32),
                end_line: Some(item_impl.span().end().line as u32),
            });
            for impl_item in &item_impl.items {
                if let syn::ImplItem::Fn(method) = impl_item {
                    let name = method.sig.ident.to_string();
                    self.symbols.push(SymbolIndex {
                        project_id: 0,
                        file_id: 0,
                        symbol_key: format!("{prefix}::{identity}::{name}"),
                        name: name.clone(),
                        kind: if method.sig.receiver().is_some() {
                            "method"
                        } else {
                            "associated_function"
                        }
                        .into(),
                        start_line: Some(method.span().start().line as u32),
                        end_line: Some(method.span().end().line as u32),
                        summary: doc_summary(&method.attrs),
                        signature: Some(method.sig.to_token_stream().to_string()),
                        content_sha256: None,
                    });
                    self.scopes.push(ScopeCandidate {
                        parent_name: Some(parent_name.clone()),
                        name: Some(name),
                        kind: "method".into(),
                        start_line: Some(method.span().start().line as u32),
                        end_line: Some(method.span().end().line as u32),
                    });
                }
            }
        }
        let (name, kind, attrs) = match item {
            Item::Const(item) => (item.ident.to_string(), "constant", &item.attrs),
            Item::Enum(item) => (item.ident.to_string(), "enum", &item.attrs),
            Item::Fn(item) => (item.sig.ident.to_string(), "function", &item.attrs),
            Item::Mod(item) => (
                item.ident.to_string(),
                if item.content.is_none()
                    && item.attrs.iter().all(|attr| attr.path().is_ident("doc"))
                {
                    "module_external"
                } else {
                    "module"
                },
                &item.attrs,
            ),
            Item::Static(item) => (item.ident.to_string(), "static", &item.attrs),
            Item::Type(item) => (item.ident.to_string(), "type_alias", &item.attrs),
            Item::Union(item) => (item.ident.to_string(), "union", &item.attrs),
            Item::Struct(item) => (item.ident.to_string(), "struct", &item.attrs),
            Item::Trait(item) => (item.ident.to_string(), "trait", &item.attrs),
            _ => {
                syn::visit::visit_item(self, item);
                return;
            }
        };
        let key = format!("{prefix}::{name}");
        self.symbols.push(SymbolIndex {
            project_id: 0,
            file_id: 0,
            symbol_key: key,
            name: name.clone(),
            kind: kind.to_string(),
            start_line: Some(item_span(item).start().line as u32),
            end_line: Some(item_span(item).end().line as u32),
            summary: doc_summary(attrs),
            signature: if let Item::Fn(item) = item {
                Some(item.sig.to_token_stream().to_string())
            } else {
                None
            },
            content_sha256: None,
        });
        if let Item::Fn(function) = item {
            for input in &function.sig.inputs {
                if let syn::FnArg::Typed(argument) = input {
                    self.bindings.push(BindingCandidate {
                        local_name: argument.pat.to_token_stream().to_string(),
                        binding_kind: "parameter".into(),
                        target_module: None,
                        target_name: argument.ty.to_token_stream().to_string().into(),
                        scope_hint: Some(name.clone()),
                        line: Some(argument.span().start().line as u32),
                    });
                }
            }
            self.scopes.push(ScopeCandidate {
                parent_name: None,
                name: Some(name.clone()),
                kind: "function".into(),
                start_line: Some(item_span(item).start().line as u32),
                end_line: Some(item_span(item).end().line as u32),
            });
        }
        let pushed = matches!(item, Item::Mod(_) | Item::Fn(_));
        if pushed {
            self.parents.push(name);
        }
        match item {
            Item::Fn(function) => {
                let mut names = LocalNames::default();
                names.visit_block(&function.block);
                let mut shadowed = names.0;
                let mut types = BTreeMap::new();
                for input in &function.sig.inputs {
                    if let syn::FnArg::Typed(argument) = input
                        && let syn::Pat::Ident(param) = argument.pat.as_ref()
                    {
                        let param = param.ident.to_string();
                        if !shadowed.contains(&param)
                            && function.sig.generics.params.is_empty()
                            && let Some(path) = concrete_type(&argument.ty)
                        {
                            let expr = self.expand_alias(path_text(path));
                            let target = if path.get_ident().is_some() && expr == path_text(path) {
                                format!("self::{expr}")
                            } else {
                                expr
                            };
                            types.insert(param.clone(), target);
                        }
                        shadowed.insert(param);
                    }
                }
                let old_types = std::mem::replace(&mut self.receiver_types, types);
                let old_shadowed = std::mem::replace(&mut self.shadowed, shadowed);
                syn::visit::visit_item(self, item);
                self.shadowed = old_shadowed;
                self.receiver_types = old_types;
            }
            Item::Mod(module) if module.content.is_some() => {
                let aliases = module_aliases(&module.content.as_ref().unwrap().1);
                let previous = std::mem::replace(&mut self.aliases, aliases);
                syn::visit::visit_item(self, item);
                self.aliases = previous;
            }
            _ => syn::visit::visit_item(self, item),
        }
        if pushed {
            self.parents.pop();
        }
    }
}

/// Return the source span of an indexable Rust item.
/// Trả về span source của item Rust được index.
fn item_span(item: &Item) -> proc_macro2::Span {
    match item {
        Item::Const(value) => value.span(),
        Item::Enum(value) => value.span(),
        Item::Fn(value) => value.span(),
        Item::Mod(value) => value.span(),
        Item::Struct(value) => value.span(),
        Item::Trait(value) => value.span(),
        Item::Static(value) => value.span(),
        Item::Type(value) => value.span(),
        Item::Union(value) => value.span(),
        _ => proc_macro2::Span::call_site(),
    }
}

/// Extract a documentation summary from Rust `doc` attributes.
/// Trích xuất summary documentation từ attribute `doc` của Rust.
fn doc_summary(attributes: &[Attribute]) -> Option<String> {
    let comments = attributes
        .iter()
        .filter_map(|attribute| {
            if !attribute.path().is_ident("doc") {
                return None;
            }
            let value = &attribute.meta.require_name_value().ok()?.value;
            let syn::Expr::Lit(expression) = value else {
                return None;
            };
            let syn::Lit::Str(value) = &expression.lit else {
                return None;
            };
            Some(value.value())
        })
        .collect::<Vec<_>>()
        .join("\n");
    documentation::from_comment((!comments.is_empty()).then_some(comments.as_str()))
}
