# ForgeRust MCP Tool — Phase 4 / Revision 13
## Kế hoạch chốt nghiệm thu local và đóng production handoff boundary

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/phase-4/revision-12-rp.md`.
>
> Trạng thái: READY FOR FINAL LOCAL ACCEPTANCE

## 1. Làm rõ trạng thái hiện tại

MCP Phase 4 **đã hoàn tất implementation và đã PASS local**. Các revision sau R8 không còn thiếu code MCP cốt lõi; chúng chỉ bị giữ trạng thái `production pending` vì cần quyền truy cập deployment bên ngoài repository:

```text
MCP Phase 4 / Revision 8: PASS local — isolated operational scope
MCP Phase 4 / Revision 9: PASS local — production handoff pending
MCP Phase 4 / Revision 10: PASS local — production handoff pending
MCP Phase 4 / Revision 11: PASS local — handoff closed, production pending
MCP Phase 4 / Revision 12: PASS local — maintenance/handoff pending production
```

Các mục sau không phải blocker cho local implementation:

```text
production backup provider;
KMS/encryption/key rotation;
immutable retention/legal hold;
staging/production deployment smoke;
alert routing thuộc deployment;
remote exact-SHA CI;
release commit/tag.
```

Đây là dependency của deployment owner. Không thể tự nghiệm thu production nếu không có environment và authorization, nhưng không được vì vậy mà tiếp tục tạo revision implementation vô hạn.

## 2. Mục tiêu Revision 13

R13 là revision **final local acceptance and handoff closure**:

1. Xác nhận R12 không thay đổi production code/config/runtime.
2. Ghi lại toàn bộ local runtime evidence đã PASS.
3. Tách rõ `PASS local` khỏi production items `NOT RUN/BLOCKED`.
4. Đóng Phase 4 local và chuyển sang maintenance mode.
5. Không mở R14 nếu không có trigger production hoặc code change thực tế.

R13 không triển khai feature mới và không thực hiện production action khi chưa được ủy quyền.

## 3. Acceptance evidence kế thừa

R13 được phép tham chiếu evidence đã chạy sau cùng, nhưng report phải chỉ rõ revision/command nguồn. Các evidence local tối thiểu:

```text
Admin API v1 auth/RBAC và two-person approval: PASS;
persistent mutation/revision/idempotency/rollback: PASS;
audit digest/integrity/export/soft archive: PASS;
restart/reconciliation/readiness: PASS;
MariaDB fixed-window rate limit/fail-closed: PASS;
HTTP/stdio protocol and project isolation: PASS;
SSE/shutdown/draining/operator channel: PASS;
isolated logical backup/restore: PASS;
full regression: 226 passed, 0 failed, 2 ignored;
git diff --check: PASS.
```

Không gọi các evidence này là production deployment compliance.

## 4. Validation R13

R13 chỉ thay đổi documentation/report. Chạy fresh checks cho tree hiện tại:

```bash
cargo fmt --check
cargo check --all-targets
git diff --check
git status --short
git rev-parse HEAD
```

Không cần chạy lại full test chỉ để lặp evidence nếu R13 không thay đổi code/config/migration/runtime. Report phải ghi:

```text
fresh documentation/tree checks;
full runtime regression inherited from R8/R7;
production deployment tests NOT RUN/BLOCKED.
```

Nếu có bất kỳ code/config/migration/runtime change nào trước khi report R13 được tạo, bắt buộc chạy lại:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

## 5. Production boundary

Ghi chính xác các mục ngoài local scope:

```text
Authorized staging smoke: NOT RUN — environment/authorization unavailable;
production backup/KMS/restore: BLOCKED / NOT RUN;
immutable retention/legal hold: NOT VERIFIED / NOT RUN;
physical retention deletion: DEFERRED / NOT IMPLEMENTED;
alert/incident deployment drill: NOT RUN;
remote exact-SHA CI: NOT RUN;
release commit/tag: NOT AVAILABLE.
```

Không tự tạo provider giả, không dùng local MariaDB fixture để claim production, không trigger remote CI/release action và không ghi credential/run secret vào repository.

## 6. Maintenance mode

Sau R13, Phase 4 chuyển sang maintenance mode:

```text
security patch -> revision riêng và affected regression;
migration/schema change -> isolated restore/reconciliation trước traffic;
audit integrity incident -> fail closed, không rewrite history;
backup/KMS change -> deployment-owner evidence;
retention/legal policy change -> approval + revision riêng;
Admin API breaking change -> versioned revision;
rate-limit/operations change -> abuse/overflow regression;
production provider được cấp -> deployment verification revision.
```

Nếu không có trigger ở trên, không tiếp tục tạo R14/R15 chỉ để lặp lại tình trạng `NOT RUN` của deployment owner.

## 7. Report Revision 13

Tạo:

```text
docs/mcp-tool/phase-4/revision-13-rp.md
```

Report phải kết luận trực tiếp:

```text
implementation local: COMPLETE;
local runtime acceptance: PASS;
production compliance: PENDING / NOT CLAIMED;
maintenance handoff: CLOSED;
```

Phải gồm:

```text
R12 confirmation;
local acceptance matrix;
fresh checks và inherited full regression;
production boundary;
ownership/handoff dependencies;
maintenance triggers;
working tree/HEAD/release evidence;
remote exact-SHA CI status.
```

## 8. Acceptance Revision 13

Nếu các fresh documentation/tree checks PASS và không có code/runtime regression mới, kết luận:

```text
MCP Phase 4 / Revision 13: PASS local — implementation complete, production handoff pending
```

Đây là trạng thái nghiệm thu Phase 4 ở local scope. Không cần tạo revision mới chỉ vì các dependency sau vẫn chưa được cung cấp:

```text
production backup/KMS;
legal hold;
staging/production smoke;
remote CI;
release commit.
```

Nếu có failure mới trong code, test, contract consistency hoặc security boundary, dùng:

```text
MCP Phase 4 / Revision 13: PARTIAL local
```

## 9. Handoff

Sau khi R13 PASS:

```text
MCP Phase 4 local implementation: COMPLETE;
MCP Phase 4 local acceptance: PASS;
Production deployment verification: deployment-owner pending;
Maintenance mode: ACTIVE.
```

Chỉ mở revision sau R13 khi deployment owner cung cấp evidence thật hoặc có thay đổi code/schema/policy/security cần kiểm thử. Không tiếp tục kéo dài nghiệm thu local bằng các revision tài liệu lặp lại.
