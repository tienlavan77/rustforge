//! Canonical agent-visible chat capabilities; registry policy still grants execution authority.
//! Capability chat chuẩn cho agent; policy registry vẫn cấp quyền thực thi.

/// Stable order for the read-only catalog.
/// Thứ tự ổn định của catalog chỉ đọc.
pub(crate) const READ_TOOLS: [&str; 7] = [
    "file_read",
    "code_search",
    "code_read",
    "code_grep",
    "skills_discover",
    "skills_load",
    "skills_discover_and_load",
];

/// Staged edits never include host-only disk commit or subprocess execution.
/// Chỉnh sửa staged không bao gồm disk commit của host hay thực thi subprocess.
pub(crate) const EDIT_TOOLS: [&str; 10] = [
    "edit_begin",
    "edit_status",
    "edit_file",
    "write_file",
    "delete_file",
    "apply_patch",
    "edit_diff",
    "edit_discard",
    "edit_review",
    "edit_commit",
];

/// Recognize a registered read tool without granting permission.
/// Nhận diện tool đọc đăng ký mà không cấp quyền.
pub(crate) fn is_chat_read_tool(name: &str) -> bool {
    READ_TOOLS.contains(&name) || HISTORY_TOOLS.contains(&name)
}

/// Recognize an agent-visible tool; runtime must still enforce session registry admission.
/// Nhận diện tool cho agent; runtime vẫn phải kiểm tra admission registry theo session.
pub(crate) fn is_chat_tool(name: &str) -> bool {
    is_chat_read_tool(name) || EDIT_TOOLS.contains(&name) || EXECUTION_TOOLS.contains(&name)
}

/// Process execution capabilities; never classify them as read-only.
/// Capability thực thi process; không phân loại thành read-only.
pub(crate) const EXECUTION_TOOLS: [&str; 4] = ["cargo", "git", "node", "npm"];

/// History reads require a host-bound principal and current chat session.
/// Đọc history yêu cầu principal host bind và session chat hiện tại.
pub(crate) const HISTORY_TOOLS: [&str; 2] = ["session_search", "session_read"];
