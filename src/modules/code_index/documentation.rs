//! Extraction of bilingual source documentation for index summaries.
//! Trích xuất documentation song ngữ trong source làm summary cho index.

/// Documentation summary extracted from a code file or module header.
/// Summary documentation được trích xuất từ file hoặc module header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDocumentation {
    pub summary: Option<String>,
}

/// Documentation summary extracted immediately before a symbol.
/// Summary documentation được trích xuất ngay trước một symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolDocumentation {
    pub summary: Option<String>,
}

/// Normalize comment whitespace while preserving bilingual meaning.
/// Chuẩn hóa khoảng trắng comment nhưng giữ nguyên ý nghĩa song ngữ.
pub fn normalize(comment: &str) -> Option<String> {
    let value = comment
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!value.is_empty()).then_some(value)
}

/// Keep an existing documentation summary without inventing missing content.
/// Giữ summary documentation có sẵn và không tự tạo nội dung khi thiếu comment.
pub fn from_comment(comment: Option<&str>) -> Option<String> {
    comment.and_then(normalize)
}
