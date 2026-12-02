//! Language parser interfaces for checksum-aware code indexing.
//! Interface parser ngôn ngữ cho code index có kiểm soát checksum.

use super::{error::CodeIndexError, model::ParseResult};

/// Parser contract implemented by each supported source language.
/// Contract parser được triển khai bởi từng ngôn ngữ source được hỗ trợ.
pub trait LanguageParser: Send + Sync {
    /// Return the canonical language identifier handled by the parser.
    /// Trả về định danh ngôn ngữ chuẩn mà parser xử lý.
    fn language(&self) -> &'static str;

    /// Check whether the parser supports a project-relative path.
    /// Kiểm tra parser có hỗ trợ relative path của project hay không.
    fn supports(&self, path: &str) -> bool;

    /// Parse source into documentation-aware index metadata.
    /// Parse source thành metadata index có summary documentation.
    fn parse(&self, path: &str, source: &[u8]) -> Result<ParseResult, CodeIndexError>;
}
