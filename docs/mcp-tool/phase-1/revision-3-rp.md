# ForgeRust MCP Tool — Phase 1 Report (Revision 3)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; remote exact-SHA CI: NOT RUN

## Kết quả release verification / Release verification result

Revision 3 đã hoàn tất kiểm tra release cho MCP stdio Phase 1. Không triển khai HTTP/SDK hoặc dynamic registry. Binary thật `forgerust mcp-server` đã được chạy qua `CARGO_BIN_EXE_forgerust` với stdin/stdout JSON-RPC.

Working tree đang chứa các thay đổi MCP và các thay đổi liên quan từ Revision 2; commit hiện tại được tham chiếu để kiểm tra là:

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Remote exact-SHA CI: NOT RUN
```

Revision chưa commit/push vì R3 không được ủy quyền tự động commit/push.

## Smoke commands / Lệnh smoke

Đã kiểm tra CLI help production binary:

```bash
./target/debug/forgerust mcp-server --help
```

Kết quả xác nhận command thật có:

```text
forgerust mcp-server [OPTIONS]
--project-root <PROJECT_ROOT>
--project-id <PROJECT_ID>
```

Binary protocol smoke được thực hiện bởi `tests/mcp_stdio.rs`, tương đương cấu hình Agent CLI:

```json
{
  "mcpServers": {
    "forgerust-skills": {
      "command": "forgerust",
      "args": ["mcp-server", "--project-root", "<project-root>"]
    }
  }
}
```

## Project, explicit ID và global-only

Fixture release tạo project A/B và global root tạm thời, không chạm project production:

- `--project-root <A>` bind đúng A.
- `--project-id A` từ cwd ngoài project bind đúng A.
- Chạy từ cwd của A không truyền option bind đúng A.
- Chạy từ unregistered temporary directory không truyền option tạo session `global_only`.
- Project A chỉ thấy global + A; project B không xuất hiện.
- Project B chạy process riêng chỉ thấy global + B.
- `project_id` từ tool arguments bị từ chối.
- Unknown ID, unregistered root, ambiguous root và metadata mismatch bị reject trước khi mở session hợp lệ.

Policy được giữ nhất quán trong CLI help, resolver và test: một process stdio chỉ có một project context; nhiều project cần nhiều process.

## Protocol và Agent CLI compatibility

Harness production đã xác nhận:

- `initialize` trả protocol version, server info và tools capability.
- `notifications/initialized` không tạo response ngoài protocol.
- `tools/list` trả đúng ba tool static.
- `skills_discover`, `skills_load`, `skills_discover_and_load` có schema ổn định, required fields, enum scope, bounds và `additionalProperties: false`.
- `skills_discover_and_load` description yêu cầu agent gọi tool trước coding/review/refactoring, đọc content/references và dùng checksum/revision evidence.
- stdout chỉ có JSON-RPC; stderr không có secret hoặc full skill content.
- EOF kết thúc process bình thường; process không treo.

Không có vendor Agent CLI cụ thể trong repository. Vì vậy: **MCP protocol compatibility: PASS local harness; vendor Agent CLI compatibility: NOT AVAILABLE/NOT RUN**. Không dùng harness để claim vendor integration.

## Session isolation và security matrix

Đã kiểm tra qua binary boundary:

| Trường hợp | Kết quả |
|---|---|
| Hai process A/B đồng thời | PASS, context độc lập |
| Session A đọc project B | REJECT/không xuất hiện |
| Global-only đọc project skill | REJECT/không xuất hiện |
| Discovery rồi load bằng identity khác | `selected_skill_not_in_result_set` |
| Scope giả | `skill_scope_mismatch` |
| Checksum drift | `skill_checksum_mismatch` |
| Revision drift | `skill_revision_mismatch` |
| Source missing | `skill_source_not_found` |
| Stale/deleted/invalid status | `skill_not_active` |
| Absolute/traversal/path field | `invalid_request` |
| Symlink escape | `skill_source_unavailable` |
| Frame > 64 KiB | `request_too_large` |
| Malformed JSON | JSON-RPC parse error |
| Unknown method/tool | `method_not_found` / `tool_not_found` |
| Wrong type/missing/big argument | `invalid_request` |

Global source đọc qua canonical configured root; project source và project references đọc qua `FileService` với bounded read. Không có shell, arbitrary filesystem, external URL hoặc network fetch.

## Validation / Kiểm thử

Đã chạy PASS:

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Full local suite: **PASS**. Có hai test `#[ignore]` được giữ nguyên theo điều kiện môi trường riêng: graph migration cần `R6_ISOLATED_DATABASE_URL`; worker test relation bị chặn vì production relation row chưa có. Các warning `unused_mut`, `dead_code` và dependency `rpassword` không làm fail build.

## Known limitations / Giới hạn bàn giao

- Remote exact-SHA CI: **NOT RUN**.
- Vendor Agent CLI: **NOT AVAILABLE/NOT RUN**; chỉ có protocol harness local.
- Filesystem atomic snapshot cho MCP đọc source chưa phải capability riêng; bounded loader và checksum guard vẫn được giữ.
- HTTP/Streamable HTTP và Agent SDK: deferred MCP Phase 3.
- Dynamic registry, lifecycle admin và `tools/list_changed`: deferred MCP Phase 2.

## Final acceptance / Nghiệm thu cuối Phase 1

MCP Phase 1 Revision 3 đạt **PASS local**: binary stdio smoke, project/root/ID resolution, global-only policy, A/B isolation, loader binding, static schema, negative/security matrix và full local regression đều có evidence production-path. Remote exact-SHA chưa chạy; MCP Phase 2 dynamic registry và Phase 3 HTTP/SDK được deferred.
