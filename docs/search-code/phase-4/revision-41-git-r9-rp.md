# Revision 41 Git — R9 Remote Verification Report

Ngày thực hiện: 2026-12-03

## R8 local acceptance

R8 report tồn tại tại:

```text
docs/search-code/phase-4/revision-41-git-r8-rp.md
```

R8 đã chứng minh local:

```text
Git metadata fault injection: PASS local
Git metadata integrity R8: PASS local
R1–R6 regression: PASS
full local validation: PASS
```

## Exact SHA audit

Workspace hiện tại:

```text
HEAD: b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
branch: ci/phase3-search-validation
remote branch SHA: b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
Git R1–R9 implementation/report scope: committed and pushed
```

Implementation Git đã được commit thành SHA riêng và push đúng branch. SHA này là exact source-of-truth cho các test local được ghi bên dưới.

## Remote status

```text
remote CI exact SHA: NOT RUN
remote Git test result: NOT VERIFIED
remote full validation: NOT VERIFIED
```

Chưa có workflow run exact SHA sau commit `b1d042c`; vì vậy không claim remote PASS.

## Local regression evidence

Evidence R8 đã chạy thành công:

```text
CLI parser: 7 passed
git_service: 4 passed
git_metadata: 4 passed
git_persistence_failure: 1 passed
full all-targets serial: PASS
```

Hai ignored fixture được giữ nguyên và không tính capability PASS:

```text
graph_reconciliation isolated migration: requires R6_ISOLATED_DATABASE_URL
worker subprocess tests-relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Các test ignored này không liên quan đến Git metadata fault injection.

## Security and isolation

- Fault injection chỉ thay metadata store trong test.
- GitService thật chạy Git init trước injected metadata failure.
- `project_id` được truyền qua store/repository.
- `.git` được giữ lại và root verification thành công.
- Không có credential, token, private key hoặc raw environment trong error/output.

## Acceptance matrix

| Capability | Status |
|---|---|
| Git metadata fault injection | PASS local |
| Git metadata integrity | PASS local |
| R1–R8 local regression | PASS |
| Full local validation | PASS |
| Remote exact-SHA validation | NOT RUN |
| Release acceptance | PARTIAL |

## Kết luận

R9 xác nhận Git R1–R9 implementation đã được commit và push đúng SHA `b1d042c`. Local evidence vẫn PASS; remote CI chưa chạy nên release acceptance vẫn PARTIAL. Cần workflow chạy đúng SHA này trước khi claim remote-verified.
