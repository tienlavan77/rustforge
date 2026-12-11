//! Project-scoped deterministic search over current Code Index metadata.
//! Tìm kiếm deterministic theo project trên metadata Code Index hiện hành.

use serde::Serialize;
use sqlx::MySqlPool;

use crate::modules::code_index::error::CodeIndexError;

/// Maximum human query length accepted by deterministic search.
/// Độ dài tối đa của truy vấn người dùng mà search deterministic chấp nhận.
pub const MAX_QUERY_CHARS: usize = 512;

/// Maximum number of seed results or related edges returned by one request.
/// Số seed result hoặc related edge tối đa trong một request.
pub const MAX_SEARCH_LIMIT: u32 = 50;

/// Maximum results kept from a single file so one large file cannot crowd out others.
/// Số kết quả tối đa giữ lại từ một file để một file lớn không lấn át file khác.
const MAX_RESULTS_PER_FILE: usize = 3;

/// Minimum top score required before applying relative score cutoff.
/// Điểm top 1 tối thiểu trước khi áp dụng ngưỡng cắt điểm tương đối.
const RELATIVE_CUTOFF_MIN_TOP_SCORE: i64 = 80;

/// Minimum score ratio (in percent) relative to top 1 when relative cutoff applies.
/// Tỷ lệ điểm tối thiểu (tính theo %) so với top 1 khi áp dụng ngưỡng cắt tương đối.
const RELATIVE_CUTOFF_PERCENT: i64 = 40;

/// Search request accepted by CLI and future HTTP adapters.
/// Request tìm kiếm dùng chung cho CLI và adapter HTTP sau này.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub project_id: u64,
    pub query: String,
    pub language: Option<String>,
    pub path_prefix: Option<String>,
    pub kind: Option<String>,
    pub limit: u32,
    pub include_related: bool,
    pub relation: Option<String>,
    pub related_limit: u32,
    pub include_non_resolved: bool,
}

/// Explainable field that contributed to a result score.
/// Field giải thích đã đóng góp vào điểm kết quả.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchedField {
    Path,
    Language,
    FileSummary,
    SymbolKey,
    SymbolName,
    SymbolKind,
    SymbolSummary,
    Signature,
}

/// Evidence status of one indexed search result.
/// Trạng thái evidence của một kết quả tìm kiếm đã index.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchResultStatus {
    Current,
    Stale,
    Unsupported,
}

/// One ranked file or symbol returned from the project index.
/// Một file hoặc symbol được xếp hạng trả về từ index project.
#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub path: String,
    pub symbol_key: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub language: Option<String>,
    pub score: i64,
    pub matched_fields: Vec<MatchedField>,
    pub sha256: String,
    pub index_version: u64,
    pub status: SearchResultStatus,
    pub related: Vec<RelatedResult>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
}

/// Verified graph relation attached to one search seed.
/// Quan hệ graph đã xác minh gắn với một seed search.
#[derive(Debug, Clone, Serialize)]
pub struct RelatedResult {
    pub edge_id: u64,
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub relation: String,
    pub source_path: String,
    pub source_symbol_key: Option<String>,
    pub resolution_status: String,
    pub resolution_reason: Option<String>,
    pub resolution_method: Option<String>,
    pub confidence: Option<String>,
    pub source_sha256: Option<String>,
    pub target_sha256: Option<String>,
    pub target_path_snapshot: Option<String>,
    pub target_symbol_key_snapshot: Option<String>,
    pub index_version: Option<u64>,
    pub graph_version: Option<u64>,
    pub candidates: Vec<RelatedCandidate>,
}

/// Candidate evidence retained for an ambiguous, unresolved, or stale relation.
/// Evidence candidate được giữ cho quan hệ mơ hồ, chưa resolve hoặc stale.
#[derive(Debug, Clone, Serialize)]
pub struct RelatedCandidate {
    pub path: Option<String>,
    pub symbol_key: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub rank: Option<u32>,
}

/// Complete deterministic search response with normalized terms and revision evidence.
/// Response tìm kiếm deterministic kèm terms chuẩn hóa và evidence revision.
#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub project_id: u64,
    pub query: String,
    pub terms: Vec<String>,
    pub index_version: Option<u64>,
    pub graph_version: Option<u64>,
    pub resolver_version: Option<String>,
    pub results: Vec<SearchResult>,
}

/// Execute a project-scoped search against indexed files and symbols.
/// Thực thi tìm kiếm theo project trên file và symbol đã index.
pub async fn search(
    pool: &MySqlPool,
    request: SearchRequest,
) -> Result<SearchResponse, CodeIndexError> {
    validate(&request)?;
    let _read_guard = crate::modules::files::service::FileService::new(pool.clone())
        .workspace_read_guard(request.project_id)
        .await
        .map_err(|error| CodeIndexError::FileService(error.to_string()))?;
    let terms = normalize(&request.query);
    let (rows, published) = crate::modules::code_index::search_repository::fetch_rows(
        pool,
        request.project_id,
        request.language.as_deref(),
        request
            .path_prefix
            .as_deref()
            .map(normalize_prefix)
            .as_deref(),
        request.kind.as_deref(),
    )
    .await?;
    let publication =
        crate::modules::code_index::search_repository::fetch_publication(pool, request.project_id)
            .await?;
    let mut results = rows
        .into_iter()
        .filter_map(|row| rank(row, &terms, published.as_ref()))
        .collect::<Vec<_>>();
    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.symbol_key.cmp(&b.symbol_key))
    });
    results = select_relevant_results(results, request.limit as usize);
    if request.include_related {
        for result in &mut results {
            let rows = crate::modules::code_index::search_repository::fetch_related(
                pool,
                request.project_id,
                &result.path,
                request.relation.as_deref(),
                request.include_non_resolved,
                request.related_limit,
            )
            .await?;
            let mut related = rows
                .into_iter()
                .map(|r| RelatedResult {
                    edge_id: r.edge_id,
                    path: r.path,
                    symbol_key: r.symbol_key,
                    relation: r.relation,
                    source_path: r.source_path,
                    source_symbol_key: r.source_symbol_key,
                    resolution_status: r.status,
                    resolution_reason: r.reason,
                    resolution_method: r.method,
                    confidence: r.confidence,
                    source_sha256: r.source_sha256,
                    target_sha256: r.target_sha256,
                    target_path_snapshot: r.target_path_snapshot,
                    target_symbol_key_snapshot: r.target_symbol_key_snapshot,
                    index_version: r.index_version,
                    graph_version: r.graph_version,
                    candidates: r
                        .candidates
                        .into_iter()
                        .map(|candidate| RelatedCandidate {
                            path: candidate.path,
                            symbol_key: candidate.symbol_key,
                            sha256: candidate.sha256,
                            reason: candidate.reason,
                            rank: candidate.rank,
                        })
                        .collect(),
                })
                .collect::<Vec<_>>();
            related.sort_by(|a, b| {
                a.path
                    .cmp(&b.path)
                    .then_with(|| a.symbol_key.cmp(&b.symbol_key))
                    .then_with(|| a.relation.cmp(&b.relation))
                    .then_with(|| a.edge_id.cmp(&b.edge_id))
            });
            related.dedup_by(|a, b| {
                a.path == b.path
                    && a.symbol_key == b.symbol_key
                    && a.relation == b.relation
                    && a.source_path == b.source_path
            });
            related.truncate(request.related_limit as usize);
            result.related = related;
        }
    }
    Ok(SearchResponse {
        project_id: request.project_id,
        query: request.query,
        terms,
        index_version: published.map(|v| v.0),
        graph_version: publication.as_ref().and_then(|v| v.1),
        resolver_version: publication.and_then(|v| v.2),
        results,
    })
}

/// Validate search scope, query, filters, and bounded result size.
/// Kiểm tra scope, query, filter và giới hạn kết quả tìm kiếm.
fn validate(request: &SearchRequest) -> Result<(), CodeIndexError> {
    if request.project_id == 0 {
        return Err(CodeIndexError::ScopeViolation);
    }
    if request.query.trim().is_empty() {
        return Err(CodeIndexError::InvalidSource(
            "search query is required".into(),
        ));
    }
    if request.query.chars().count() > MAX_QUERY_CHARS {
        return Err(CodeIndexError::InvalidSource(
            "search query is too long".into(),
        ));
    }
    if request.limit == 0 || request.limit > MAX_SEARCH_LIMIT {
        return Err(CodeIndexError::InvalidSource(
            "search limit must be between 1 and 50".into(),
        ));
    }
    if request.related_limit == 0 || request.related_limit > MAX_SEARCH_LIMIT {
        return Err(CodeIndexError::InvalidSource(
            "related limit must be between 1 and 50".into(),
        ));
    }
    if request.relation.as_deref().is_some_and(|relation| {
        !matches!(
            relation,
            "imports" | "dependencies" | "calls" | "references" | "tests"
        )
    }) {
        return Err(CodeIndexError::InvalidSource(
            "unsupported graph relation".into(),
        ));
    }
    if request
        .path_prefix
        .as_deref()
        .is_some_and(|p| p.contains("..") || p.starts_with('/'))
    {
        return Err(CodeIndexError::InvalidSource(
            "path prefix must be relative".into(),
        ));
    }
    Ok(())
}

/// Normalize Vietnamese/English deterministic search terms and aliases.
/// Chuẩn hóa terms và alias Việt/Anh theo cách deterministic.
/// Preserves raw identifier tokens (including snake_case) alongside split parts so exact symbol names rank first.
/// Giữ token định danh gốc (gồm snake_case) cùng các phần tách để khớp chính xác tên symbol được xếp cao nhất.
pub fn normalize(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lowered = query.to_lowercase();
    for raw in lowered.split_whitespace() {
        let token = raw.trim_matches(|c: char| c == ',' || c == '.' || c == ';');
        if !token.is_empty()
            && (token.contains('_') || token.contains('-'))
            && !out.iter().any(|x| x == token)
        {
            out.push(token.into());
        }
    }
    let normalized = lowered.replace(['_', '-'], " ");
    let words: Vec<_> = normalized.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let phrase = if i + 1 < words.len() {
            format!("{} {}", words[i], words[i + 1])
        } else {
            String::new()
        };
        let aliases: Vec<&str> = match phrase.as_str() {
            "đăng ký" => {
                i += 2;
                vec!["register", "registration", "signup"]
            }
            "đăng nhập" => {
                i += 2;
                vec!["login", "signin", "authenticate"]
            }
            "người dùng" => {
                i += 2;
                vec!["user", "account"]
            }
            "mật khẩu" => {
                i += 2;
                vec!["password", "hash_password", "verify_password"]
            }
            "vai trò" => {
                i += 2;
                vec!["role"]
            }
            _ => {
                let token = words[i].trim_matches(|c: char| c == ',' || c == '.' || c == ';');
                i += 1;
                match token {
                    "quyền" => vec!["permission", "authorization"],
                    "hàm" => vec!["function", "method"],
                    other => vec![other],
                }
            }
        };
        for alias in aliases {
            if !alias.is_empty() && !out.iter().any(|x| x == alias) {
                out.push(alias.into());
            }
        }
    }
    /*
    for raw in query.to_lowercase().split_whitespace() {
        let token = raw.trim_matches(|c: char| c == ',' || c == '.' || c == ';');
        if token.is_empty() {
            continue;
        }
        let aliases = match token {
            "đăng" | "đăng_ký" | "ký" => vec!["register", "registration", "signup"],
            "nhập" | "đăng_nhập" => vec!["login", "signin", "authenticate"],
            "người" | "người_dùng" => vec!["user", "account"],
            "mật" | "mật_khẩu" => vec!["password", "hash_password", "verify_password"],
            "vai" | "vai_trò" => vec!["role"],
            "quyền" => vec!["permission", "authorization"],
            "hàm" => vec!["function", "method"],
            other => vec![other],
        };
        for alias in aliases {
            if !out.iter().any(|x| x == alias) {
                out.push(alias.into())
            }
        }
    }
    */
    out
}

/// Score one indexed row and discard rows with no matching metadata.
/// Chấm điểm một row index và bỏ row không khớp metadata.
fn rank(
    row: crate::modules::code_index::search_repository::SearchRow,
    terms: &[String],
    published: Option<&(u64, String)>,
) -> Option<SearchResult> {
    let mut score = 0;
    let mut fields = Vec::new();
    let path = row.path.to_lowercase();
    let language = row.language.clone().unwrap_or_default().to_lowercase();
    for term in terms {
        if row
            .symbol_key
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case(term))
        {
            score += 100;
            fields.push(MatchedField::SymbolKey)
        } else if row
            .name
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case(term))
        {
            score += 80;
            fields.push(MatchedField::SymbolName)
        } else if row
            .symbol_summary
            .as_deref()
            .is_some_and(|v| v.to_lowercase().contains(term))
        {
            score += 35;
            fields.push(MatchedField::SymbolSummary)
        } else if row
            .signature
            .as_deref()
            .is_some_and(|v| v.to_lowercase().contains(term))
        {
            score += 30;
            fields.push(MatchedField::Signature)
        } else if row
            .kind
            .as_deref()
            .is_some_and(|v| v.to_lowercase().contains(term))
        {
            score += 20;
            fields.push(MatchedField::SymbolKind)
        } else if path.contains(term) {
            score += 25;
            fields.push(MatchedField::Path)
        } else if language == *term {
            score += 10;
            fields.push(MatchedField::Language)
        } else if row
            .file_summary
            .as_deref()
            .is_some_and(|v| v.to_lowercase().contains(term))
        {
            score += 20;
            fields.push(MatchedField::FileSummary)
        } else if row
            .symbol_key
            .as_deref()
            .is_some_and(|v| v.to_lowercase().contains(term))
        {
            score += 20;
            fields.push(MatchedField::SymbolKey)
        }
    }
    fields.sort_by_key(|f| format!("{f:?}"));
    fields.dedup_by_key(|f| format!("{f:?}"));
    if score == 0 {
        return None;
    }
    let current = published.is_some_and(|(v, status)| {
        status == "ready"
            && row.index_version <= *v
            && row
                .symbol_key
                .as_ref()
                .is_none_or(|_| row.content_sha256.as_deref() == Some(row.sha256.as_str()))
    });
    Some(SearchResult {
        path: row.path,
        symbol_key: row.symbol_key,
        name: row.name,
        kind: row.kind,
        language: row.language,
        score,
        matched_fields: fields,
        sha256: row.sha256,
        index_version: row.index_version,
        status: if current {
            SearchResultStatus::Current
        } else {
            SearchResultStatus::Stale
        },
        related: Vec::new(),
        start_line: row.start_line,
        end_line: row.end_line,
    })
}

/// Apply relative score cutoff and per-file cap while keeping deterministic order.
/// Áp dụng ngưỡng cắt điểm tương đối và giới hạn mỗi file mà vẫn giữ thứ tự deterministic.
fn select_relevant_results(results: Vec<SearchResult>, limit: usize) -> Vec<SearchResult> {
    let Some(top_score) = results.first().map(|item| item.score) else {
        return Vec::new();
    };
    let min_score = if top_score >= RELATIVE_CUTOFF_MIN_TOP_SCORE {
        (top_score * RELATIVE_CUTOFF_PERCENT) / 100
    } else {
        1
    };
    let mut per_file: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut selected = Vec::with_capacity(limit.min(results.len()));
    for item in results {
        if item.score < min_score {
            break;
        }
        let count = per_file.entry(item.path.clone()).or_insert(0);
        if *count >= MAX_RESULTS_PER_FILE {
            continue;
        }
        *count += 1;
        selected.push(item);
        if selected.len() >= limit {
            break;
        }
    }
    selected
}

/// Normalize a relative file or directory path for exact/prefix SQL matching.
/// Chuẩn hóa path file hoặc thư mục tương đối để match SQL exact/prefix.
fn normalize_prefix(prefix: &str) -> String {
    prefix.trim().trim_matches('/').to_owned()
}

#[cfg(test)]
mod tests {
    use super::normalize;

    /// Verify Vietnamese aliases expand deterministically without duplicate terms.
    /// Kiểm tra alias tiếng Việt mở rộng deterministic và không trùng term.
    #[test]
    fn normalizes_vietnamese_aliases() {
        let terms = normalize("  đăng ký user  ");
        assert!(terms.contains(&"register".into()));
        assert!(terms.contains(&"user".into()));
        assert_eq!(terms.iter().filter(|term| *term == "register").count(), 1);
    }

    /// Verify multi-word Vietnamese phrases use longest-match aliases.
    /// Kiểm tra cụm tiếng Việt dùng alias longest-match.
    #[test]
    fn normalizes_phrases_without_source_tokens() {
        let terms = normalize("đăng nhập người dùng mật khẩu");
        assert!(terms.contains(&"login".into()));
        assert!(terms.contains(&"user".into()));
        assert!(terms.contains(&"password".into()));
        assert!(!terms.contains(&"đăng".into()));
    }

    /// Verify qualified Rust symbols remain searchable as one technical token.
    /// Kiểm tra symbol Rust qualified vẫn được giữ thành một token kỹ thuật.
    #[test]
    fn preserves_qualified_symbol() {
        assert!(normalize("AuthService::register").contains(&"authservice::register".into()));
    }

    /// Verify snake_case identifiers preserve their raw token alongside split parts.
    /// Kiểm tra tên hàm snake_case giữ token gốc cùng các phần tách.
    #[test]
    fn preserves_snake_case_identifier() {
        let terms = normalize("resolve_project_id");
        assert!(terms.contains(&"resolve_project_id".into()));
        assert!(terms.contains(&"resolve".into()));
        assert!(terms.contains(&"project".into()));
    }

    /// Verify relative score cutoff drops low-score noise and caps results per file.
    /// Kiểm tra ngưỡng cắt điểm tương đối loại nhiễu điểm thấp và giới hạn mỗi file.
    #[test]
    fn selects_relevant_results_with_cutoff_and_per_file_cap() {
        let make = |path: &str, name: &str, score: i64| super::SearchResult {
            path: path.into(),
            symbol_key: Some(format!("{path}::{name}")),
            name: Some(name.into()),
            kind: Some("function".into()),
            language: Some("rust".into()),
            score,
            matched_fields: vec![],
            sha256: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
            index_version: 1,
            status: super::SearchResultStatus::Current,
            related: vec![],
            start_line: Some(1),
            end_line: Some(2),
        };
        let selected = super::select_relevant_results(
            vec![
                make("src/a.rs", "f1", 100),
                make("src/a.rs", "f2", 90),
                make("src/a.rs", "f3", 80),
                make("src/a.rs", "f4", 75),
                make("src/b.rs", "g1", 50),
                make("src/c.rs", "noise", 30),
            ],
            10,
        );
        let keys: Vec<_> = selected.iter().filter_map(|r| r.name.as_deref()).collect();
        assert_eq!(keys, vec!["f1", "f2", "f3", "g1"]);
    }
}
