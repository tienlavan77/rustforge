# Agent ACP — Phase 1, Revision 9: Đọc `file_read` theo đường dẫn và khoảng dòng

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 8. Trạng thái đầu vào: **PARTIAL**. Revision 8 đã mở staged-edit local qua EditWorkspace và approval host-bound. Revision 9 tập trung làm rõ contract `file_read` khi agent đọc source qua ACP → MCP ForgeRust: đọc theo `path` và khoảng dòng, không dùng code-symbol lookup, không nạp toàn bộ file vào bộ nhớ và không vượt FileService/session boundary.

## 1. Mục tiêu và phạm vi

Flow cần đạt:

```text
ACP adapter
  → MCP client
    → ForgeRust `file_read`
      → trusted project/session context
        → FileService path policy
          → bounded streaming reader
            → requested line range
```

Request tối thiểu:

```json
{
  "path": "src/lib.rs",
  "start_line": 120,
  "end_line": 150,
  "max_bytes": 65536,
  "include_line_numbers": true
}
```

`file_read` phải đọc theo đường dẫn project-relative và trả đúng excerpt theo dòng. Nó **không** được:

- gọi `code_read` hoặc yêu cầu symbol/index để đọc file;
- đọc toàn bộ file thành `Vec<u8>` rồi mới chọn dòng;
- materialize toàn bộ danh sách dòng thành `Vec<&str>` hoặc cấu trúc tương đương;
- nhận `project_id`, root path, workspace ID hoặc transaction ID từ agent;
- bypass FileService để mở path tùy ý;
- coi `max_bytes` là quyền vượt giới hạn file tối đa của policy.

Revision 9 không mở thêm tool, không thay đổi approval của `edit_commit`, không claim live Codex/Claude hoặc OS sandbox. Phase 1 vẫn **PARTIAL** nếu thiếu live adapter, discovery isolation, runner isolation hoặc remote CI.

## 2. Contract hiện có cần giữ

`file_read` tiếp tục là một ForgeRust MCP tool thuộc các profile:

```text
forgerust_read_only
forgerust_staged_edit
```

Không thêm `file_read` vào `direct_text_only`; profile đó vẫn có:

```text
servers = []
tools = []
no project binding
```

Input phải được validate bounded trước khi đọc:

- `path` không rỗng, project-relative và không chứa traversal/absolute path;
- `start_line >= 1` khi được truyền;
- `end_line >= start_line`;
- `max_bytes` nằm trong giới hạn policy;
- `include_line_numbers` chỉ đổi renderer, không đổi phạm vi đọc;
- không echo token, root tuyệt đối, raw arguments hoặc nội dung ngoài excerpt trong lỗi.

Response nên giữ metadata hiện có để client có thể phân trang:

```text
path
start_line
end_line
bytes_returned
content
sha256
source
truncated
total_lines
next_line
next_byte_offset
numbered_content
```

`sha256` là fingerprint của toàn bộ snapshot đã đọc, không phải checksum riêng của excerpt. `source` phải phân biệt tối thiểu `disk` và `staged`. `next_line`/`next_byte_offset` chỉ được trả khi còn dữ liệu chưa trả hoặc bị giới hạn bởi `max_bytes`.

## 3. P0 — Tách rõ path read với code-symbol read

Giữ ranh giới semantic:

| Tool | Input chính | Mục đích |
| --- | --- | --- |
| `file_read` | `path`, line range, byte limit | Đọc file theo đường dẫn và dòng |
| `code_read` | symbol/index identity, checksum | Đọc source excerpt của symbol đã resolve |
| `code_search` | query/scope/filter | Tìm symbol hoặc code evidence |
| `code_grep` | bounded text query | Tìm chuỗi qua search boundary |

ACP/MCP dispatcher phải truyền nguyên các field `start_line`, `end_line`, `max_bytes` và `include_line_numbers` vào `file_read`. Không được biến request path thành truy vấn symbol, không được tự gọi `code_search` để tìm file trước khi đọc.

Nếu adapter gửi request thiếu khoảng dòng, dùng default bounded đã được contract quy định; không suy ra rằng thiếu range nghĩa là cho phép đọc không giới hạn. Nếu tool schema không đủ để biểu đạt range hoặc limit, profile phải fail closed thay vì silently gọi đường đọc cũ.

## 4. P0 — Đọc streaming qua FileService

### 4.1 Disk snapshot

Đường đọc disk phải đi qua FileService và giữ project/session binding:

1. Acquire workspace/read guard.
2. Resolve project-relative path qua policy hiện có.
3. Reject protected path, symlink escape, non-regular file và file vượt `MAX_FILE_BYTES`.
4. Mở file bằng helper đã giữ no-follow/canonical-root checks.
5. Đọc qua reader bounded theo fixed-size chunks, không đọc cả file vào memory.
6. Tính SHA-256 incremental trong lúc đọc.
7. Quét line boundaries và giữ lại chỉ phần excerpt cần trả.
8. Kiểm tra fingerprint sau khi đọc; nếu source đổi trong lúc snapshot thì trả lỗi conflict/busy phù hợp, không trả snapshot trộn.

Callback hoặc helper mới trong FileService phải tiếp tục là API nội bộ bounded. Không expose raw filesystem handle, absolute path hoặc callback tùy ý qua MCP arguments.

### 4.2 UTF-8 và line boundary

Reader phải xử lý đúng dữ liệu vắt qua nhiều chunk:

- giữ byte carry khi UTF-8 code point bị cắt giữa hai lần đọc;
- giữ fragment của dòng dài hơn một chunk;
- xử lý `\\n`, `\\r\\n` và final line không có newline nhất quán;
- reject invalid UTF-8 và NUL theo policy hiện có;
- không tính byte của carry hai lần vào checksum hoặc `bytes_returned`;
- không để `include_line_numbers` làm thay đổi checksum/content semantic.

Không dùng `String::from_utf8` trên toàn bộ file hoặc `split_inclusive` tạo danh sách toàn bộ dòng. Chỉ materialize excerpt và phần metadata bounded cần thiết.

### 4.3 Staged overlay

Khi session có EditWorkspace snapshot:

- `Deleted` phải trả `file_not_found` hoặc lỗi public tương đương;
- `Modified`/`Created` phải được đọc từ overlay, không đọc bản disk cũ;
- overlay read phải dùng cùng line-range/byte-limit/UTF-8 semantics như disk;
- file chưa có entry staged mới đọc disk qua FileService;
- không commit, không thay đổi file thật và không tự động mở approval.

Nếu overlay content đã ở dạng memory snapshot, vẫn phải giới hạn output/materialized excerpt và không tạo thêm danh sách toàn bộ dòng. Quy tắc bounded memory áp dụng cho disk path bắt buộc; implementation nên giữ cùng helper để tránh hai semantics khác nhau.

## 5. P0 — Giữ response và pagination đúng

Implement theo state machine bounded thay vì cắt chuỗi sau khi đọc toàn file:

```text
scan chunk
  → update hash/line counters
  → decode complete text boundary
  → collect only requested lines
  → enforce max_bytes on returned excerpt
  → retain continuation metadata
```

Các invariant:

- `total_lines` phản ánh toàn bộ snapshot hợp lệ, kể cả khi excerpt chỉ là một dòng;
- `start_line`/`end_line` phản ánh range thực sự được trả, không phải range được yêu cầu khi không có dòng;
- `bytes_returned == content.len()` theo byte UTF-8 trả về;
- `next_byte_offset` là offset byte trong snapshot, không phải offset của chuỗi đã render số dòng;
- `numbered_content` chỉ xuất hiện khi được yêu cầu và không làm thay đổi `content`;
- `truncated` phải nhất quán với `next_line`;
- file rỗng, range vượt EOF, final unterminated line và `max_bytes` nhỏ đều có response/error contract rõ ràng.

Không dùng checksum của excerpt để thay thế checksum snapshot. Nếu source thay đổi giữa pre-read và post-read fingerprint, không trả metadata của snapshot không nhất quán.

## 6. P0 — MCP admission và ACP forwarding

Trong `src/modules/mcp/server.rs` và đường supervisor ACP:

- schema tool phải công khai đầy đủ path/range/limit fields với giới hạn bounded;
- admission vẫn reject `project_id`, root, workspace, transaction, command, endpoint, credential và server overrides;
- `file_read` chỉ dùng trusted project context của `BoundMcpSession`;
- read-only và staged profile đều gọi cùng production `file_read` path;
- staged profile chỉ cho đọc overlay của chính session;
- adapter không thể chọn project khác bằng cách đổi argument;
- không merge user/project/external MCP config;
- `tools/list` và actual dispatch phải cùng registry snapshot;
- nếu MCP readiness hoặc declaration không đúng, fail trước prompt, không fallback sang MCP rỗng.

Thêm test ACP/MCP thật chứng minh một request có `start_line/end_line` đi xuyên qua dispatcher và trả đúng excerpt. Test này phải phân biệt với unit test gọi trực tiếp helper Rust.

## 7. P1 — Test matrix

### 7.1 Unit streaming

Bổ sung matrix cho helper production:

- newline đúng tại boundary 8192 bytes;
- UTF-8 code point bị cắt ở từng byte position gần boundary;
- một dòng dài hơn nhiều chunks;
- CRLF bị tách giữa `\\r` và `\\n`;
- final line không có newline;
- range ở đầu, giữa và cuối file;
- range vượt EOF;
- `max_bytes` cắt giữa dòng và giữa ký tự Unicode;
- file rỗng;
- invalid UTF-8 sau nhiều chunk;
- NUL sau nhiều chunk;
- checksum incremental bằng checksum của cùng snapshot;
- total line count và continuation offset chính xác.

### 7.2 FileService/integration

Dùng FileService để tạo fixture và kiểm tra:

- file lớn có requested range rất xa đầu file không trả nhầm dòng;
- disk checksum khớp service checksum;
- staged modified/created đọc overlay;
- deleted staged entry bị reject;
- path traversal, absolute path, protected path, cross-project và missing file bị reject;
- source mutation giữa pre-read/post-read không trả snapshot lẫn lộn;
- không có code-index lookup side effect khi gọi `file_read`.

Không dùng direct `std::fs` để giả lập production read/write trong acceptance test. Fixture setup có thể dùng helper test được chấp nhận, nhưng assertion về boundary phải đi qua FileService/MCP path.

### 7.3 ACP → MCP

Fake ACP chỉ dùng để kiểm tra protocol plumbing, không claim upstream compatibility. Tối thiểu:

1. Host tạo đúng một ForgeRust MCP declaration.
2. Adapter fixture gửi `file_read` với `path`, `start_line`, `end_line`, `max_bytes`.
3. MCP server trả excerpt đúng range, source và continuation metadata.
4. Request có project/workspace override bị deny.
5. Adapter không mở MCP hoặc sửa declaration bị host từ chối trước prompt.
6. Completion/error/EOF/timeout/cancel đều cleanup MCP và không commit overlay.

Nếu viết fixture riêng cho Codex và Claude, phải ghi riêng contract evidence. Chạy cùng literal fixture qua hai builder không phải bằng chứng upstream compatibility độc lập.

## 8. Logging và security

Cho phép log bounded:

- profile (`forgerust_read_only` hoặc `forgerust_staged_edit`);
- tool name;
- lifecycle status;
- source kind (`disk`/`staged`);
- result size/truncation status;
- redacted checksum nếu cần correlation.

Không log:

- raw prompt hoặc raw MCP request;
- file bytes, full content hoặc raw diff;
- absolute root/path outside the public relative path;
- MCP token, approval capability, provider credential;
- raw adapter stderr hoặc unfiltered tool arguments.

Output terminal phải không diễn giải content control sequence/bidi như control. File content trả qua tool là dữ liệu không tin cậy; renderer phải tiếp tục escaping/filtering theo policy hiện có.

## 9. Validation và report

Sau source change chạy tuần tự, không có Cargo process cạnh tranh:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test file_read -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

- direct path/range unit tests;
- FileService disk snapshot tests;
- staged overlay read tests;
- ACP → MCP parameter forwarding;
- project/session/path isolation;
- mutation detection;
- read-only regression;
- staged approval/no-implicit-commit regression;
- Codex contract/live;
- Claude contract/live;
- OS runner isolation;
- remote CI.

Không cộng targeted counts vào full aggregate. Test ignored ghi rõ và không tính PASS. Local tests không phải remote CI evidence. Nếu index chưa refresh, ghi rõ việc dùng `file_read`/inspection fallback; không tuyên bố code_search evidence khi chưa có checksum-index result.

## 10. Definition of Done

Revision 9 chỉ đạt trong phạm vi local khi:

1. `file_read` nhận và giữ đúng path/range/limit fields từ MCP dispatcher.
2. Disk read dùng FileService, root/no-follow policy và bounded streaming reader.
3. Không dùng `code_read`, symbol index hoặc full-file line vector cho đường `file_read`.
4. UTF-8, CRLF, line dài, final line và chunk boundary có test.
5. `sha256`, `total_lines`, `next_line`, `next_byte_offset` và numbered output đúng contract.
6. Staged overlay có cùng semantics và không đọc nhầm disk snapshot.
7. Mutation giữa fingerprint trước/sau bị phát hiện; không trả snapshot trộn.
8. ACP → MCP integration test chứng minh range fields không bị rơi và project binding vẫn server-side.
9. Không có implicit edit commit trong bất kỳ nhánh success/error/EOF/timeout/cancel/disconnect.
10. Codex/Claude live, external discovery isolation, OS sandbox/descendant cleanup và remote CI được báo cáo riêng; không suy từ fake ACP/MCP fixture.

Nếu chưa đạt một mục, ghi chính xác `PARTIAL`, `NOT VERIFIED` hoặc `BLOCKED`; không gọi việc đọc được một excerpt đơn giản là đã nghiệm thu toàn bộ `file_read`.
