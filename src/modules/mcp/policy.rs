//! Deny-by-default skill capability grants for the existing project and global roles.
//! Cấp quyền skill mặc định từ chối theo các role project và global hiện có.

use std::collections::BTreeSet;

use super::registry::ToolDefinition;

#[derive(Clone, sqlx::FromRow)]
pub(super) struct Rule {
    pub name: String,
    pub scope: String,
    pub project_id: Option<u64>,
    pub principal_role: String,
    pub capability: String,
    pub effect: String,
}

/// Evaluate each required capability for the already authenticated, authorized session context.
/// Kiểm tra từng capability bắt buộc theo context phiên đã xác thực và phân quyền.
pub(super) fn allowed<'a>(
    tools: impl Iterator<Item = &'a ToolDefinition>,
    rules: &[Rule],
    project: Option<u64>,
) -> BTreeSet<String> {
    tools
        .filter(|tool| {
            tool.capabilities.iter().all(|cap| {
                let key = format!("{cap:?}");
                let applicable = rules.iter().filter(|rule| {
                    rule.name == tool.name
                        && rule.capability == key
                        && match project {
                            None => {
                                rule.scope == "global"
                                    && rule.project_id.is_none()
                                    && rule.principal_role == "authenticated"
                            }
                            Some(id) => {
                                rule.scope == "project"
                                    && rule.project_id.is_none_or(|value| value == id)
                                    && rule.principal_role == "admin"
                            }
                        }
                });
                applicable.clone().any(|r| r.effect == "allow")
                    && !applicable.clone().any(|r| r.effect != "allow")
            })
        })
        .map(|tool| tool.name.clone())
        .collect()
}
