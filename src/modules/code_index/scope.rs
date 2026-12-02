//! Immutable project scope used by code index repositories.
//! Project scope bất biến được repository code index sử dụng.

use super::error::CodeIndexError;

/// A repository scope that prevents cross-project index access.
/// Scope repository ngăn truy cập index chéo giữa các project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeIndexScope {
    project_id: u64,
}

impl CodeIndexScope {
    /// Create a scope for one positive project ID.
    /// Tạo scope cho một project ID dương.
    pub fn new(project_id: u64) -> Result<Self, CodeIndexError> {
        if project_id == 0 {
            return Err(CodeIndexError::ScopeViolation);
        }
        Ok(Self { project_id })
    }

    /// Return the project ID fixed in this scope.
    /// Trả về project ID đã được cố định trong scope.
    pub fn project_id(self) -> u64 {
        self.project_id
    }
}
