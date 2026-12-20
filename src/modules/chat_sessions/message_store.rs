//! Bounded JSONL storage using only the project FileService.
//! Lưu JSONL bounded chỉ qua FileService project.

use super::model::ChatTurn;
use crate::{
    modules::files::{checksum, error::FileServiceError, service::FileService},
    shared::error::AppError,
};

pub(super) const MAX_FILE: usize = 8 * 1024 * 1024;
pub(super) const MAX_TURNS: usize = 1000;

/// Resolve only generated IDs into the reserved message directory.
/// Chỉ resolve ID được sinh vào thư mục message dành riêng.
pub(super) fn path(id: &str) -> Result<String, AppError> {
    validate_id(id)?;
    Ok(format!(".forgerust/messages/session-{id}.jsonl"))
}

/// Reject uppercase, path syntax or incorrect identifier lengths.
/// Từ chối chữ hoa, cú pháp path hoặc độ dài ID sai.
pub fn validate_id(id: &str) -> Result<(), AppError> {
    if id.len() != 12
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(AppError::BadRequest(
            "session_id must be 12 lowercase hex characters".into(),
        ));
    }
    Ok(())
}

/// Read a bounded generated path and preserve FileService failures.
/// Đọc path được sinh có giới hạn và giữ lỗi FileService.
pub(super) async fn read(
    files: &FileService,
    project: u64,
    id: &str,
) -> Result<Vec<u8>, FileServiceError> {
    let path = format!(".forgerust/messages/session-{id}.jsonl");
    files.read_file_bounded(project, &path, MAX_FILE).await
}

/// Atomically replace one generated JSONL file with checksum compare-and-swap.
/// Thay file JSONL atomic với so sánh checksum trước khi ghi.
pub(super) async fn write(
    files: &FileService,
    project: u64,
    id: &str,
    bytes: &[u8],
    expected: Option<&str>,
) -> Result<(), AppError> {
    if bytes.len() > MAX_FILE {
        return Err(AppError::BadRequest("Session file exceeds 8 MiB".into()));
    }
    files
        .write_file(project, &path(id)?, bytes, expected)
        .await
        .map_err(file_error)?;
    Ok(())
}

/// Decode complete physical JSONL lines and validate sequence/status consistency.
/// Decode dòng JSONL hoàn chỉnh và kiểm tra sequence/trạng thái nhất quán.
pub(super) fn decode(bytes: &[u8], sequence: u64) -> Result<Vec<ChatTurn>, AppError> {
    let invalid = || AppError::Conflict("Session transcript is corrupt".into());
    if bytes.len() > MAX_FILE || (!bytes.is_empty() && !bytes.ends_with(b"\n")) {
        return Err(invalid());
    }
    let mut turns: Vec<ChatTurn> = Vec::new();
    for line in bytes
        .strip_suffix(b"\n")
        .unwrap_or(bytes)
        .split(|b| *b == b'\n')
        .filter(|_| !bytes.is_empty())
    {
        if line.is_empty() || turns.len() >= MAX_TURNS {
            return Err(invalid());
        }
        let turn: ChatTurn = serde_json::from_slice(line).map_err(|_| invalid())?;
        if turn.schema_version != 1
            || turn.sequence != turns.len() as u64 + 1
            || turn.owner.content.trim().is_empty()
            || turn.owner.content.len() > 65_536
            || validate_id(&turn.request_id).is_err()
            || turns.iter().any(|old| old.request_id == turn.request_id)
        {
            return Err(invalid());
        }
        match turn.status.as_str() {
            "completed"
                if turn.agent.as_ref().is_some_and(|agent| {
                    !agent.content.trim().is_empty() && agent.content.len() <= 1_048_576
                }) && turn.error_code.is_none() => {}
            "pending" if turn.agent.is_none() && turn.error_code.is_none() => {}
            "failed" if turn.agent.is_none() && turn.error_code.is_some() => {}
            _ => return Err(invalid()),
        }
        if turns.last().is_some_and(|old| old.status == "pending") {
            return Err(invalid());
        }
        turns.push(turn);
    }
    if turns.len() as u64 != sequence {
        return Err(invalid());
    }
    Ok(turns)
}

/// Encode exchanges without literal line breaks inside a JSON string.
/// Encode lượt trao đổi không chứa xuống dòng vật lý trong chuỗi JSON.
pub(super) fn encode(turns: &[ChatTurn]) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    for turn in turns {
        serde_json::to_writer(&mut bytes, turn)
            .map_err(|_| AppError::InternalServerError("Session encoding failed".into()))?;
        bytes.push(b'\n');
        if bytes.len() > MAX_FILE {
            return Err(AppError::BadRequest("Session file exceeds 8 MiB".into()));
        }
    }
    decode(&bytes, turns.len() as u64)?;
    Ok(bytes)
}

/// Calculate the exact FileService-compatible SHA256 for database references.
/// Tính SHA256 khớp FileService để tham chiếu database.
pub(super) fn hash(bytes: &[u8]) -> String {
    checksum::calculate(bytes)
}

/// Map filesystem failures to central application errors without message content.
/// Ánh xạ lỗi filesystem về lỗi ứng dụng chung, không kèm nội dung message.
pub(super) fn file_error(error: FileServiceError) -> AppError {
    match error {
        FileServiceError::FileNotFound | FileServiceError::ProjectNotFound => AppError::NotFound,
        FileServiceError::WorkspaceBusy | FileServiceError::ChecksumMismatch { .. } => {
            AppError::Conflict("Session file changed or project files are busy".into())
        }
        _ => AppError::Conflict(
            "Session file is unavailable; verify project root and file integrity".into(),
        ),
    }
}
