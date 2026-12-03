# Revision 36 — Final Closure Acceptance with ForgeRust Coder Skill

Ngày thực hiện: 2026-12-03

R36 nghiệm thu closure theo verified in-process/domain scope và ghi nhận skill ForgeRust coder mới. Không có production code, worker, parser, search, migration hoặc MCP implementation change.

## Skill mới

Skill mới được đọc và áp dụng tại:

- `.agents/skills/SKILL.md` — entrypoint `forgerust-coder`;
- `.agents/skills/README.md` — quy ước bilingual summary/function documentation;
- `.agents/skills/references/forgerust-invariants.md` — project scope, FileService, transaction, publication và search invariants;
- `.agents/skills/references/review-rubric.md` — tiêu chí review correctness/integrity.

Skill mới yêu cầu giữ `project_id` ở mọi boundary, dùng FileService, hoàn tất job sau commit, bảo vệ checksum/version/publication, dùng shared CLI/HTTP search path và báo cáo ignored test riêng. Các quy tắc này khớp với contract đã nghiệm thu của Phase 4.

Quy ước cũ `.agents/coder/README.md` được thay bằng skill có frontmatter và references có cấu trúc. Không thêm MCP hoặc hook speculative.

## Release baseline

Baseline R34/R35 vẫn được giữ nguyên:

```text
branch: ci/phase3-search-validation
release commit: 9e87fb5dae6e2e6f93eeb7965442ebc2925bba59
remote run: 47017253168
remote job: 143949717719
headSha match: PASS
workflow conclusion: success
MariaDB readiness: success
validation gate: success
```

Regression baseline:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Ignored subprocess relation và isolated migration test không được tính là capability PASS.

## Scope and code status

```text
production code changes: none
test changes: none
migration changes: none
skill/documentation changes: new ForgeRust coder skill and R36 report
MCP changes: none
```

Vì R36 chỉ cập nhật skill/documentation, không chạy lại full Rust suite và không claim validation mới. Validation Rust/remote được tham chiếu từ baseline exact SHA.

Skill validator chính thức không chạy được trong môi trường vì Python thiếu module `yaml` (`ModuleNotFoundError: No module named 'yaml'`). Đã kiểm tra thủ công frontmatter `name`/`description`, cấu trúc references và nội dung không còn placeholder scaffold.

## Verified release contract

**Verified in-process/domain release scope: PASS.**

Contract giữ nguyên:

- relation `test_file_id -> source_file_id`;
- explicit target hint, project-scoped resolution;
- current/stale/delete và checksum/publication guards;
- CLI/HTTP dùng shared `SearchRequest -> code_search::search -> SearchResponse`;
- worker chỉ complete sau transaction commit;
- retry không tạo duplicate logical relation.

## Broader Phase 4 boundary

| Capability | Status |
|---|---|
| Failure-injection rollback | PARTIAL/BLOCKED — chưa có fault-injection seam |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |

Chỉ mở revision implementation mới khi có requirement subprocess, fault-injection convention, atomic rename requirement, MCP plan riêng hoặc regression thật sau freeze.

## Final decision

**R36: ACCEPTED — FINAL CLOSURE / NO PRODUCTION CODE CHANGE.**

**Phase 4 broader overall: PARTIAL** theo các boundary đã công khai; không claim Phase 4 full PASS.
