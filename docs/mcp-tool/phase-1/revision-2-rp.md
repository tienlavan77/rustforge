# ForgeRust MCP Tool — Phase 1 Report (Revision 2)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; remote exact-SHA CI: NOT RUN

## Thay đổi chính / Main changes

- Thêm integration target [tests/mcp_stdio.rs](/home/data/sites/rust-programs/forgerust/tests/mcp_stdio.rs) chạy binary `CARGO_BIN_EXE_forgerust` thật, truyền JSON-RPC qua stdin và đọc stdout.
- MCP stdio hiện xử lý bounded frame 64 KiB, EOF graceful, malformed JSON, invalid JSON-RPC, notification không có response, unknown method/tool và invalid arguments.
- stdout chỉ chứa JSON-RPC; lỗi startup/diagnostics đi stderr và đã được kiểm tra không lộ root path.
- `tools/list` trả schema tĩnh có required fields, type/range bounds, `additionalProperties: false`, scope server-bound và hướng dẫn agent gọi discovery trước khi coding/review/refactoring.
- `skills_load` chỉ nhận identity từ discovery gần nhất của cùng session, kiểm tra scope/checksum/revision và chặn `project_id`, path hoặc loader do caller truyền vào.
- Session giữ context project bất biến và evidence discovery riêng cho từng tiến trình.
- CLI project resolver được tách thành exact-root/metadata validation dùng chung. `--project-root` không còn phụ thuộc current working directory; explicit ID được kiểm tra tồn tại và metadata khớp. Current unregistered directory chỉ được phép global-only theo policy đã ghi trong CLI help.
- Source loader đọc bounded bytes; project source dùng `FileService`, global source dùng configured canonical root. Reference file-backed cũng đọc qua loader đúng scope, không dùng DB projection để che source drift/missing.
- Bổ sung typed errors cho source missing/unavailable, content/reference limit và read limit; không serialize path, SQL hay secret.

## No-context policy / Chính sách không có context

```text
registered cwd                 -> bind đúng project;
--project-root registered-root -> bind đúng project;
--project-id N                 -> bind N sau metadata validation;
unregistered cwd, no option    -> global-only;
unknown/ambiguous/mismatched   -> reject trước khi mở MCP session.
```

Global-only không phải unrestricted all-project access. Session không thể truyền root, absolute path, project khác hoặc FileService handle qua tool arguments.

## Binary evidence / Bằng chứng binary thật

`tests/mcp_stdio.rs` tạo các fixture project A/B, global root và source file thật. Test đã xác nhận:

- initialize, tools/list, ping, notification và EOF;
- malformed JSON, frame quá 64 KiB, unknown method/tool, missing/wrong-type/oversized arguments;
- project A từ `--project-root`, `--project-id` và current cwd đều bind cùng ID;
- session B không đọc nhầm skill A;
- global-only chỉ thấy global catalog;
- global load đọc file global thật và reference thật;
- project load đọc qua `FileService(A)`;
- discovery metadata không trả content hoặc absolute source root;
- selected skill ngoài discovery, scope giả, project override, checksum/revision sai đều bị từ chối;
- source deleted, source checksum drift, content/reference vượt giới hạn và symlink escape trả lỗi typed an toàn;
- stale/deleted/invalid status sau discovery không được load thành công;
- unknown project, unregistered root, ambiguous root và metadata mismatch đều fail trước protocol session.

Fixture project IDs được tạo UUID-backed trong test và bị dọn sau khi chạy; output diagnostic fixture chỉ dùng stderr của test, không đi vào MCP stdout.

## Files changed / Files added

- `src/modules/mcp/server.rs`
- `src/cli/commands/mcp.rs`
- `src/cli/commands/project.rs`
- `src/cli/command.rs`
- `src/modules/files/service.rs`, `src/modules/files/error.rs`
- `src/modules/skills/load.rs`, `src/modules/skills/source_loader.rs`, `src/modules/skills/error.rs`
- `src/shared/error/app_error.rs`
- `tests/mcp_stdio.rs`
- `tests/skill_search.rs` fixture isolation

Các file Rust mới/sửa đều có module summary song ngữ và documentation comment song ngữ cho function được thêm hoặc chạm tới.

## Validation / Kiểm thử

PASS:

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio -- --test-threads=1 --nocapture
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Full suite: **PASS**. Kết quả full suite gồm 2 test `#[ignore]` theo môi trường riêng: graph migration cần `R6_ISOLATED_DATABASE_URL`, và worker relation test đang bị chặn bởi production relation row chưa có. Các warning hiện hữu (`unused_mut`, `dead_code`, `rpassword`) không làm fail build.

Remote exact-SHA CI: **NOT RUN**. Release acceptance ở revision này là local-only.

## Deferred / Chưa làm

- HTTP/Streamable HTTP và Agent SDK client: MCP Phase 3.
- Dynamic registry, `tools/list_changed`, admin mutation tools: phase sau.
- Shell, arbitrary filesystem, network fetch, embedding/LLM và automatic commit/push: không thuộc R2.

## Kết luận / Conclusion

MCP Phase 1 Revision 2 đạt PASS local với production binary stdio integration, context resolution, global/project loader boundary, search-to-load evidence binding, error/bounds hardening và full local regression. Remote exact-SHA chưa chạy.
