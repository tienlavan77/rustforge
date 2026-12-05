# Revision 41 Git — R10 Remote Acceptance Report

Ngày thực hiện: 2026-12-03

## Exact commit

R10 dùng commit hiện tại sau khi R9 report được cập nhật:

```text
commit: febafe11c99ac465a5c70670cde413891a00e570
branch: ci/phase3-search-validation
remote branch SHA: febafe11c99ac465a5c70670cde413891a00e570
```

R10 guide tham chiếu SHA `b1d042c`, nhưng SHA đó đã được amend để cập nhật R9 report. Không dùng SHA cũ làm exact release evidence.

## Files included

Commit exact SHA chứa Git R1–R9 implementation/test/report scope:

```text
src/cli/commands/git.rs
src/modules/git/*
migrations/20261203000100_create_project_git_integrations.*.sql
tests/git_service.rs
tests/git_metadata.rs
tests/git_persistence_failure.rs
docs/search-code/phase-4/revision-41-git-r1..r10 files
```

Không đưa các tài liệu search-code cũ bị xóa ngoài Git scope vào commit này.

## Remote CI exact SHA

Workflow:

```text
name: ForgeRust Phase 3 Search Validation
run: 47047762266
job: 144051688548
exact SHA: febafe11c99ac465a5c70670cde413891a00e570
conclusion: success
```

Links:

- Run: https://github.com/tienlavan77/rustforge/actions/runs/47047762266
- Job: https://github.com/tienlavan77/rustforge/actions/runs/47047762266/job/144051688548

Remote gates đã success:

```text
MariaDB readiness: success
Validate Phase 3 search release: success
checkout exact SHA: verified by headSha
```

Một run trước đó trên SHA cũ `b1d042c` có conclusion failure; không dùng run đó làm evidence R10. Evidence hợp lệ là run `47047762266` trên SHA hiện tại.

## Acceptance matrix

| Capability | Status |
|---|---|
| Git metadata fault injection | PASS local |
| Git metadata integrity R1–R9 | PASS local |
| Full local serial validation | PASS |
| Exact-SHA remote CI | PASS |
| MariaDB readiness | PASS remote |
| Subprocess tests-relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE |
| Isolated migration fixture | IGNORED — requires `R6_ISOLATED_DATABASE_URL` |
| Commit/push automation | OUT OF SCOPE |
| SSH/OAuth/GitHub authentication | OUT OF SCOPE |

## Final decision

```text
Git metadata integrity R10: PASS
remote exact-SHA validation: PASS
release acceptance: PASS for Git R1–R9 verified scope
```

The ignored subprocess and isolated migration tests remain explicitly excluded from Git metadata capability acceptance. No credential, network authentication, commit/push automation or system Git installation was added.
