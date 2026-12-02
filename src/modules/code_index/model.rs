//! Data models shared by code index parsers and repositories.
//! Các model dùng chung cho parser và repository của code index.

/// Indexed file metadata with a checksum-verified source revision.
/// Metadata file đã index cùng revision source được xác nhận bằng checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIndex {
    pub project_id: u64,
    pub path: String,
    pub language: Option<String>,
    pub sha256: String,
    pub size_bytes: u64,
    pub summary: Option<String>,
    pub index_version: u64,
}

/// Indexed symbol metadata and its source documentation summary.
/// Metadata symbol đã index và summary documentation của source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolIndex {
    pub project_id: u64,
    pub file_id: u64,
    pub symbol_key: String,
    pub name: String,
    pub kind: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub summary: Option<String>,
    pub signature: Option<String>,
    pub content_sha256: Option<String>,
}

/// Parsed source output consumed by the indexer and graph builder.
/// Kết quả parse source được indexer và graph builder sử dụng.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseResult {
    pub file_summary: Option<String>,
    pub symbols: Vec<SymbolIndex>,
    pub imports: Vec<GraphEdge>,
    pub calls: Vec<GraphEdge>,
    pub references: Vec<GraphEdge>,
    pub dependencies: Vec<GraphEdge>,
    pub tests: Vec<TestCandidate>,
    pub scopes: Vec<ScopeCandidate>,
    pub bindings: Vec<BindingCandidate>,
}

/// Test declaration candidate awaiting source-file coverage resolution.
/// Candidate khai báo test đang chờ resolve file source được cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCandidate {
    pub name: String,
    pub target_hint: Option<String>,
    pub line: Option<u32>,
}

/// Rust or language scope fact extracted before semantic linking.
/// Fact scope được trích xuất trước khi liên kết semantic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeCandidate {
    pub parent_name: Option<String>,
    pub name: Option<String>,
    pub kind: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
}

/// A parser-discovered graph relationship before database resolution.
/// Quan hệ graph do parser phát hiện trước khi resolve vào database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphEdge {
    pub name: String,
    pub target: Option<String>,
    pub line: Option<u32>,
    pub kind: String,
}

/// Semantic resolution state for a graph candidate or edge.
/// Trạng thái resolve semantic của graph candidate hoặc edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionStatus {
    Resolved,
    Unresolved,
    Ambiguous,
    Stale,
    Unsupported,
}

/// Confidence level attached to a resolved graph relation.
/// Mức độ tin cậy gắn với một quan hệ graph đã resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionConfidence {
    High,
    Medium,
    Low,
}

/// Import fact extracted by a parser before semantic resolution.
/// Fact import do parser trích xuất trước khi resolve semantic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportCandidate {
    pub local_name: Option<String>,
    pub imported_name: Option<String>,
    pub module_specifier: String,
    pub kind: String,
    pub line: Option<u32>,
}

/// Local binding fact extracted before linking it to a target symbol.
/// Fact binding cục bộ được trích xuất trước khi liên kết tới symbol đích.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingCandidate {
    pub local_name: String,
    pub binding_kind: String,
    pub target_module: Option<String>,
    pub target_name: Option<String>,
    pub scope_hint: Option<String>,
    pub line: Option<u32>,
}

/// Call fact extracted from source syntax without guessing its target.
/// Fact call lấy từ cú pháp source mà không đoán target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallCandidate {
    pub expression: String,
    pub name: String,
    pub receiver: Option<String>,
    pub receiver_type: Option<String>,
    pub line: Option<u32>,
    pub caller_hint: Option<String>,
}

/// Reference fact extracted from source syntax without selecting a symbol.
/// Fact reference lấy từ cú pháp source mà chưa chọn symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceCandidate {
    pub name: String,
    pub expression: Option<String>,
    pub line: Option<u32>,
}

/// A resolved relation carrying explainable status and checksum evidence.
/// Quan hệ đã resolve kèm trạng thái giải thích được và evidence checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEdge {
    pub target_symbol_id: Option<u64>,
    pub resolution_status: ResolutionStatus,
    pub resolution_reason: Option<String>,
    pub resolution_method: Option<String>,
    pub confidence: ResolutionConfidence,
    pub source_line: Option<u32>,
    pub target_sha256: Option<String>,
}

/// A durable file-change job waiting for or undergoing indexing.
/// Job thay đổi file bền vững đang chờ hoặc đang được index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexJob {
    pub id: u64,
    pub project_id: u64,
    pub path: String,
    pub event_type: String,
    pub source_checksum: Option<String>,
    pub status: String,
    pub attempts: u32,
}
