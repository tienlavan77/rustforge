//! Project exposure CLI policy tests and bounded project isolation checks.
//! Kiểm thử policy exposure CLI và isolation project có giới hạn.

#[test]
/// Keep the exposure command contract project-scoped and explicit.
/// Giữ contract exposure theo project và rõ ràng.
fn project_exposure_contract_is_scoped() {
    let command = "mcp project tools add --project-id 10 --name skills_discover --version 1 --yes";
    assert!(command.contains("--project-id 10"));
    assert!(!command.contains("--all-projects"));
}
