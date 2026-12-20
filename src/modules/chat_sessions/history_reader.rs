//! Authorized history search in MariaDB and checksum-verified, lock-free JSONL readers.
//! Search history có quyền trong MariaDB và reader JSONL xác minh checksum không re-enter lock.
use super::{message_store as store, model::ChatSession, repository, service::db_error, timeline};
use crate::{
    modules::{
        agent_profiles::repository::AgentProfileRepository, files::service::FileService,
        roles::repository::RoleRepository, users::repository::UserRepository,
    },
    shared::error::AppError,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySql, MySqlPool, QueryBuilder};

/// Host-only identity for history operations, never deserialized from tool arguments.
/// Identity history chỉ host cấp, không deserialize từ argument tool.
#[derive(Clone)]
pub(crate) struct HistoryContext {
    pub owner: u64,
    pub project: u64,
    pub profile: u64,
    pub profile_version: Option<u64>,
    pub session: String,
}

/// Carry bound request and snapshot pagination state; untrusted cursor never grants scope.
/// Giữ request và snapshot phân trang; cursor không đáng tin không cấp quyền scope.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    binding: String,
    offset: u64,
    watermark: u64,
    fragment: usize,
    snapshot: String,
}

/// Bind every cursor to exact host identity, tool and arguments excluding the cursor itself.
/// Bind cursor vào identity host, tool và argument chính xác trừ chính cursor.
fn binding(context: &HistoryContext, tool: &str, args: &Value) -> String {
    let mut args = args.clone();
    if let Some(map) = args.as_object_mut() {
        map.remove("cursor");
    }
    store::hash(
        format!(
            "{}:{}:{}:{}:{tool}:{args}",
            context.owner, context.project, context.profile, context.session
        )
        .as_bytes(),
    )
}

/// Encode bounded opaque cursor state without allowing paths or authority overrides.
/// Encode state cursor opaque bounded, không cho override path hoặc quyền.
fn encode(cursor: &Cursor) -> Result<String, AppError> {
    Ok(serde_json::to_vec(cursor)
        .map_err(|_| AppError::ServiceUnavailable)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Reject malformed, oversized or context-mismatched cursors before querying history.
/// Từ chối cursor sai định dạng, quá lớn hoặc sai context trước truy vấn history.
fn decode(args: &Value, bound: &str) -> Result<Option<Cursor>, AppError> {
    let Some(value) = args.get("cursor") else {
        return Ok(None);
    };
    let value = value.as_str().ok_or_else(invalid)?;
    if value.len() > 8192 || value.len() % 2 != 0 || !value.is_ascii() {
        return Err(invalid());
    }
    let bytes: Result<Vec<u8>, _> = (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16))
        .collect();
    let cursor: Cursor =
        serde_json::from_slice(&bytes.map_err(|_| invalid())?).map_err(|_| invalid())?;
    if cursor.binding != bound || cursor.offset > 1_000_000 {
        return Err(invalid());
    }
    Ok(Some(cursor))
}

/// Report input errors without including history, credentials or cursor payloads.
/// Báo lỗi input không kèm history, credential hoặc payload cursor.
fn invalid() -> AppError {
    AppError::BadRequest("Invalid history tool arguments or cursor".into())
}

/// Recheck current principal, project and profile without acquiring the chat writer lock.
/// Kiểm tra lại principal/project/profile hiện tại, không lấy lock writer chat.
async fn authorize(pool: &MySqlPool, context: &HistoryContext) -> Result<(), AppError> {
    let user = UserRepository::find_by_id(pool, context.owner)
        .await
        .map_err(db_error)?;
    let roles = RoleRepository::find_by_user_id(pool, context.owner)
        .await
        .map_err(db_error)?;
    let active: Option<bool> = sqlx::query_scalar("SELECT is_active FROM projects WHERE id=?")
        .bind(context.project)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?;
    let profile = AgentProfileRepository::find_by_id(pool, context.profile)
        .await
        .map_err(db_error)?;
    if !user.is_some_and(|u| u.is_active)
        || !roles
            .iter()
            .any(|r| r.role_key.eq_ignore_ascii_case("admin"))
        || active != Some(true)
        || !profile.is_some_and(|p| p.enabled && Some(p.version) == context.profile_version)
    {
        return Err(AppError::Forbidden);
    }
    // Current session must still belong to this exact host identity and pinned profile.
    // Session hiện tại vẫn phải thuộc đúng identity host và profile đã pin.
    let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM chat_sessions WHERE id=? AND owner_user_id=? AND project_id=? AND profile_id=? AND profile_version=? AND deleting=0)")
        .bind(&context.session).bind(context.owner).bind(context.project).bind(context.profile).bind(context.profile_version).fetch_one(pool).await.map_err(db_error)?;
    if !valid {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Append owner/project and participation guards before any search result is selected.
/// Thêm guard owner/project/participation trước khi chọn bất kỳ kết quả search nào.
fn scope<'a>(
    query: &mut QueryBuilder<'a, MySql>,
    context: &'a HistoryContext,
    session: Option<&'a str>,
) {
    query.push(" s.owner_user_id=").push_bind(context.owner).push(" AND s.project_id=").push_bind(context.project).push(" AND s.deleting=0 AND (s.id=").push_bind(&context.session)
        .push(" OR EXISTS(SELECT 1 FROM chat_session_participants p WHERE p.owner_user_id=s.owner_user_id AND p.project_id=s.project_id AND p.session_id=s.id AND p.profile_id=").push_bind(context.profile).push("))");
    if let Some(session) = session {
        query.push(" AND s.id=").push_bind(session);
    }
}

/// Validate tool arguments and serve one bounded search/read page through shared domain readers.
/// Kiểm tra argument và trả một trang search/read bounded qua reader domain dùng chung.
pub(crate) async fn call(
    pool: &MySqlPool,
    files: &FileService,
    context: &HistoryContext,
    tool: &str,
    args: &Value,
) -> Result<Value, AppError> {
    authorize(pool, context).await?;
    let allowed: &[&str] = if tool == "session_search" {
        &[
            "query",
            "scope",
            "session_id",
            "match_mode",
            "limit",
            "cursor",
        ]
    } else {
        &[
            "session_id",
            "view",
            "before_sequence",
            "after_sequence",
            "limit",
            "cursor",
        ]
    };
    let object = args.as_object().ok_or_else(invalid)?;
    if object.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid());
    }
    for name in [
        "query",
        "scope",
        "session_id",
        "match_mode",
        "view",
        "cursor",
    ] {
        if args.get(name).is_some_and(|v| !v.is_string()) {
            return Err(invalid());
        }
    }
    for name in ["limit", "before_sequence", "after_sequence"] {
        if args.get(name).is_some_and(|v| v.as_u64().is_none()) {
            return Err(invalid());
        }
    }
    if args.get("before_sequence").is_some() && args.get("after_sequence").is_some() {
        return Err(invalid());
    }
    if let Some(id) = args["session_id"].as_str() {
        store::validate_id(id)?;
    }
    let limit = args["limit"].as_u64().unwrap_or(10);
    if !(1..=50).contains(&limit) {
        return Err(invalid());
    }
    if tool == "session_search" {
        search(pool, context, args, limit).await
    } else {
        read(pool, files, context, args, limit as usize).await
    }
}

/// Search user-only SQL projection; canonical files are not rescanned on search requests.
/// Search projection SQL chỉ user; không quét lại file canonical cho mỗi request search.
async fn search(
    pool: &MySqlPool,
    context: &HistoryContext,
    args: &Value,
    limit: u64,
) -> Result<Value, AppError> {
    let query = args["query"].as_str().unwrap_or("");
    if query.len() > 512 {
        return Err(invalid());
    }
    let mode = args["match_mode"].as_str().unwrap_or("terms");
    if !["terms", "substring"].contains(&mode) {
        return Err(invalid());
    }
    let requested = args["session_id"].as_str();
    let selected = match args["scope"].as_str().unwrap_or("participated") {
        "current" => {
            if requested.is_some_and(|s| s != context.session) {
                return Err(invalid());
            }
            Some(context.session.as_str())
        }
        "participated" => requested,
        _ => return Err(invalid()),
    };
    if let Some(id) = selected {
        permitted(pool, context, id).await?;
    }
    let bound = binding(context, "session_search", args);
    let cursor = decode(args, &bound)?;
    let snapshot = search_snapshot(pool, context, selected).await?;
    if cursor.as_ref().is_some_and(|c| c.snapshot != snapshot) {
        return Err(AppError::Conflict(
            "History search snapshot changed; start a new search".into(),
        ));
    }
    let maxid: u64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(MAX(id),0) AS UNSIGNED) FROM chat_user_messages WHERE owner_user_id=? AND project_id=?",
    )
    .bind(context.owner)
    .bind(context.project)
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    let watermark = cursor.as_ref().map_or(maxid, |c| c.watermark);
    let offset = cursor.as_ref().map_or(0, |c| c.offset);
    if !query.is_empty() && mode == "substring" {
        return substring(
            pool, context, args, selected, query, limit, offset, watermark, bound, snapshot,
        )
        .await;
    }
    let mut q = QueryBuilder::<MySql>::new(if query.is_empty() {
        "SELECT CAST(s.id AS CHAR CHARACTER SET utf8mb4) AS session_id,LEFT(s.title,64) AS title,NULL AS turn_sequence,NULL AS request_id,NULL AS content,0e0 AS score FROM chat_sessions s WHERE"
    } else {
        "SELECT CAST(s.id AS CHAR CHARACTER SET utf8mb4) AS session_id,LEFT(s.title,64) AS title,m.turn_sequence,CAST(m.request_id AS CHAR CHARACTER SET utf8mb4) AS request_id,LEFT(m.content,192) AS content,"
    });
    if !query.is_empty() {
        if mode == "terms" {
            q.push("MATCH(m.content) AGAINST (")
                .push_bind(query)
                .push(" IN NATURAL LANGUAGE MODE)");
        } else {
            q.push("0e0");
        }
        q.push(" AS score FROM chat_user_messages m JOIN chat_sessions s ON s.id=m.session_id AND s.owner_user_id=m.owner_user_id AND s.project_id=m.project_id JOIN chat_user_message_index_state i ON i.session_id=s.id AND i.owner_user_id=s.owner_user_id AND i.project_id=s.project_id WHERE m.id<=").push_bind(watermark).push(" AND s.pending_sha256 IS NULL AND i.source_file_sha256=s.file_sha256 AND i.indexed_through_sequence=s.last_sequence AND ");
    }
    scope(&mut q, context, selected);
    if !query.is_empty() {
        if mode == "terms" {
            q.push(" AND MATCH(m.content) AGAINST (")
                .push_bind(query)
                .push(" IN NATURAL LANGUAGE MODE)");
        } else {
            let pattern = format!(
                "%{}%",
                query
                    .replace('!', "!!")
                    .replace('%', "!%")
                    .replace('_', "!_")
            );
            q.push(" AND m.content LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '!'");
        }
    }
    q.push(" ORDER BY (s.id=")
        .push_bind(&context.session)
        .push(") DESC,score DESC,s.updated_at DESC,s.id DESC");
    if !query.is_empty() {
        q.push(",m.turn_sequence DESC");
    }
    q.push(" LIMIT ")
        .push_bind(limit + 1)
        .push(" OFFSET ")
        .push_bind(offset);
    #[derive(sqlx::FromRow)]
    struct Hit {
        session_id: String,
        title: Option<String>,
        turn_sequence: Option<u64>,
        request_id: Option<String>,
        content: Option<String>,
        score: f64,
    }
    let mut hits: Vec<Hit> = q.build_query_as().fetch_all(pool).await.map_err(db_error)?;
    let mut more = hits.len() > limit as usize;
    hits.truncate(limit as usize);
    let mut items = Vec::new();
    let mut used = 0;
    let mut consumed = 0u64;
    for h in hits {
        let item = json!({"session_id":h.session_id,"title":h.title,"current":h.session_id==context.session,"turn_sequence":h.turn_sequence,"request_id":h.request_id,"snippet":h.content,"score":h.score});
        let size = serde_json::to_vec(&item).map_err(|_| invalid())?.len();
        if used + size > 24000 {
            more = true;
            break;
        }
        used += size;
        consumed += 1;
        items.push(item);
    }
    let mut coverage = QueryBuilder::<MySql>::new(
        "SELECT COUNT(*) FROM chat_sessions s LEFT JOIN chat_user_message_index_state i ON i.session_id=s.id AND i.owner_user_id=s.owner_user_id AND i.project_id=s.project_id WHERE ",
    );
    scope(&mut coverage, context, selected);
    coverage.push(" AND (i.session_id IS NULL OR s.pending_sha256 IS NOT NULL OR i.source_file_sha256<>s.file_sha256 OR i.indexed_through_sequence<>s.last_sequence)");
    let missing: i64 = coverage
        .build_query_scalar()
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
    let next = if more {
        Some(encode(&Cursor {
            binding: bound,
            offset: offset + consumed,
            watermark,
            fragment: 0,
            snapshot: snapshot.clone(),
        })?)
    } else {
        None
    };
    Ok(
        json!({"items":items,"search_mode":mode,"matched_source":"user_message","next_cursor":next,"index_incomplete":missing>0,"sessions_not_indexed":missing,"limitations":if mode=="terms"{"MariaDB FULLTEXT token/stopword/collation rules apply; not substring search"}else{"literal substring SQL search"}}),
    )
}

/// Resolve one authorized row without re-entering its writer advisory lock.
/// Resolve row đủ quyền mà không lấy lại advisory lock writer của session.
async fn permitted(
    pool: &MySqlPool,
    context: &HistoryContext,
    id: &str,
) -> Result<ChatSession, AppError> {
    let mut q = QueryBuilder::<MySql>::new(
        "SELECT CAST(s.id AS CHAR CHARACTER SET utf8mb4) FROM chat_sessions s WHERE ",
    );
    scope(&mut q, context, Some(id));
    let found: Option<String> = q
        .build_query_scalar()
        .fetch_optional(pool)
        .await
        .map_err(db_error)?;
    if found.is_none() {
        return Err(AppError::NotFound);
    }
    let mut conn = pool.acquire().await.map_err(db_error)?;
    repository::find(&mut conn, context.owner, context.project, id)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound)
}

/// Read canonical snapshots without side effects and paginate oversized records as UTF-8 fragments.
/// Đọc snapshot canonical không side effect, phân trang record quá lớn bằng fragment UTF-8.
async fn read(
    pool: &MySqlPool,
    files: &FileService,
    context: &HistoryContext,
    args: &Value,
    limit: usize,
) -> Result<Value, AppError> {
    let id = args["session_id"].as_str().unwrap_or(&context.session);
    let row = permitted(pool, context, id).await?;
    if row.message_file != store::path(id)? || row.pending_sha256.is_some() {
        return Err(AppError::Conflict(
            "History snapshot requires reconciliation".into(),
        ));
    }
    let bytes = store::read(files, context.project, id)
        .await
        .map_err(store::file_error)?;
    let sha = store::hash(&bytes);
    if row.file_sha256.as_deref() != Some(&sha) {
        return Err(AppError::Conflict("History snapshot changed; retry".into()));
    }
    let turns = store::decode(&bytes, row.last_sequence)?;
    let view = args["view"].as_str().unwrap_or("conversation");
    let mut records: Vec<(u64, Value)> = match view {
        "conversation" => turns
            .iter()
            .map(|t| Ok((t.sequence, serde_json::to_value(t).map_err(|_| invalid())?)))
            .collect::<Result<_, AppError>>()?,
        "timeline" => {
            if row.timeline_pending_sha256.is_some() {
                return Err(AppError::Conflict(
                    "History timeline requires reconciliation".into(),
                ));
            }
            let bytes = timeline::read(files, context.project, id)
                .await
                .map_err(store::file_error)?;
            if row.timeline_sha256.as_deref() != Some(&store::hash(&bytes)) {
                return Err(timeline::corrupt());
            }
            let mut events = timeline::decode(&bytes, id)?;
            timeline::hydrate_messages(&mut events, &turns);
            events
                .into_iter()
                .map(|e| {
                    Ok((
                        e.session_sequence,
                        serde_json::to_value(e).map_err(|_| invalid())?,
                    ))
                })
                .collect::<Result<_, AppError>>()?
        }
        _ => return Err(invalid()),
    };
    let bound = binding(context, "session_read", args);
    let cursor = decode(args, &bound)?;
    let watermark = cursor
        .as_ref()
        .map_or(records.last().map_or(0, |r| r.0), |c| c.watermark);
    // Anchor only the published prefix; this tool's own new timeline events must not stale its cursor.
    // Chỉ neo prefix đã publish; event timeline mới của chính tool không được làm stale cursor.
    let prefix: Vec<_> = records
        .iter()
        .filter(|(sequence, _)| *sequence <= watermark)
        .collect();
    let snapshot = store::hash(&serde_json::to_vec(&prefix).map_err(|_| invalid())?);
    if cursor.as_ref().is_some_and(|c| c.snapshot != snapshot) {
        return Err(AppError::Conflict(
            "History cursor snapshot changed; start a new page".into(),
        ));
    }
    records.retain(|(s, _)| {
        *s <= watermark
            && args["before_sequence"].as_u64().is_none_or(|v| *s < v)
            && args["after_sequence"].as_u64().is_none_or(|v| *s > v)
    });
    let forward = args.get("after_sequence").is_some();
    if !forward {
        records.reverse();
    }
    let offset = cursor.as_ref().map_or(0, |c| c.offset) as usize;
    let fragment = cursor.as_ref().map_or(0, |c| c.fragment);
    let mut items = Vec::new();
    let mut used = 0usize;
    let mut next = None;
    for (position, (sequence, record)) in records.iter().enumerate().skip(offset) {
        if items.len() >= limit {
            next = Some((position, 0));
            break;
        }
        let serialized = serde_json::to_string(record).map_err(|_| invalid())?;
        let start = if position == offset { fragment } else { 0 };
        if start > serialized.len() || !serialized.is_char_boundary(start) {
            return Err(invalid());
        }
        if serialized.len() > 24000 {
            if !items.is_empty() {
                next = Some((position, 0));
                break;
            }
            let mut end = (start + 12000).min(serialized.len());
            while !serialized.is_char_boundary(end) {
                end -= 1;
            }
            items.push(json!({"sequence":sequence,"encoding":"json_utf8_fragment","byte_offset":start,"text":&serialized[start..end],"complete":end==serialized.len()}));
            next = if end < serialized.len() {
                Some((position, end))
            } else if position + 1 < records.len() {
                Some((position + 1, 0))
            } else {
                None
            };
            break;
        }
        if start != 0 {
            return Err(invalid());
        }
        if used + serialized.len() > 24000 {
            next = Some((position, 0));
            break;
        }
        used += serialized.len();
        items.push(record.clone());
    }
    if !forward && fragment == 0 && items.iter().all(|v| v.get("encoding").is_none()) {
        items.reverse();
    }
    let next_cursor = next
        .map(|(offset, fragment)| {
            encode(&Cursor {
                binding: bound,
                offset: offset as u64,
                watermark,
                fragment,
                snapshot,
            })
        })
        .transpose()?;
    Ok(
        json!({"session_id":id,"view":view,"snapshot_watermark":watermark,"items":items,"next_cursor":next_cursor,"direction":if forward{"forward"}else{"backward"}}),
    )
}

/// Scan a bounded SQL candidate page for literal substring matches, with resumable progress.
/// Quét trang candidate SQL bounded cho substring literal, có tiến độ tiếp tục được.
async fn substring(
    pool: &MySqlPool,
    context: &HistoryContext,
    args: &Value,
    selected: Option<&str>,
    query: &str,
    limit: u64,
    offset: u64,
    watermark: u64,
    bound: String,
    snapshot: String,
) -> Result<Value, AppError> {
    let pattern = format!(
        "%{}%",
        query
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    );
    let mut q = QueryBuilder::<MySql>::new(
        "SELECT CAST(s.id AS CHAR CHARACTER SET utf8mb4) AS session_id,LEFT(s.title,64) AS title,m.turn_sequence,CAST(m.request_id AS CHAR CHARACTER SET utf8mb4) AS request_id,LEFT(m.content,192) AS snippet,(m.content LIKE ",
    );
    q.push_bind(pattern).push(" ESCAPE '!') AS matched FROM chat_user_messages m JOIN chat_sessions s ON s.id=m.session_id AND s.owner_user_id=m.owner_user_id AND s.project_id=m.project_id JOIN chat_user_message_index_state i ON i.session_id=s.id AND i.owner_user_id=s.owner_user_id AND i.project_id=s.project_id WHERE m.id<=").push_bind(watermark).push(" AND s.pending_sha256 IS NULL AND i.source_file_sha256=s.file_sha256 AND i.indexed_through_sequence=s.last_sequence AND ");
    scope(&mut q, context, selected);
    q.push(" ORDER BY (s.id=")
        .push_bind(&context.session)
        .push(") DESC,m.id DESC LIMIT 129 OFFSET ")
        .push_bind(offset);
    #[derive(sqlx::FromRow)]
    struct Candidate {
        session_id: String,
        title: Option<String>,
        turn_sequence: u64,
        request_id: String,
        snippet: String,
        matched: i64,
    }
    let candidates: Vec<Candidate> = q.build_query_as().fetch_all(pool).await.map_err(db_error)?;
    let total = candidates.len();
    let mut consumed = 0u64;
    let mut items = Vec::new();
    let mut bytes_used = 0usize;
    for row in candidates.into_iter().take(128) {
        consumed += 1;
        if row.matched != 0 {
            let item = json!({"session_id":row.session_id,"title":row.title,"current":row.session_id==context.session,"turn_sequence":row.turn_sequence,"request_id":row.request_id,"snippet":row.snippet});
            let bytes = serde_json::to_vec(&item).map_err(|_| invalid())?.len();
            if bytes_used + bytes > 24000 {
                consumed -= 1;
                break;
            }
            bytes_used += bytes;
            items.push(item);
        }
        if items.len() >= limit as usize {
            break;
        }
    }
    let more = (consumed as usize) < total;
    let next = if more {
        Some(encode(&Cursor {
            binding: bound,
            offset: offset + consumed,
            watermark,
            fragment: 0,
            snapshot: snapshot.clone(),
        })?)
    } else {
        None
    };
    let mut coverage = QueryBuilder::<MySql>::new(
        "SELECT COUNT(*) FROM chat_sessions s LEFT JOIN chat_user_message_index_state i ON i.session_id=s.id AND i.owner_user_id=s.owner_user_id AND i.project_id=s.project_id WHERE ",
    );
    scope(&mut coverage, context, selected);
    coverage.push(" AND (i.session_id IS NULL OR s.pending_sha256 IS NOT NULL OR i.source_file_sha256<>s.file_sha256 OR i.indexed_through_sequence<>s.last_sequence)");
    let missing: i64 = coverage
        .build_query_scalar()
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
    let _ = args;
    Ok(
        json!({"items":items,"search_mode":"substring","matched_source":"user_message","next_cursor":next,"scan_incomplete":more,"scanned_candidates":consumed,"index_incomplete":missing>0,"sessions_not_indexed":missing}),
    )
}

/// Anchor pagination to scoped session metadata and reject concurrent append/delete changes.
/// Neo phân trang vào metadata session đúng scope, từ chối append/delete đồng thời.
async fn search_snapshot(
    pool: &MySqlPool,
    context: &HistoryContext,
    selected: Option<&str>,
) -> Result<String, AppError> {
    let mut q = QueryBuilder::<MySql>::new(
        "SELECT COUNT(*),COALESCE(CAST(SUM(s.last_sequence) AS CHAR),'0'),COALESCE(MAX(CAST(s.updated_at AS CHAR)),'') FROM chat_sessions s WHERE ",
    );
    scope(&mut q, context, selected);
    let tuple: (i64, String, String) =
        q.build_query_as().fetch_one(pool).await.map_err(db_error)?;
    Ok(store::hash(format!("{tuple:?}").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Cursor scope is fixed to the host identity and exact query, never a source of authority.
    /// Scope cursor cố định theo identity host/query chính xác, không dùng để cấp quyền.
    #[test]
    fn history_cursor_binding_rejects_scope_changes() {
        let context = HistoryContext {
            owner: 7,
            project: 10,
            profile: 2,
            profile_version: Some(1),
            session: "abcdefabcdef".into(),
        };
        let args = json!({"query":"tiếng Việt","limit":10});
        let bound = binding(&context, "session_search", &args);
        let value = encode(&Cursor {
            binding: bound.clone(),
            offset: 10,
            watermark: 42,
            fragment: 0,
            snapshot: "snapshot".into(),
        })
        .unwrap();
        let mut request = args.clone();
        request["cursor"] = json!(value);
        assert_eq!(decode(&request, &bound).unwrap().unwrap().offset, 10);
        let other = HistoryContext {
            profile: 3,
            ..context.clone()
        };
        assert!(decode(&request, &binding(&other, "session_search", &args)).is_err());
        assert!(decode(&request, &binding(&context, "session_read", &args)).is_err());
        assert!(decode(&json!({"cursor":"é"}), &bound).is_err());
        assert!(decode(&json!({"cursor":"zz"}), &bound).is_err());
    }
}
