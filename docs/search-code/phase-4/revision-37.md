# Giai đoạn 4 — Revision 37
## Cập nhật ForgeRust Agent Skills và review security audit

> Ngày: 2026-12-03
>
> Phạm vi: cập nhật bộ skill dùng khi code/review ForgeRust và ghi nhận security audit ở chế độ read-only. Không remediation auth trong revision này nếu chưa có reproduction production-path cụ thể.

## Mục tiêu

- Chuẩn hóa skill theo layout `.agents/skills/<skill>/SKILL.md`.
- Giữ quy ước bilingual documentation, project scope, FileService, transaction, publication và evidence.
- Thêm skill viết Rust idiomatic/robust theo ForgeRust boundary.
- Thêm skill review Rust có severity, location, failure scenario, invariant impact và minimal fix.
- Giữ MCP, Bevy và rust-port ngoài Phase 4 skill set.
- Ghi `docs/audits/security.md` là audit read-only; không coi findings là remediation đã hoàn tất.

## Deliverables

```text
.agents/skills/README.md
.agents/skills/forgerust-coder/SKILL.md
.agents/skills/forgerust-coder/references/forgerust-invariants.md
.agents/skills/forgerust-coder/references/review-rubric.md
.agents/skills/rust-best-practices/SKILL.md
.agents/skills/rust-review/SKILL.md
docs/audits/security.md
docs/search-code/phase-4/revision-37-rp.md
```

## Không thuộc scope

- Không sửa production auth/index/worker code.
- Không thêm failure-injection hook.
- Không bỏ ignored subprocess test.
- Không thêm MCP dependency/code/test.
- Không claim security finding đã được sửa chỉ từ tài liệu audit.

## Acceptance

```text
skill frontmatter/layout/references hợp lệ
ForgeRust invariants được ưu tiên hơn generic Rust guidance
security audit ghi rõ read-only và remediation follow-up
production code regression: none
```
