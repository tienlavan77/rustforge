//! File scanning contracts that read source only through FileService.
//! Contract scan file chỉ đọc source thông qua FileService.

use super::{error::CodeIndexError, model::ParseResult, parser_registry::ParserRegistry};

/// A source file read with its verified checksum and parse result.
/// File source được đọc cùng checksum đã xác nhận và kết quả parse.
#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub path: String,
    pub checksum: String,
    pub size_bytes: usize,
    pub parse_result: ParseResult,
}

/// Scan source bytes with a parser registry without direct filesystem access.
/// Scan bytes source bằng registry parser mà không truy cập filesystem trực tiếp.
pub fn parse_scanned_file(
    registry: &ParserRegistry,
    path: &str,
    checksum: String,
    source: &[u8],
) -> Result<ScannedFile, CodeIndexError> {
    let parse_result = registry.parse(path, source)?;
    Ok(ScannedFile {
        path: path.to_string(),
        checksum,
        size_bytes: source.len(),
        parse_result,
    })
}
