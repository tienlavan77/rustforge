# Bước 6 — Kế hoạch tích hợp read-only catalog hiện có vào chat

Ngày lập kế hoạch: 2026-12-18.

## Mục tiêu

Mở rộng khả năng khảo sát của agent trong cùng chat session sau `file_read`, `code_search` và `code_read`. Các implementation `code_grep`, `skills_discover`, `skills_load` và `skills_discover_and_load` đã có trong source; Bước 6 chỉ tích hợp chúng vào chat MCP, không viết lại domain logic:

- `skills_discover`;
- `skills_load`;
- `skills_discover_and_load`.

Agent có thể tìm code theo pattern, tìm skill phù hợp với ngôn ngữ/nhiệm vụ, tải nội dung skill đã được ingest và dùng kết quả đó để tư vấn hoặc chuẩn bị công việc. Bước này không mở sửa file, overlay, chạy lệnh, test execution, commit hoặc push.

Approval là policy tùy chọn. Read-only tools trong Bước 6 không cần approval; actor/project/profile chỉ cần có quyền đọc và session binding hợp lệ.

## Boundary bất biến

- `project_id`, owner, session, profile và catalog do server bind; agent không thể override bằng arguments.
- `code_grep` luôn chạy qua FileService/code-grep domain path trong project root, giữ exclude/gitignore và output bounds.
- Skill project chỉ được đọc theo project scope; skill global chỉ được đọc từ catalog global đã ingest/authorized.
- Skill load bắt buộc kiểm tra `skill_id`, scope, checksum và revision; mismatch phải fail closed.
- Không đọc path/root/loader tùy ý từ agent; agent chỉ chọn ID và evidence từ discovery.
- Query, pattern, filter, skill metadata và result summary được bounded trước khi gửi provider hoặc ghi timeline.
- Không lưu credential, JWT, API key, absolute path, raw provider payload hoặc raw filesystem error.
- Reopen/reconnect chỉ đọc timeline; không chạy lại grep, discover hoặc load.
- Không dùng route native invoke cũ để thực hiện chat continuation.

## Catalog contract

Chat MCP snapshot sau Bước 6 gồm:

```text
file_read
code_search
code_read
code_grep
skills_discover
skills_load
skills_discover_and_load
```

Các tool mutation và execution vẫn bị loại khỏi snapshot:

```text
edit_begin, edit_file, edit_diff, edit_commit,
write_file, delete_file, run_command, run_test, commit, push
```

Registry phải tạo một snapshot deterministic, không để provider tự thêm tool. `tools/list` cho chat và provider transport dùng cùng schema canonical.

## Luồng tích hợp `code_grep` hiện có

```text
provider tool_call(code_grep)
  -> validate project/session/catalog và schema strict
  -> map request vào code_grep domain service
  -> FileService root/exclude/gitignore guard
  -> bounded matches/files/count/context response
  -> persist ToolCall + ToolResult + evidence
  -> provider tiếp tục trả lời trong cùng lượt
```

### Input contract

- `mode`: `matches`, `files_with_matches`, `files_without_match`, `count`, `count_matches`, `files`;
- `pattern` hoặc `patterns`, giới hạn 512 ký tự/item và số lượng bounded;
- `fixed_strings`, `case_mode`, `word`, `line_regexp`, `multiline`, `multiline_dotall`;
- `path`/`paths`, `glob`/`iglob`, `file_type`, `type_not` chỉ là project-relative filters;
- `max_depth`, `max_filesize`, `context_lines`, `before_context`, `after_context` bounded;
- `limit`, `max_per_file`, `max_columns`, `sort`, `sort_desc` bounded;
- `include_hidden`, `respect_gitignore`, `include_overlay`, `include_symbols`, `stats` theo policy.

Server bỏ qua hoặc từ chối mọi field root/project/loader/command không thuộc schema.

### Output contract

Kết quả chỉ gồm path tương đối, line/column bounded, match/context đã escape, count/stats và truncation metadata. Không trả file body vượt giới hạn hoặc absolute path. Summary renderer hiển thị pattern/path/filter an toàn và số match.

## Luồng tích hợp `skills_discover` hiện có

```text
provider tool_call(skills_discover)
  -> server lấy project binding từ ChatSession
  -> SkillAgent::discover / skill_search::search
  -> merge project/global theo policy
  -> trả skill_id, scope, title, language/task tags,
     checksum, revision và metadata bounded
```

### Input contract

- `query`: bounded, bắt buộc;
- `language`, `task`: optional bounded filters;
- `limit`: bounded theo catalog.

Agent không gửi `root`, filesystem path, repository URL hoặc loader implementation.

### Output contract

Discovery trả metadata để chọn skill, không trả toàn bộ nội dung. Mỗi result có `skill_id`, `scope`, `content_checksum`, `source_revision`, title/summary và provenance bounded.

## Luồng tích hợp `skills_load` hiện có

```text
provider tool_call(skills_load)
  -> kiểm tra skill_id + scope được discovery trả về
  -> SkillLoadRequest project binding server-side
  -> verify checksum/revision và scope
  -> FileService/catalog storage đọc nội dung bounded
  -> trả SkillDocument đã redacted/bounded
```

### Input contract

- `skill_id` dương;
- `scope`: `global` hoặc `project`, nhưng phải khớp result/policy;
- `expected_checksum`: bắt buộc đúng định dạng;
- `expected_revision`: nullable nhưng nếu discovery có thì phải khớp;
- `include_references`, `reference_limit` bounded.

Mismatch trả `stale_skill`/`skill_not_found`/`scope_denied`, không fallback sang skill khác.

## Luồng tích hợp `skills_discover_and_load` hiện có

Tool này chỉ là composition server-side của `discover` rồi `load_selected`:

1. chạy discovery với query/language/task/limit;
2. kiểm tra `selected_skill_id` nằm trong result hiện tại;
3. tự truyền checksum/revision từ result vào `SkillLoadRequest`;
4. load nội dung theo scope đã được server bind.

Không cho agent tự cung cấp checksum khác để bypass stale guard.

## File/module cần sửa

### Catalog và MCP adapter

- `src/modules/mcp/chat_session.rs`
  - mở allowlist thêm `code_grep`, `skills_discover`, `skills_load`, `skills_discover_and_load`;
  - lấy schema từ trusted registry;
  - thêm `call` path read-only dùng chung.
- `src/modules/mcp/server.rs`
  - giữ schema/handler `code_grep` và skill tools thống nhất;
  - kiểm tra project context và scope policy;
  - projection result bounded cho chat.
- `src/modules/mcp/registry.rs`
  - deterministic catalog snapshot và handler mapping;
  - test không có mutation tool trong chat snapshot.

### Provider parser/transport

- `src/modules/agent_profiles/chat_tools.rs`
  - mở allowlist parser cho bảy read-only tools;
  - giữ tool name, call ID và arguments strict.
- `src/modules/agent_profiles/chat_transport.rs`
  - truyền toàn bộ catalog canonical sang Anthropic Messages/OpenAI Responses;
  - không copy schema riêng theo provider.

### Chat continuation/timeline

- `src/modules/chat_sessions/service/tool_turn.rs`
  - dispatch thêm code_grep và skill tools;
  - giữ admission trước/sau mỗi tool;
  - persist call/result summary và evidence.
- `src/modules/chat_sessions/timeline.rs` và `events.rs`
  - kiểm tra payload đủ lưu grep filter, match count, skill checksum/revision/scope;
  - thêm field backward-compatible nếu thiếu.
- `src/modules/chat_sessions/service/timeline_store.rs`
  - lưu result bounded/reference, không copy raw result vượt budget.

### Domain implementations được tái sử dụng

- `code_grep` implementation hiện có: tái sử dụng production service; chỉ thêm chat adapter/binding.
- `src/modules/tools/skill_search.rs`: giữ nguyên `SkillSearchRequest -> search -> SkillSearchResponse`.
- `src/modules/skills/agent.rs`, `src/modules/skills/load.rs`: gọi các adapter discovery/load hiện có.
- `src/modules/skills/error.rs`: tái sử dụng safe error mapping hiện có.

## File mới cần thêm

- `src/modules/mcp/chat_read_tools.rs`: typed request/response projection cho code_grep và skill tools, nếu không thể giữ trong `chat_session.rs`.
- `tests/chat_read_catalog.rs`: catalog/schema/parser/allowlist tests.
- `tests/chat_skill_tools.rs`: discovery/load checksum, revision, scope và redaction tests.
- `tests/chat_code_grep.rs`: integration code_grep qua FileService, bounds, multiline, exclude và cross-project tests.
- `tests/support/chat_read_fixture.rs`: disposable project, index và skill catalog fixture dưới `.forgerust/tmp`.
- `tests/support/chat_read_pty.py`: PTY search/grep/skill-load render và quit/reopen test.

Không thêm migration nếu timeline hiện tại lưu được metadata bounded. Chỉ tạo migration khi cần cột/reference mới và phải giữ migration checksum/deployment gate.

## Phân kỳ triển khai

### 6.1 — Catalog và parser cho implementation hiện có

1. Đối chiếu trusted registry descriptors.
2. Mở snapshot đúng bảy read-only tools.
3. Mở parser Anthropic/OpenAI và schema canonical.
4. Test reject unknown/mutation tool và project/root override.

### 6.2 — Adapter `code_grep`

1. Nối tool_turn vào domain code_grep hiện có.
2. Tái sử dụng validation filter/bounds/multiline/context hiện có.
3. Persist summary/result reference và progress events.
4. Test output lớn, exclude, overlay policy và cross-project denial.

### 6.3 — Adapter skills discovery/load

1. Gọi `SkillAgent::discover` hiện có.
2. Gọi `load_selected` hiện có với checksum/revision guard.
3. Gọi composition `discover_and_load` hiện có.
4. Test global/project scope, stale revision, missing skill, reference limit và redaction.

### 6.4 — Chat continuation, renderer và restore

1. Gửi tool result đúng provider call ID.
2. Render tên tool, query/skill metadata, status và summary một lần.
3. Persist/reopen timeline theo đúng thứ tự.
4. Reconnect không replay tool/provider.

### 6.5 — CLI/API parity

1. Thêm CLI diagnostics dùng shared domain path:

   ```text
   forgerust project grep ...
   forgerust skills discover ...
   forgerust skills load ...
   ```

2. Nếu browser/automation cần, thêm API read-only scoped cho grep/skills.
3. So sánh semantic result CLI/API/chat trên cùng fixture.

## Kiểm thử bắt buộc

### Unit/contract

- Catalog chỉ có bảy read-only tools.
- Schema strict, bounds và unknown-field rejection.
- Provider mapping Anthropic/OpenAI giữ call ID.
- Tool result không lộ secret/absolute path/raw payload.

### Disposable integration

- Project fixture dưới `.forgerust/tmp` và schema MariaDB disposable.
- `code_grep` matches/count/multiline/context/exclude/path filter.
- Cross-project/path escape bị từ chối.
- Skill project/global discovery đúng scope.
- Load checksum/revision mismatch fail closed.
- Reference limit/output limit được áp dụng.
- Timeline thứ tự user → tool call/result → assistant text đúng.

### Chat/PTY

- Chat gọi grep rồi trả lời.
- Chat discover → load skill rồi trả lời.
- Tool progress hiển thị một lần, bounded và không lệch layout.
- `::quit`/reopen giữ timeline, không provider/tool replay.
- ESC/Ctrl+C giữa read-only tool giữ behavior Bước 4.

## Acceptance gate

Bước 6 đạt **COMPLETED targeted/local** khi:

- Bảy read-only tools xuất hiện đúng catalog và chạy trong cùng session.
- `code_grep` và skill tools giữ project/global scope, checksum/revision và bounds.
- Timeline/renderer/reconnect không duplicate hoặc replay.
- CLI/API (nếu bật) dùng chung domain path và semantic parity.
- Disposable integration và targeted PTY/continuation tests PASS.

Không cần approval cho các tool đọc này. Mutation/overlay/commit thuộc Bước 7 theo thứ tự mới; dùng policy approval/direct-authorized của server. UX kế hoạch và approval trong hội thoại chuyển sang Bước 8.

Provider live, full regression và Remote CI báo riêng; targeted/local PASS không tự nâng N6 lên release COMPLETE.
