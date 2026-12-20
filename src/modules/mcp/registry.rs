//! Dynamic MCP tool registry, lifecycle validation, and session snapshots.
//! Registry tool MCP động, kiểm tra lifecycle và snapshot theo session.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Capability required by a registered MCP tool.
/// Capability mà một MCP tool đã đăng ký yêu cầu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolCapability {
    SkillSearch,
    SkillContentRead,
    CodeSearch,
    CodeRead,
    CodeGrep,
    EditWorkspace,
    Execution,
    SessionHistory,
}

/// Lifecycle status controlling whether a tool can receive invocations.
/// Trạng thái lifecycle quyết định tool có nhận invocation hay không.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolStatus {
    Draft,
    Published,
    Enabled,
    Draining,
    Disabled,
    Removed,
}

/// Handler identity delegated to existing MCP skill domain code.
/// Identity handler được ủy quyền cho domain skill MCP hiện có.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolHandler {
    SkillsDiscover,
    SkillsLoad,
    SkillsDiscoverAndLoad,
    CodeSearch,
    CodeRead,
    FileRead,
    CodeGrep,
    EditBegin,
    EditStatus,
    EditDiff,
    EditFile,
    WriteFile,
    DeleteFile,
    ApplyPatch,
    EditCommit,
    EditDiscard,
    EditReview,
    Cargo,
    Git,
    Node,
    Npm,
    SessionSearch,
    SessionRead,
}

/// Resolve only handlers compiled into the trusted ForgeRust binary.
/// Chỉ phân giải handler đã biên dịch trong binary ForgeRust đáng tin cậy.
pub fn handler_from_key(key: &str) -> Option<ToolHandler> {
    match key {
        "skills_discover" => Some(ToolHandler::SkillsDiscover),
        "skills_load" => Some(ToolHandler::SkillsLoad),
        "skills_discover_and_load" => Some(ToolHandler::SkillsDiscoverAndLoad),
        "code_search" => Some(ToolHandler::CodeSearch),
        "code_read" => Some(ToolHandler::CodeRead),
        "file_read" => Some(ToolHandler::FileRead),
        "code_grep" => Some(ToolHandler::CodeGrep),
        "edit_begin" => Some(ToolHandler::EditBegin),
        "edit_status" => Some(ToolHandler::EditStatus),
        "edit_diff" => Some(ToolHandler::EditDiff),
        "edit_file" => Some(ToolHandler::EditFile),
        "write_file" => Some(ToolHandler::WriteFile),
        "delete_file" => Some(ToolHandler::DeleteFile),
        "apply_patch" => Some(ToolHandler::ApplyPatch),
        "edit_commit" => Some(ToolHandler::EditCommit),
        "edit_discard" => Some(ToolHandler::EditDiscard),
        "edit_review" => Some(ToolHandler::EditReview),
        "cargo" => Some(ToolHandler::Cargo),
        "git" => Some(ToolHandler::Git),
        "node" => Some(ToolHandler::Node),
        "npm" => Some(ToolHandler::Npm),
        "session_search" => Some(ToolHandler::SessionSearch),
        "session_read" => Some(ToolHandler::SessionRead),
        _ => None,
    }
}

/// Return the stable allowlisted key persisted in the registry.
/// Trả về key allowlist ổn định được lưu trong registry.
pub fn handler_key(handler: ToolHandler) -> &'static str {
    match handler {
        ToolHandler::SkillsDiscover => "skills_discover",
        ToolHandler::SkillsLoad => "skills_load",
        ToolHandler::SkillsDiscoverAndLoad => "skills_discover_and_load",
        ToolHandler::CodeSearch => "code_search",
        ToolHandler::CodeRead => "code_read",
        ToolHandler::FileRead => "file_read",
        ToolHandler::CodeGrep => "code_grep",
        ToolHandler::EditBegin => "edit_begin",
        ToolHandler::EditStatus => "edit_status",
        ToolHandler::EditDiff => "edit_diff",
        ToolHandler::EditFile => "edit_file",
        ToolHandler::WriteFile => "write_file",
        ToolHandler::DeleteFile => "delete_file",
        ToolHandler::ApplyPatch => "apply_patch",
        ToolHandler::EditCommit => "edit_commit",
        ToolHandler::EditDiscard => "edit_discard",
        ToolHandler::EditReview => "edit_review",
        ToolHandler::Cargo => "cargo",
        ToolHandler::Git => "git",
        ToolHandler::Node => "node",
        ToolHandler::Npm => "npm",
        ToolHandler::SessionSearch => "session_search",
        ToolHandler::SessionRead => "session_read",
    }
}

/// Immutable definition and schema evidence for one tool version.
/// Định nghĩa bất biến và bằng chứng schema của một phiên bản tool.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub version: String,
    pub description: String,
    pub input_schema: Value,
    pub schema_hash: String,
    pub capabilities: Vec<ToolCapability>,
    pub status: ToolStatus,
    pub handler: ToolHandler,
}

/// Public tool metadata exposed by `tools/list` snapshots.
/// Metadata tool công khai được expose từ snapshot `tools/list`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolDescriptor {
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
    pub schema_hash: String,
    pub capabilities: Vec<ToolCapability>,
    /// Project-relative usage guide for invalid-argument recovery.
    /// Hướng dẫn project-relative để agent sửa tham số khi lỗi.
    pub usage_ref: String,
}

/// Policy describing capabilities granted to a session.
/// Policy mô tả capability được cấp cho một session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPolicy {
    pub capabilities: Vec<ToolCapability>,
}

/// Registry revision change returned by one lifecycle mutation.
/// Thay đổi revision registry trả về từ một mutation lifecycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryChange {
    pub old_revision: u64,
    pub new_revision: u64,
    pub name: String,
    pub version: String,
    pub old_status: ToolStatus,
    pub new_status: ToolStatus,
    pub list_changed: bool,
}

/// Safe event delivered to MCP sessions after a registry mutation.
/// Event an toàn gửi tới MCP session sau mutation registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEvent {
    pub old_revision: u64,
    pub new_revision: u64,
    pub name: String,
    pub version: String,
    pub list_changed: bool,
}

impl RegistryEvent {
    /// Convert a visible registry change into a safe MCP notification frame.
    /// Chuyển thay đổi registry visible thành frame notification MCP an toàn.
    pub fn notification(&self) -> Option<Value> {
        self.list_changed.then(|| {
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed"
            })
        })
    }
}

/// Safe errors exposed by registry and lifecycle operations.
/// Lỗi an toàn được expose bởi registry và lifecycle operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolRegistryError {
    ToolAlreadyExists,
    ToolNotFound,
    ToolInvalidDefinition,
    ToolInvalidTransition,
    ToolVersionConflict,
    ToolDisabled,
    ToolDraining,
    ToolRemoved,
    ToolNotAllowed,
    ToolRegistryConflict,
    ToolSnapshotStale,
}

/// A snapshot of tools frozen for one MCP session.
/// Snapshot tool được đóng băng cho một MCP session.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSnapshot {
    pub registry_revision: u64,
    pub tools: BTreeMap<String, ToolDescriptor>,
}

/// Registry holding definitions without process-global mutable state.
/// Registry giữ definition mà không dùng mutable state toàn process.
#[derive(Debug, Clone)]
pub struct ToolRegistry {
    revision: u64,
    tools: BTreeMap<(String, String), ToolDefinition>,
    active: BTreeMap<(String, String), Arc<AtomicUsize>>,
    events: Vec<RegistryEvent>,
}

impl ToolRegistry {
    /// Create an empty registry at deterministic revision one.
    /// Tạo registry rỗng tại revision một ổn định.
    pub fn new() -> Self {
        Self {
            revision: 1,
            tools: BTreeMap::new(),
            active: BTreeMap::new(),
            events: Vec::new(),
        }
    }

    /// Bootstrap the three Phase 1 skill tools as enabled definitions.
    /// Bootstrap ba skill tool Phase 1 thành definition enabled.
    pub fn bootstrap(
        definitions: impl IntoIterator<Item = ToolDefinition>,
    ) -> Result<Self, ToolRegistryError> {
        let mut registry = Self::new();
        for definition in definitions {
            definition.validate()?;
            if definition.status != ToolStatus::Enabled {
                return Err(ToolRegistryError::ToolInvalidDefinition);
            }
            let key = (definition.name.clone(), definition.version.clone());
            if registry.tools.insert(key, definition).is_some() {
                return Err(ToolRegistryError::ToolAlreadyExists);
            }
        }
        for key in registry.tools.keys().cloned().collect::<Vec<_>>() {
            registry.active.insert(key, Arc::new(AtomicUsize::new(0)));
        }
        Ok(registry)
    }

    /// Rebuild a validated projection while retaining invocation counters for existing identities.
    /// Dựng lại projection hợp lệ và giữ bộ đếm invocation theo identity hiện hữu.
    pub(super) fn project(
        &self,
        revision: u64,
        definitions: Vec<ToolDefinition>,
    ) -> Result<Self, ToolRegistryError> {
        let mut next = Self::new();
        next.revision = revision;
        let mut names = std::collections::HashSet::new();
        for definition in definitions {
            definition.validate()?;
            if !names.insert(definition.name.clone()) {
                return Err(ToolRegistryError::ToolAlreadyExists);
            }
            let key = (definition.name.clone(), definition.version.clone());
            next.active.insert(
                key.clone(),
                self.active.get(&key).cloned().unwrap_or_default(),
            );
            next.tools.insert(key, definition);
        }
        Ok(next)
    }

    /// Read the compiled definitions used to validate persistent manifests.
    /// Đọc các định nghĩa biên dịch để kiểm tra manifest đã lưu.
    pub(super) fn definitions(&self) -> impl Iterator<Item = &ToolDefinition> {
        self.tools.values()
    }

    /// Return the current registry revision.
    /// Trả về revision hiện tại của registry.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Return enabled tools allowed by a capability policy.
    /// Trả các tool enabled được policy capability cho phép.
    pub fn snapshot(&self, policy: &ToolPolicy) -> ToolSnapshot {
        let tools = self
            .tools
            .values()
            .filter(|tool| {
                tool.status == ToolStatus::Enabled
                    && tool
                        .capabilities
                        .iter()
                        .all(|cap| policy.capabilities.contains(cap))
            })
            .map(|tool| (tool.name.clone(), tool.descriptor()))
            .collect();
        ToolSnapshot {
            registry_revision: self.revision,
            tools,
        }
    }

    /// Return enabled handler metadata by name.
    /// Trả metadata handler enabled theo tên.
    pub fn get_enabled(&self, name: &str) -> Result<&ToolDefinition, ToolRegistryError> {
        let tool = self
            .tools
            .values()
            .find(|tool| tool.name == name)
            .ok_or(ToolRegistryError::ToolNotFound)?;
        match tool.status {
            ToolStatus::Enabled => Ok(tool),
            ToolStatus::Draining => Err(ToolRegistryError::ToolDraining),
            ToolStatus::Disabled => Err(ToolRegistryError::ToolDisabled),
            ToolStatus::Removed => Err(ToolRegistryError::ToolRemoved),
            _ => Err(ToolRegistryError::ToolNotAllowed),
        }
    }

    /// Return and clear safe registry events for a session notification queue.
    /// Trả và xóa event registry an toàn cho queue notification của session.
    pub fn drain_events(&mut self) -> Vec<RegistryEvent> {
        std::mem::take(&mut self.events)
    }

    /// Acquire an invocation lease without holding a registry lock during execution.
    /// Lấy lease invocation mà không giữ registry lock trong lúc thực thi.
    pub fn acquire(&self, name: &str) -> Result<ToolInvocationGuard, ToolRegistryError> {
        let tool = self.get_enabled(name)?;
        let key = self
            .tools
            .iter()
            .find(|(_, value)| value.name == tool.name)
            .map(|(key, _)| key.clone())
            .ok_or(ToolRegistryError::ToolNotFound)?;
        let active = self
            .active
            .get(&key)
            .ok_or(ToolRegistryError::ToolNotFound)?
            .clone();
        active.fetch_add(1, Ordering::AcqRel);
        Ok(ToolInvocationGuard {
            active,
            tool_name: tool.name.clone(),
            version: tool.version.clone(),
            registry_revision: self.revision,
        })
    }

    /// Register a draft definition without changing the active tool list.
    /// Đăng ký definition draft mà không đổi danh sách tool active.
    pub fn register(&mut self, definition: ToolDefinition) -> Result<(), ToolRegistryError> {
        definition.validate()?;
        if definition.status != ToolStatus::Draft {
            return Err(ToolRegistryError::ToolInvalidDefinition);
        }
        let key = (definition.name.clone(), definition.version.clone());
        if self.tools.contains_key(&key) {
            return Err(ToolRegistryError::ToolAlreadyExists);
        }
        let active_key = key.clone();
        self.tools.insert(key, definition);
        self.active
            .insert(active_key, Arc::new(AtomicUsize::new(0)));
        Ok(())
    }

    /// Publish a draft definition and increment revision once.
    /// Publish definition draft và tăng revision đúng một lần.
    pub fn publish(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.transition(name, version, ToolStatus::Published)
    }
    /// Enable a published or disabled definition and increment revision.
    /// Enable definition published hoặc disabled và tăng revision.
    pub fn enable(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.transition(name, version, ToolStatus::Enabled)
    }
    /// Begin draining an enabled definition so new calls are refused.
    /// Bắt đầu drain definition enabled để từ chối call mới.
    pub fn begin_drain(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.transition(name, version, ToolStatus::Draining)
    }
    /// Disable a draining or enabled definition and increment revision.
    /// Disable definition draining hoặc enabled và tăng revision.
    pub fn disable(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.transition(name, version, ToolStatus::Disabled)
    }
    /// Remove a disabled definition permanently.
    /// Remove vĩnh viễn definition disabled.
    pub fn remove(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.transition(name, version, ToolStatus::Removed)
    }

    /// Apply one validated lifecycle transition and report list visibility changes.
    /// Áp dụng transition lifecycle hợp lệ và báo thay đổi visibility của list.
    fn transition(
        &mut self,
        name: &str,
        version: &str,
        next: ToolStatus,
    ) -> Result<RegistryChange, ToolRegistryError> {
        let key = (name.to_owned(), version.to_owned());
        let tool = self
            .tools
            .get_mut(&key)
            .ok_or(ToolRegistryError::ToolNotFound)?;
        let old = tool.status;
        if old == next {
            return Err(ToolRegistryError::ToolInvalidTransition);
        }
        let valid = matches!(
            (old, next),
            (ToolStatus::Draft, ToolStatus::Published)
                | (ToolStatus::Published, ToolStatus::Enabled)
                | (
                    ToolStatus::Enabled,
                    ToolStatus::Draining | ToolStatus::Disabled
                )
                | (ToolStatus::Draining, ToolStatus::Disabled)
                | (
                    ToolStatus::Disabled,
                    ToolStatus::Enabled | ToolStatus::Removed
                )
        );
        if !valid {
            return Err(ToolRegistryError::ToolInvalidTransition);
        }
        tool.status = next;
        let active = self
            .active
            .get(&key)
            .map(|counter| counter.load(Ordering::Acquire))
            .unwrap_or(0);
        if matches!(next, ToolStatus::Disabled | ToolStatus::Removed) && active > 0 {
            tool.status = old;
            return Err(ToolRegistryError::ToolRegistryConflict);
        }
        let old_revision = self.revision;
        self.revision += 1;
        let change = RegistryChange {
            old_revision,
            new_revision: self.revision,
            name: name.into(),
            version: version.into(),
            old_status: old,
            new_status: next,
            list_changed: (old == ToolStatus::Enabled) != (next == ToolStatus::Enabled),
        };
        self.events.push(RegistryEvent {
            old_revision,
            new_revision: self.revision,
            name: name.into(),
            version: version.into(),
            list_changed: change.list_changed,
        });
        Ok(change)
    }
}

/// Invocation lease that releases the active count on every exit path.
/// Lease invocation tự giảm active count trên mọi đường thoát.
#[derive(Debug)]
pub struct ToolInvocationGuard {
    pub tool_name: String,
    pub version: String,
    pub registry_revision: u64,
    active: Arc<AtomicUsize>,
}

impl Drop for ToolInvocationGuard {
    /// Release the invocation lease after handler completion or cancellation.
    /// Giải phóng lease sau khi handler hoàn tất hoặc bị hủy.
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Trusted authorization boundary for operator-only registry mutations.
/// Boundary authorization đáng tin cậy cho mutation registry của operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryActor {
    Agent,
    Admin,
}

/// Service facade preventing agent sessions from mutating the registry.
/// Facade service ngăn agent session mutation registry.
pub struct ToolRegistryAdmin<'a> {
    registry: &'a mut ToolRegistry,
    actor: RegistryActor,
}

impl<'a> ToolRegistryAdmin<'a> {
    /// Create an operator facade with an explicit actor identity.
    /// Tạo facade operator với identity actor rõ ràng.
    pub fn new(registry: &'a mut ToolRegistry, actor: RegistryActor) -> Self {
        Self { registry, actor }
    }
    /// Register a draft definition through the trusted admin boundary.
    /// Đăng ký definition draft qua boundary admin đáng tin cậy.
    pub fn register(&mut self, definition: ToolDefinition) -> Result<(), ToolRegistryError> {
        if self.actor != RegistryActor::Admin {
            return Err(ToolRegistryError::ToolNotAllowed);
        }
        self.registry.register(definition)
    }
    /// Publish a registered draft only for a trusted admin actor.
    /// Chỉ admin đáng tin cậy mới được publish draft đã đăng ký.
    pub fn publish(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.mutate(|r| r.publish(name, version))
    }
    /// Enable a published or disabled tool for a trusted admin actor.
    /// Chỉ admin đáng tin cậy mới được enable tool published hoặc disabled.
    pub fn enable(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.mutate(|r| r.enable(name, version))
    }
    /// Begin draining a tool only for a trusted admin actor.
    /// Chỉ admin đáng tin cậy mới được bắt đầu drain tool.
    pub fn begin_drain(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.mutate(|r| r.begin_drain(name, version))
    }
    /// Disable a tool only for a trusted admin actor.
    /// Chỉ admin đáng tin cậy mới được disable tool.
    pub fn disable(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.mutate(|r| r.disable(name, version))
    }
    /// Remove a tool only for a trusted admin actor.
    /// Chỉ admin đáng tin cậy mới được remove tool.
    pub fn remove(
        &mut self,
        name: &str,
        version: &str,
    ) -> Result<RegistryChange, ToolRegistryError> {
        self.mutate(|r| r.remove(name, version))
    }
    /// Apply an authorized lifecycle mutation.
    /// Áp dụng mutation lifecycle đã được authorization.
    fn mutate(
        &mut self,
        operation: impl FnOnce(&mut ToolRegistry) -> Result<RegistryChange, ToolRegistryError>,
    ) -> Result<RegistryChange, ToolRegistryError> {
        if self.actor != RegistryActor::Admin {
            return Err(ToolRegistryError::ToolNotAllowed);
        }
        operation(self.registry)
    }
}

impl ToolDefinition {
    /// Validate name, version, schema, and deterministic schema hash.
    /// Kiểm tra tên, version, schema và schema hash deterministic.
    pub fn validate(&self) -> Result<(), ToolRegistryError> {
        if self.name.trim().is_empty()
            || self.version.trim().is_empty()
            || !self.input_schema.is_object()
            || self.schema_hash != schema_hash(&self.input_schema)
            || self.capabilities.is_empty()
        {
            return Err(ToolRegistryError::ToolInvalidDefinition);
        }
        Ok(())
    }
    /// Convert a definition into a safe list descriptor without its handler.
    /// Chuyển definition thành descriptor an toàn không chứa handler.
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: self.name.clone(),
            version: self.version.clone(),
            description: self.description.clone(),
            input_schema: self.input_schema.clone(),
            schema_hash: self.schema_hash.clone(),
            capabilities: self.capabilities.clone(),
            usage_ref: tool_usage_ref(&self.name),
        }
    }
}

/// Return the fixed project-relative usage guide for a tool.
/// Trả usage guide project-relative cố định cho một tool.
fn tool_usage_ref(name: &str) -> String {
    format!("src/modules/tools/tool-usage/{name}.md")
}

/// Compute the canonical JSON schema hash used for compatibility evidence.
/// Tính hash JSON schema canonical dùng làm bằng chứng tương thích.
pub fn schema_hash(schema: &Value) -> String {
    let bytes = serde_json::to_vec(schema).unwrap_or_default();
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("sha256:{:x}", digest.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a valid draft definition for lifecycle tests.
    /// Tạo definition draft hợp lệ cho kiểm thử lifecycle.
    fn definition(status: ToolStatus) -> ToolDefinition {
        let schema = serde_json::json!({"type":"object","additionalProperties":false});
        ToolDefinition {
            name: "example".into(),
            version: "1".into(),
            description: "example".into(),
            schema_hash: schema_hash(&schema),
            input_schema: schema,
            capabilities: vec![ToolCapability::SkillSearch],
            status,
            handler: ToolHandler::SkillsDiscover,
        }
    }

    /// Verify bootstrap exposes deterministic enabled tools and schema evidence.
    /// Kiểm tra bootstrap expose tool enabled deterministic và bằng chứng schema.
    #[test]
    fn bootstrap_and_snapshot_are_deterministic() {
        let registry = ToolRegistry::bootstrap([definition(ToolStatus::Enabled)]).unwrap();
        assert_eq!(registry.revision(), 1);
        let snapshot = registry.snapshot(&ToolPolicy {
            capabilities: vec![ToolCapability::SkillSearch],
        });
        assert_eq!(snapshot.registry_revision, 1);
        assert_eq!(snapshot.tools.len(), 1);
        assert!(snapshot.tools["example"].schema_hash.starts_with("sha256:"));
    }

    /// Verify lifecycle transitions and exactly one revision increment per mutation.
    /// Kiểm tra transition lifecycle và mỗi mutation chỉ tăng một revision.
    #[test]
    fn lifecycle_transitions_are_bounded() {
        let mut registry = ToolRegistry::new();
        registry.register(definition(ToolStatus::Draft)).unwrap();
        assert_eq!(registry.publish("example", "1").unwrap().new_revision, 2);
        assert_eq!(registry.enable("example", "1").unwrap().new_revision, 3);
        assert_eq!(
            registry.begin_drain("example", "1").unwrap().new_revision,
            4
        );
        assert_eq!(
            registry.get_enabled("example"),
            Err(ToolRegistryError::ToolDraining)
        );
        assert_eq!(registry.disable("example", "1").unwrap().new_revision, 5);
        assert_eq!(registry.remove("example", "1").unwrap().new_revision, 6);
        assert_eq!(
            registry.enable("example", "1"),
            Err(ToolRegistryError::ToolInvalidTransition)
        );
    }

    /// Reject invalid definitions and duplicate versions without changing revision.
    /// Từ chối definition sai và version trùng mà không đổi revision.
    #[test]
    fn invalid_and_duplicate_definitions_are_rejected() {
        let mut registry = ToolRegistry::new();
        let mut invalid = definition(ToolStatus::Draft);
        invalid.schema_hash = "bad".into();
        assert_eq!(
            registry.register(invalid),
            Err(ToolRegistryError::ToolInvalidDefinition)
        );
        registry.register(definition(ToolStatus::Draft)).unwrap();
        assert_eq!(
            registry.register(definition(ToolStatus::Draft)),
            Err(ToolRegistryError::ToolAlreadyExists)
        );
        assert_eq!(registry.revision(), 1);
    }

    /// Verify only the trusted admin actor can mutate lifecycle state.
    /// Kiểm tra chỉ actor admin đáng tin cậy mới được mutation lifecycle.
    #[test]
    fn admin_boundary_and_events_are_safe() {
        let mut registry = ToolRegistry::new();
        registry.register(definition(ToolStatus::Draft)).unwrap();
        let mut agent = ToolRegistryAdmin::new(&mut registry, RegistryActor::Agent);
        assert_eq!(
            agent.publish("example", "1"),
            Err(ToolRegistryError::ToolNotAllowed)
        );
        drop(agent);
        let mut admin = ToolRegistryAdmin::new(&mut registry, RegistryActor::Admin);
        let change = admin.publish("example", "1").unwrap();
        assert_eq!((change.old_revision, change.new_revision), (1, 2));
        let events = registry.drain_events();
        assert_eq!(events.len(), 1);
        assert!(!events[0].list_changed);
    }

    /// Verify a live invocation prevents disable/remove until its guard drops.
    /// Kiểm tra invocation đang chạy chặn disable/remove đến khi guard drop.
    #[test]
    fn invocation_guard_protects_in_flight_mutation() {
        let mut registry = ToolRegistry::new();
        registry.register(definition(ToolStatus::Draft)).unwrap();
        registry.publish("example", "1").unwrap();
        registry.enable("example", "1").unwrap();
        let guard = registry.acquire("example").unwrap();
        assert_eq!(
            registry.disable("example", "1"),
            Err(ToolRegistryError::ToolRegistryConflict)
        );
        drop(guard);
        assert!(registry.disable("example", "1").is_ok());
    }

    /// Verify only visibility mutations emit a list-changed notification frame.
    /// Kiểm tra chỉ mutation visibility mới phát frame list-changed.
    #[test]
    fn notification_policy_is_stable() {
        let mut registry = ToolRegistry::new();
        registry.register(definition(ToolStatus::Draft)).unwrap();
        let publish = registry.publish("example", "1").unwrap();
        assert!(publish.list_changed == false);
        assert!(
            registry
                .drain_events()
                .iter()
                .all(|event| event.notification().is_none())
        );
        registry.enable("example", "1").unwrap();
        let event = registry.drain_events().pop().unwrap();
        assert_eq!(
            event.notification().unwrap()["method"],
            "notifications/tools/list_changed"
        );
    }

    /// Verify concurrent drain rejects a new call and releases the old guard by channel.
    /// Kiểm tra drain đồng thời từ chối call mới và giải phóng guard cũ qua channel.
    #[tokio::test]
    async fn concurrent_drain_rejects_new_call_until_release() {
        use std::sync::{Arc, Mutex};
        use tokio::sync::{Barrier, oneshot};
        let mut registry = ToolRegistry::new();
        registry.register(definition(ToolStatus::Draft)).unwrap();
        registry.publish("example", "1").unwrap();
        registry.enable("example", "1").unwrap();
        let shared = Arc::new(Mutex::new(registry));
        let entered = Arc::new(Barrier::new(2));
        let (release_tx, release_rx) = oneshot::channel();
        let worker_state = Arc::clone(&shared);
        let worker_entered = Arc::clone(&entered);
        let worker = tokio::spawn(async move {
            let guard = worker_state.lock().unwrap().acquire("example").unwrap();
            worker_entered.wait().await;
            release_rx.await.unwrap();
            drop(guard);
        });
        entered.wait().await;
        let mut state = shared.lock().unwrap();
        assert_eq!(
            state.begin_drain("example", "1").unwrap().new_status,
            ToolStatus::Draining
        );
        assert!(matches!(
            state.acquire("example"),
            Err(ToolRegistryError::ToolDraining)
        ));
        assert_eq!(
            state.disable("example", "1"),
            Err(ToolRegistryError::ToolRegistryConflict)
        );
        drop(state);
        release_tx.send(()).unwrap();
        worker.await.unwrap();
        let mut state = shared.lock().unwrap();
        assert!(state.disable("example", "1").is_ok());
    }
}
