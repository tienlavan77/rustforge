# ForgeRust MCP CLI Config — Revision 6
## Hướng dẫn nghiệm thu cuối local, chốt maintenance boundary và không mở rộng không cần thiết

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/mcp-cli-config-r5-rp.md`.
>
> Trạng thái: READY FOR FINAL ACCEPTANCE / MAINTENANCE BOUNDARY

## 1. Kết luận Revision 5

R5 đã giải quyết blocker full regression của R4:

```text
fixture owner/restored-schema pool: bounded
mcp integration targets: PASS
full all-target regression: 236 passed, 0 failed, 2 ignored
cargo fmt --check: PASS
cargo check --all-targets: PASS
git diff --check: PASS
```

R5 vẫn giữ boundary vendor trung thực:

```text
Claude schema probe: PASS
Claude actual client spawn/call: NOT AVAILABLE / NOT RUN
Codex project-local loading: UNSUPPORTED/NOT VERIFIED
Codex actual client spawn/call: NOT RUN
client allow/deny: UNSUPPORTED / NOT VERIFIED
ForgeRust stdio initialize/list/call/EOF: PASS
project A/B generated binding: PASS targeted
project A/B vendor-client isolation: NOT RUN
```

## 2. Có thể nghiệm thu chưa?

### 2.1 Nghiệm thu local

**Có thể nghiệm thu local là `PASS`**, dựa trên report R5, với phạm vi rõ:

```text
MCP CLI config / Revision 5: PASS local
```

Lý do:

```text
full regression mới có 0 failed;
fixture failure của R4 đã được xử lý;
CLI adapter, config merge, project scope và stdio lifecycle đã PASS;
Codex không bị claim là supported khi chưa có runtime evidence;
Claude vendor smoke được ghi NOT AVAILABLE / NOT RUN;
client-side filtering được ghi UNSUPPORTED / NOT VERIFIED;
không sửa global Claude/Codex settings.
```

### 2.2 Những gì chưa được nghiệm thu

Không được mở rộng kết luận thành:

```text
Claude Code runtime compatibility: PASS
Codex project-local runtime compatibility: PASS
client-side tool filtering: PASS
production/remote HTTP integration: PASS
```

Các mục này vẫn là `NOT RUN`, `UNSUPPORTED` hoặc `NOT VERIFIED` theo R5 report.

## 3. Kiểm tra trước khi đóng Revision 5

Trước khi ghi nhận acceptance chính thức, cần kiểm tra lại evidence tối thiểu sau:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Report R5 đã ghi `236 passed, 0 failed, 2 ignored`. Nếu rerun cho kết quả khác, report phải cập nhật theo kết quả mới; không giữ số cũ.

Phải xác minh hai test ignored vẫn có lý do hợp lệ trong source/output và không che regression mới. Nếu một ignored test liên quan trực tiếp tới CLI config hoặc fixture fix, phải chạy hoặc phân loại lại.

## 4. Kiểm tra chất lượng fixture fix

R5 report nói root cause là connection lifecycle và fixture diff đã giới hạn pool owner/restored schema. Trước khi đóng hoàn toàn, cần bảo đảm:

```text
production `create_pool` không bị thay đổi ngoài phạm vi test;
owner và restored-schema pool đều có giới hạn rõ;
fixture setup failure vẫn cleanup được;
không còn stale disposable process sau test;
full regression lặp lại không phụ thuộc shared application schema;
không có credential trong report/log/diff.
```

Nếu các điều kiện này đã được chứng minh bởi test/output R5, không cần tạo thêm code revision. Nếu chưa, chỉ bổ sung test/fixture evidence; không nới production pool hoặc đổi transport.

## 5. Boundary của Claude và Codex

Giữ các trạng thái sau trong report/release note:

```text
Claude `.mcp.json` schema: PASS
Claude actual smoke: NOT AVAILABLE / NOT RUN
Codex project-local: UNSUPPORTED hoặc NOT VERIFIED, tùy evidence cuối
Codex global config: ForgeRust không tự động ghi
client tool allow/deny: UNSUPPORTED / NOT VERIFIED
```

Nếu sau này có vendor binary/headless mode và muốn xác minh runtime, đó là một client-capability verification change riêng. Không mở R6 chỉ để lặp lại `NOT RUN` khi môi trường không cung cấp khả năng chạy an toàn.

## 6. Đối chiếu acceptance với phạm vi feature

Feature local được coi là hoàn tất khi:

```text
ForgeRust tạo project-local Claude settings đúng schema đã biết;
ForgeRust tạo/đọc Codex adapter theo safe refusal khi project-local chưa được chứng minh;
command/args bind deterministic bằng project ID;
merge bảo toàn unrelated entries;
remove/disable không đụng global settings;
EOF kết thúc child MCP process;
server-side policy vẫn là enforcement boundary;
full local regression không có failed test.
```

HTTP/Streamable HTTP không thuộc acceptance của CLI stdio feature; chúng vẫn thuộc Agent SDK/remote-client plan riêng.

## 7. Tạo report acceptance

Nếu rerun cuối vẫn đạt kết quả R5, cập nhật hoặc tạo report acceptance chứa:

```text
MCP CLI config / Revision 5: PASS local
```

và ghi rõ:

```text
vendor client smoke: NOT AVAILABLE / NOT RUN;
Codex project-local: UNSUPPORTED / NOT VERIFIED;
client filtering: UNSUPPORTED / NOT VERIFIED;
full regression: 236 passed, 0 failed, 2 ignored;
production/remote HTTP scope: out of scope.
```

Không cần tạo `mcp-cli-config-r6-rp.md` chỉ vì R5 đã PASS local. Nếu workflow bắt buộc có report R6, report đó chỉ nên là closure report và không được tạo thêm yêu cầu kỹ thuật mới.

## 8. Khi nào phải mở revision mới

Chỉ mở revision tiếp theo khi có một trong các thay đổi thật:

```text
fixture regression mới;
config schema thay đổi;
Claude/Codex client capability mới;
adapter code change;
security/policy regression;
EOF/lifecycle regression;
full regression lại có failed test.
```

Không mở revision mới chỉ để:

```text
lặp lại vendor smoke không thể chạy;
lặp lại Codex unsupported đã được ghi rõ;
chờ production deployment của HTTP/Agent SDK plan;
đổi nhãn PARTIAL khi local evidence đã đủ PASS.
```

## 9. Kết luận nghiệm thu

Với evidence trong R5 report, kết luận được phép là:

```text
MCP CLI config / Revision 5: PASS local — implementation complete
```

Phạm vi còn mở nhưng không phải blocker local:

```text
Claude actual vendor smoke: NOT AVAILABLE / NOT RUN
Codex project-local runtime: UNSUPPORTED / NOT VERIFIED
client-side tool filtering: UNSUPPORTED / NOT VERIFIED
```

Sau acceptance, chuyển feature sang maintenance mode: chỉ sửa khi có bug, security issue, schema/client capability change hoặc regression mới; không tiếp tục tạo revision tuần tự không có thay đổi thực tế.
