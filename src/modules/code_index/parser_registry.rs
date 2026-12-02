//! Registry that selects a language parser for a project-relative path.
//! Registry chọn parser ngôn ngữ cho relative path của project.

use super::{error::CodeIndexError, model::ParseResult, parser::LanguageParser};

/// Ordered parser registry used by scanners and index workers.
/// Registry parser có thứ tự được scanner và index worker sử dụng.
pub struct ParserRegistry {
    parsers: Vec<Box<dyn LanguageParser>>,
}

impl ParserRegistry {
    /// Create an empty parser registry.
    /// Tạo registry parser rỗng.
    pub fn new() -> Self {
        Self {
            parsers: Vec::new(),
        }
    }

    /// Create a registry with the supported Rust, JavaScript, JSX, TypeScript, TSX, and PHP parsers.
    /// Tạo registry với parser Rust, JavaScript, JSX, TypeScript, TSX và PHP được hỗ trợ.
    pub fn with_supported_languages() -> Self {
        let mut registry = Self::new();
        registry.register(Box::new(
            crate::modules::code_index::parsers::rust::RustParser,
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::tree_sitter::TreeSitterParser::javascript(),
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::tree_sitter::TreeSitterParser::jsx(),
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::tree_sitter::TreeSitterParser::typescript(),
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::tree_sitter::TreeSitterParser::tsx(),
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::tree_sitter::TreeSitterParser::php(),
        ));
        registry.register(Box::new(
            crate::modules::code_index::parsers::css::CssParser,
        ));
        registry
    }

    /// Register a parser while preserving insertion order.
    /// Đăng ký parser và giữ nguyên thứ tự thêm vào.
    pub fn register(&mut self, parser: Box<dyn LanguageParser>) {
        self.parsers.push(parser);
    }

    /// Check whether a registered parser accepts this relative source path.
    /// Kiểm tra có parser nào hỗ trợ đường dẫn source tương đối này không.
    pub fn supports(&self, path: &str) -> bool {
        self.parsers.iter().any(|parser| parser.supports(path))
    }

    /// Parse a supported path or return the explicit unsupported-language error.
    /// Parse path được hỗ trợ hoặc trả lỗi ngôn ngữ chưa hỗ trợ rõ ràng.
    pub fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, CodeIndexError> {
        self.parsers
            .iter()
            .find(|parser| parser.supports(path))
            .map_or(Err(CodeIndexError::UnsupportedLanguage), |parser| {
                parser.parse(path, source)
            })
    }
}
