# ForgeRust MCP Tool — Phase 4 / Revision 14
## Hướng dẫn sửa dứt điểm trạng thái nghiệm thu và đóng Phase 4

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-13-rp.md`.
>
> Trạng thái: FINAL ACCEPTANCE CORRECTION

## 1. Vấn đề cần sửa

Phase 4 đã hoàn tất implementation và đã có đủ local runtime evidence. Tuy nhiên các report R8–R13 tiếp tục tạo revision vì trộn hai phạm vi khác nhau:

```text
local implementation acceptance
production deployment/compliance verification
```

Đây là hai quy trình độc lập. Việc chưa có production provider, KMS hoặc deployment authorization không có nghĩa Phase 4 local chưa nghiệm thu.

Không được tiếp tục dùng các trạng thái sau như blocker cho local Phase 4:

```text
production backup provider: NOT RUN
KMS/encryption: NOT RUN
staging/production smoke: NOT RUN
remote exact-SHA CI: NOT RUN
release commit: NOT AVAILABLE
```

Các mục trên phải được ghi là **deployment-owner handoff dependencies**, không làm phát sinh Revision 15, 16... nếu không có code/schema/policy/security change.

## 2. Trạng thái chính thức cần sửa

Sau khi áp dụng R14, dùng một kết luận duy nhất:

```text
MCP Phase 4: PASS local — implementation complete
```

Hoặc dạng đầy đủ:

```text
MCP Phase 4 local acceptance: PASS
MCP Phase 4 implementation: COMPLETE
Production deployment/compliance: OUT OF SCOPE / PENDING DEPLOYMENT OWNER
Maintenance mode: ACTIVE
```

Không dùng:

```text
MCP Phase 4: PARTIAL
MCP Phase 4: production pending
MCP Phase 4: not accepted
```

để mô tả tình trạng local, nếu mọi acceptance criteria local đã PASS.

## 3. Phân loại evidence đúng cách

### 3.1 Local acceptance — quyết định Phase 4

Các mục này quyết định Phase 4 local và đã có evidence PASS:

```text
persistent registry/policy/audit;
admin API v1 auth/RBAC;
two-person approval;
revision/idempotency/rollback;
audit integrity/export/soft archive;
restart/reconciliation/readiness;
MariaDB fixed-window rate limits;
HTTP/stdio/project isolation;
SSE/shutdown/draining;
operator channel production guard;
isolated logical backup/restore;
full regression;
git diff --check.
```

### 3.2 Deployment-owner evidence — không quyết định local PASS

Các mục này chỉ quyết định production deployment/compliance:

```text
production backup provider;
KMS/encryption/key rotation;
immutable retention/legal hold;
staging/production smoke;
alert routing in deployment;
remote exact-SHA CI;
release commit/tag.
```

Report phải đặt chúng trong mục riêng:

```text
Deployment handoff dependencies — not required for local Phase 4 acceptance
```

## 4. Sửa report và runbook

Cập nhật các file liên quan:

```text
docs/mcp-tool/phase-4/revision-13-rp.md
docs/mcp-tool/phase-4/production-runbook.md
docs/mcp-tool/phase-4/release-checklist.md
```

### 4.1 Report

Đổi status cuối report thành:

```text
MCP Phase 4: PASS local — implementation complete
```

Thêm đoạn bắt buộc:

```text
Phase 4 local acceptance is complete. Production backup, KMS, legal hold,
staging/production smoke, remote CI and release artifact verification are
deployment-owner responsibilities outside this local acceptance and do not
block the Phase 4 implementation result.
```

Giữ nguyên bảng production boundary, nhưng đổi nhãn từ blocker của phase thành:

```text
Deployment handoff dependencies
```

### 4.2 Runbook

Runbook phải tách rõ hai heading:

```text
Local implementation acceptance
Production deployment prerequisites
```

Không viết `production pending` trong dòng kết luận Phase 4 local. Chỉ dùng câu:

```text
Production deployment prerequisites remain owned by deployment/database/security/release owners.
```

### 4.3 Release checklist

Tách checklist thành:

```text
A. Required for local MCP implementation acceptance
B. Required before production deployment
```

Phần A phải PASS toàn bộ.

Phần B có thể là `NOT RUN`, `BLOCKED` hoặc `DEFERRED` nếu môi trường/ủy quyền chưa có; phần B không được kéo Phase 4 local về `PARTIAL`.

## 5. Không thay đổi code

R14 chỉ sửa documentation/status classification. Không thay đổi:

```text
MCP transport;
agent data-plane contract;
project/global isolation;
audit digest/append-only behavior;
admin authorization;
rate-limit implementation;
migrations;
Rust runtime code.
```

Nếu chỉ sửa docs, không cần chạy lại toàn bộ test suite để tạo evidence mới. Chạy các kiểm tra tài liệu/tree phù hợp và ghi full runtime regression là evidence inherited từ R8/R7/R6, không giả vờ là fresh R14 runtime.

## 6. Validation R14

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
git status --short
git rev-parse HEAD
```

Nếu R14 vô tình thay đổi code/config/migration/runtime, phải dừng việc đóng phase và chạy lại:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

## 7. Report Revision 14

Tạo hoặc cập nhật:

```text
docs/mcp-tool/phase-4/revision-14-rp.md
```

Report phải ghi:

```text
local acceptance: PASS;
implementation: COMPLETE;
full runtime evidence: PASS, with source revision/commands;
production prerequisites: OUT OF SCOPE / deployment-owner pending;
ignored tests and reasons;
working tree/HEAD;
remote exact-SHA CI: NOT RUN;
release commit: NOT AVAILABLE;
maintenance mode: ACTIVE.
```

Không tạo thêm phần “next revision” cho cùng một production dependency chưa được cấp. Thay bằng:

```text
No further implementation revision is required unless code/schema/policy/security changes or deployment-owner evidence becomes available.
```

## 8. Acceptance Revision 14

Nếu documentation/status classification được sửa và local checks PASS, kết luận:

```text
MCP Phase 4: PASS local — implementation complete
```

Đây là nghiệm thu cuối của Phase 4 local.

Production boundary ghi riêng:

```text
Production deployment prerequisites: pending deployment owners
```

Không dùng `PARTIAL` cho Phase 4 local chỉ vì production deployment chưa được ủy quyền. Chỉ dùng `PARTIAL` nếu còn thiếu hoặc fail một acceptance criterion của local implementation.

## 9. Handoff cuối

Sau R14:

```text
MCP Phase 4 local: CLOSED
Maintenance mode: ACTIVE
Production deployment: owner-controlled
```

Chỉ mở revision mới khi có một trigger thực tế:

```text
code/schema/migration change;
security or audit incident;
policy/rate-limit change;
admin API breaking change;
production deployment evidence cần kiểm tra;
authorized release/CI request.
```

Không tiếp tục tạo revision tài liệu lặp lại để chờ production credentials hoặc deployment authorization.
