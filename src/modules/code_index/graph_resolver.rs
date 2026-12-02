//! Evidence-based path candidates; never guesses a target from a global symbol name.
//! Tạo candidate theo bằng chứng đường dẫn; không đoán đích theo tên symbol toàn project.

/// Normalize actual relative module paths, rejecting escapes and remote resources.
/// Chuẩn hóa đường dẫn module tương đối, từ chối thoát root và tài nguyên từ xa.
pub fn file_candidates(source_path: &str, specifier: &str) -> Vec<String> {
    if specifier.is_empty()
        || specifier.starts_with('/')
        || specifier.contains([':', '\\', '?', '#'])
        || specifier.chars().any(char::is_control)
    {
        return Vec::new();
    }
    let css = source_path.ends_with(".css");
    if !css && !specifier.starts_with("./") && !specifier.starts_with("../") {
        return Vec::new();
    }
    let directory = source_path
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .unwrap_or("");
    let mut parts: Vec<_> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for part in specifier.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Vec::new();
                }
            }
            _ => parts.push(part),
        }
    }
    let path = parts.join("/");
    if path.is_empty() {
        return Vec::new();
    }
    if css {
        return vec![path];
    }
    if path
        .rsplit('/')
        .next()
        .is_some_and(|name| name.contains('.'))
    {
        return vec![path];
    }
    let mut paths = vec![path.clone()];
    for ext in ["js", "jsx", "ts", "tsx", "mjs", "cjs"] {
        paths.push(format!("{path}.{ext}"));
        paths.push(format!("{path}/index.{ext}"));
    }
    paths
}

use std::collections::BTreeMap;

#[derive(Debug, Clone, sqlx::FromRow)]
pub(super) struct IndexedFile {
    pub id: u64,
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub(super) struct IndexedSymbol {
    pub id: u64,
    pub file_id: u64,
    pub symbol_key: String,
    pub kind: String,
}

/// Index Rust modules using declarations and conventional module file layouts.
/// Lập chỉ mục module Rust từ khai báo và bố cục file module chuẩn.
pub(super) struct RustModules<'a> {
    files: &'a BTreeMap<String, IndexedFile>,
    symbols: BTreeMap<&'a str, &'a IndexedSymbol>,
    modules: Vec<RustModule<'a>>,
}

#[derive(Clone)]
struct RustModule<'a> {
    root: u64,
    file: &'a IndexedFile,
    logical: Vec<String>,
    prefix: String,
}

impl<'a> RustModules<'a> {
    /// Build the module tree exclusively from files and declarations in the scoped snapshot.
    /// Xây cây module chỉ từ file và khai báo trong snapshot đúng project.
    pub(super) fn new(
        files: &'a BTreeMap<String, IndexedFile>,
        symbols: &'a [IndexedSymbol],
    ) -> Self {
        let mut graph = Self {
            files,
            symbols: symbols.iter().map(|s| (s.symbol_key.as_str(), s)).collect(),
            modules: Vec::new(),
        };
        for path in ["src/lib.rs", "src/main.rs"] {
            if let Some(file) = files.get(path) {
                graph.add_module(RustModule {
                    root: file.id,
                    file,
                    logical: Vec::new(),
                    prefix: file.path.clone(),
                });
            }
        }
        graph
    }

    /// Walk declared module children, retaining both layouts if they conflict.
    /// Duyệt module con đã khai báo, giữ cả hai bố cục nếu có xung đột.
    fn add_module(&mut self, module: RustModule<'a>) {
        let prefix = format!("{}::", module.prefix);
        let children: Vec<_> = self
            .symbols
            .range(prefix.as_str()..)
            .take_while(|(key, _)| key.starts_with(&prefix))
            .filter_map(|(key, symbol)| {
                let name = key.strip_prefix(&prefix)?;
                (!name.contains("::")
                    && matches!(symbol.kind.as_str(), "module" | "module_external"))
                .then_some((name.to_owned(), symbol.kind == "module_external"))
            })
            .collect();
        self.modules.push(module.clone());
        for (name, external) in children {
            let mut logical = module.logical.clone();
            logical.push(name.clone());
            if external {
                let stem = format!("src/{}", logical.join("/"));
                for path in [format!("{stem}.rs"), format!("{stem}/mod.rs")] {
                    if let Some(file) = self.files.get(&path) {
                        self.add_module(RustModule {
                            root: module.root,
                            file,
                            logical: logical.clone(),
                            prefix: file.path.clone(),
                        });
                    }
                }
            } else {
                self.add_module(RustModule {
                    root: module.root,
                    file: module.file,
                    logical,
                    prefix: format!("{prefix}{name}"),
                });
            }
        }
    }

    /// Resolve an explicit Rust module path within reachable crate roots.
    /// Resolve đường dẫn module Rust rõ ràng trong các crate root truy cập được.
    pub(super) fn resolve(
        &self,
        source_id: u64,
        expr: &str,
        allow_module: bool,
    ) -> Vec<(&'a IndexedFile, Option<&'a IndexedSymbol>)> {
        let segments: Vec<_> = expr.split("::").collect();
        let Some((&head, tail)) = segments.split_first() else {
            return Vec::new();
        };
        if !matches!(head, "crate" | "self" | "super") || tail.is_empty() {
            return Vec::new();
        }
        let mut found = BTreeMap::new();
        'origins: for source in self
            .modules
            .iter()
            .filter(|module| module.file.id == source_id)
        {
            let (mut base, mut remainder) = match head {
                "crate" => (Vec::new(), tail),
                "self" => (source.logical.clone(), tail),
                "super" => {
                    let mut base = source.logical.clone();
                    if base.pop().is_none() {
                        continue;
                    }
                    let mut rest = tail;
                    while let Some(("super", more)) = rest.split_first().map(|(a, b)| (*a, b)) {
                        if base.pop().is_none() {
                            continue 'origins;
                        }
                        rest = more;
                    }
                    (base, rest)
                }
                _ => continue,
            };
            let glob = remainder.last() == Some(&"*");
            if glob {
                remainder = &remainder[..remainder.len() - 1];
            }
            base.extend(remainder.iter().map(|part| (*part).to_owned()));
            for module in self
                .modules
                .iter()
                .filter(|module| module.root == source.root && base.starts_with(&module.logical))
            {
                let rest = &base[module.logical.len()..];
                if rest.is_empty() && allow_module {
                    found.insert((module.file.id, None), (module.file, None));
                } else if !glob && !rest.is_empty() {
                    let key = format!("{}::{}", module.prefix, rest.join("::"));
                    if let Some(&symbol) = self.symbols.get(key.as_str())
                        && symbol.file_id == module.file.id
                        && !matches!(symbol.kind.as_str(), "module" | "module_external")
                    {
                        found.insert(
                            (module.file.id, Some(symbol.id)),
                            (module.file, Some(symbol)),
                        );
                    }
                }
            }
        }
        // An inline source may have multiple lexical origins; do not guess self/super.
        if head != "crate"
            && self
                .modules
                .iter()
                .filter(|module| module.file.id == source_id)
                .map(|module| &module.logical)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1
        {
            return Vec::new();
        }
        found.into_values().collect()
    }
}
