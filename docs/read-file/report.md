# File Read Report

## Revision 1 — Bounded project file reader

Status: **COMPLETED locally — production implementation and regression validation pass; remote CI evidence is not claimed.**

### Implemented

- Added src/modules/tools/file_read.rs with a separate bounded path/range contract.
- Kept code_read symbol-only; file_read does not create symbol, index, relation or publication evidence.
- Added 1-based inclusive ranges, 500-line span limit, 64 KiB output limit, 2 MiB source limit, UTF-8 validation and continuation metadata.
- Added LF/CRLF, Unicode, empty-file, final-newline and partial UTF-8-safe byte handling.
- Added source type (disk/staged), checksum, total lines, bytes returned and optional line-numbered presentation.
- Added stable redacted error categories for invalid path/range, protected path, missing project/root, missing file, recovery/busy, size and unsupported source.
- Added strict request schema with unknown fields rejected; caller cannot provide project, root, workspace or transaction scope.
- Added EditWorkspace precedence: Modified/Created read staged bytes; Deleted returns file_not_found without disk fallback; unbound reads use FileService disk access.
- Added FileService read_source_snapshot with workspace read guard, project-relative resolution, no-follow handling, canonical checks and fingerprint race detection.
- Registered file_read in MCP registry, builtin catalog, persistence and stdio dispatch.
- Kept file_read project-bound and hidden from HTTP/global projections; caller project_id override is rejected.
- Added bounded audit metadata only; raw content is not logged.
- Added compact terminal rendering support without changing file-read wire payload or MCP JSON-RPC.

### Validation

- cargo fmt --all --check: PASS.
- cargo check --all-targets: PASS.
- cargo clippy --lib --tests: exit 0 with existing repository warnings.
- cargo test --lib file_read: 1 passed / 0 failed / 0 ignored.
- cargo test --test file_read: 2 passed / 0 failed / 0 ignored.
- Targeted regression suites passed: file_read 2, mcp_stdio 6, edit_workspace 6, code_grep 11, tool_display 8 and mcp_cli_tools_local_mutation 13.
- Full cargo test --all-targets --no-fail-fast -- --test-threads=1: exit 0, no failed tests. Existing graph reconciliation migration test was ignored because it requires R6_ISOLATED_DATABASE_URL; ignored is not counted as PASS.
- Production integration exercised FileService and disposable MariaDB fixture paths for disk, Modified, Created, Deleted, project isolation, MCP stdio policy, bootstrap replay and no-index-row assertions.
- Post-edit code_search -> code_read verified current checksums for file_read, MCP builtin definitions and the integration test. The newly added FileService snapshot method was not yet present in the indexed symbol catalog, so its verification used narrow source inspection and is recorded as MCP-index fallback.

### Known limits

- No remote CI run is recorded for this workstream.
- file_read is available through bound ForgeRust MCP stdio; HTTP/global projections intentionally hide it.
- Compact terminal rendering is implemented, but a live external Codex/Claude ACP adapter is outside this revision.

The file_read Revision 1 implementation is locally accepted with the explicit ignored-test and remote-evidence limits above.

## Revision 2 — Hướng dẫn sử dụng và xác minh contract (2026-12-11)

Trạng thái: **COMPLETED locally cho phạm vi hướng dẫn Revision 2**. Revision 2 là tài liệu sử dụng runtime hiện có, không yêu cầu thêm API hoặc thay đổi thuật toán Rust. Không claim lại full regression hoặc Remote CI từ Revision 1.

### Tóm tắt báo cáo trước khi bổ sung

Báo cáo hiện có chỉ gồm Revision 1: đã triển khai reader bounded qua FileService/overlay, đăng ký MCP stdio, kiểm tra path/root/project và không tạo index evidence. Revision 1 ghi nhận targeted/local full-suite pass, có một test graph reconciliation ignored vì cần `R6_ISOLATED_DATABASE_URL`. Giới hạn đã nêu: chưa có Remote CI, HTTP/global cố ý ẩn tool, external Codex/Claude adapter chưa được nghiệm thu. Giữ nguyên toàn bộ lịch sử và số liệu Revision 1 ở trên.

### Công việc mới

- Đã đọc `docs/read-file/revision-2.md` và đối chiếu `file_read::read`, response/excerpt, MCP schema, integration tests và terminal renderer. Dùng MCP `code_search → code_read` cho hàm đọc; đọc hẹp các dòng liên quan cho schema/test/renderer. Không thay đổi runtime Rust trong revision hướng dẫn này.
- Tạo [guide.md](guide.md): cài/kết nối project-local, ví dụ arguments và JSON-RPC `tools/call`, default/range, overlay, checksum, continuation, lỗi, giới hạn bảo mật và kiểm thử.
- Cập nhật [../tools.md](../tools.md): thêm `file_read`, sửa thông tin cũ cho rằng `code_grep` chưa được đăng ký MCP, liên kết guide và làm rõ `file_read` không cần code index.
- Mọi thay đổi tài liệu được stage/commit qua ForgeRust MCP edit workspace/FileService; đây không phải Git commit.

### Những điểm hướng dẫn được làm rõ theo code thực tế

- Default: dòng 1–80, `max_bytes=65536`, `include_line_numbers=true`; tối đa 500 dòng/request và source 2 MiB.
- 64 KiB giới hạn `content`, không phải tổng JSON wire payload hoặc `numbered_content`. `bytes_returned` đo byte của `content`; checksum thuộc toàn bộ snapshot.
- `truncated=true` cả khi dừng ở cuối range nhưng file còn nội dung. File rỗng trả range 0/0.
- Source quá lớn trả `file_too_large`; `max_bytes` sai giới hạn trả `invalid_range`. Không quảng bá các mã `source_too_large`/`output_too_large` chưa có trong implementation. Giảm range không giải quyết source vượt 2 MiB.
- `next_byte_offset` là output evidence, chưa phải input byte-pagination; guide nói rõ giới hạn với dòng dài hơn 64 KiB.
- Renderer chỉ hỗ trợ presentation ở host đã tích hợp input/renderer, chưa chứng minh phím tương tác trực tiếp trong Codex/Claude. Worker không cần active để MCP đọc file, còn watcher/index là tác vụ riêng.

### Validation mới

| Lệnh / suite | Kết quả lần chạy này |
| --- | --- |
| `cargo fmt --all --check` | PASS |
| `git diff --check -- docs/tools.md` | PASS |
| `cargo test --lib file_read -- --test-threads=1` | Lần đầu compile bị `rustc` SIGBUS trong incremental on-disk cache; test chưa thực thi, không tính PASS |
| `CARGO_INCREMENTAL=0 cargo test --lib file_read -- --test-threads=1` | PASS: 1 passed / 0 failed / 0 ignored; 131 filtered out |
| `cargo test --test file_read --test mcp_stdio --test edit_workspace --test code_grep --test tool_display -- --test-threads=1` | Exit 0; kết quả từng suite ở dưới |

Kết quả từng integration suite trong cùng lần chạy mới:

- `file_read`: 2 passed / 0 failed / 0 ignored.
- `mcp_stdio`: 6 passed / 0 failed / 0 ignored.
- `edit_workspace`: 6 passed / 0 failed / 0 ignored.
- `code_grep`: 11 passed / 0 failed / 0 ignored.
- `tool_display`: 8 passed / 0 failed / 0 ignored.

Smoke thật qua binary đã cài `/home/tienlavan/.local/bin/forgerust mcp-server --project-id 10`, sau initialize/initialized, gọi `file_read` trên `src/modules/tools/file_read.rs`:

- Arguments chỉ có path: PASS, disk, dòng 1–80, 3542 byte, có numbered content.
- Range 1–80 + `include_line_numbers=true`: PASS, disk, 3542 byte.
- Range 20–60 + `max_bytes=16384` + `include_line_numbers=false`: PASS, disk, 1498 byte, numbered content null.
- Kiểm tra process exit 0, không có JSON-RPC/tool error, range/source đúng, độ dài UTF-8 khớp `bytes_returned` và không vượt max byte. Đây là MCP stdio production smoke, không phải bằng chứng external Codex/Claude UI.

### Giới hạn nghiệm thu

- Hoàn tất phạm vi hướng dẫn Revision 2 và kiểm chứng mẫu request qua CLI/MCP thật; không có thay đổi runtime Rust cần build/cài lại trong revision này.
- Không chạy lại `cargo check --all-targets`, clippy hay full all-target test cho lần sửa tài liệu này; kết quả Revision 1 giữ nguyên là bằng chứng lịch sử.
- Không có Remote CI mới, không commit/push Git trong yêu cầu này.
- Byte-offset input, HTTP/global `file_read` và external host renderer adapter không thuộc yêu cầu Revision 2, chưa được triển khai hoặc nghiệm thu thêm.

## Revision 3 — Dùng trong project và kiểm tra hiển thị (2026-12-11)

Trạng thái: **COMPLETED locally trong phạm vi tài liệu Revision 3**. Theo chính revision này: không thay đổi runtime, không nghiệm thu thêm UI external.

### Tóm tắt lịch sử trước khi bổ sung

Revision 1 đã triển khai reader bounded qua FileService/overlay, MCP stdio và validation cục bộ; full-suite là bằng chứng lịch sử, có một graph test ignored. Revision 2 đã bổ sung guide, chỉnh thông tin tools, xác minh 3 mẫu MCP thực tế, 33 integration tests và unit test chạy lại với incremental tắt (lần đầu rustc SIGBUS). Các phần còn ngoài phạm vi: Remote CI, byte-offset input, HTTP/global exposure và renderer tích hợp vào Codex/Claude. Không gộp số liệu cũ thành lần chạy mới; giữ nguyên các section trên.

### Công việc Revision 3

- Đọc `docs/read-file/revision-3.md`, đối chiếu guide/report. Dùng MCP `code_search → code_read` xác minh `examples/tool_preview.rs::main` và phím/demo/non-TTY thực tế.
- Cập nhật [guide.md](guide.md): kiểm tra status/doctor trước khi cài project-local, request ngắn dòng 1–15 (4096 byte, không numbered content), cách đọc tiếp theo `next_line`, đối chiếu `source`/`sha256` để tránh ghép hai revision khác nhau.
- Giải thích range nhỏ giảm payload thật, không bật nút mở/thu gọn trong Codex. Reconnect hoặc cài lại MCP không tự tích hợp renderer vào UI client.
- Bổ sung lệnh `cargo run --example tool_preview`, các phím trong TTY, hành vi non-TTY, và liên kết Phase 5. Demo dùng fixture giả lập; không gọi `file_read`, không đọc file thật hoặc đổi MCP payload.
- Chỉ sửa guide và bổ sung report qua MCP edit workspace/FileService; không thay đổi Rust, cấu hình client hoặc worker của project khác.

### Bằng chứng mới

| Kiểm tra | Kết quả lần này |
| --- | --- |
| `forgerust mcp client status --client codex --json` tại root ForgeRust | Exit 0; project 10, `.codex/config.toml`, `project_local`, `enabled` |
| `forgerust mcp client doctor --client codex` tại root ForgeRust | Exit 0; Codex `enabled` |
| MCP stdio installed CLI, project 10, `file_read` dòng 1–15, max 4096, không numbered content | PASS; `disk`, 774 byte, `next_line=16`, byte-offset null |
| Cùng phiên, đọc dòng 16–30 với cùng giới hạn | PASS; `disk`, 456 byte, `next_line=31`, byte-offset null |
| Đối chiếu hai excerpt | PASS; source/checksum giống nhau; byte UTF-8 khớp `bytes_returned`, numbered content null, không vượt 4096; process exit 0, không tool/JSON-RPC error |
| `cargo run --example tool_preview` trong non-TTY | Exit 0; đúng preview fixture 3 dòng và thông báo còn 125 dòng, sau đó thoát; có warning Rust sẵn có |

Smoke đọc source thực hiện bằng `/home/tienlavan/.local/bin/forgerust mcp-server --project-id 10` sau initialize/initialized; path `src/modules/tools/file_read.rs`. Không dùng các response này để claim index/publication evidence. Status/doctor được chạy cho project 10, không claim đã kiểm tra cấu hình webshop/2343 trong lượt này.

### Giới hạn nghiệm thu

- Hoàn tất hướng dẫn và command/stdio smoke của Revision 3. Không thay đổi runtime nên không cần cài lại binary.
- Không chạy lại targeted/full all-target test, check/clippy hoặc Remote CI trong lượt tài liệu này. Bằng chứng các revision trước vẫn là lịch sử.
- Không kiểm tra tương tác phím trong TTY mới và không claim nghiệm thu UI Codex/Claude hoặc live `file_read → renderer` adapter. Source demo đã được đối chiếu, command non-TTY đã chạy thật.
- Không commit/push Git; không thay đổi trạng thái activate/deactivate worker.

## Revision 4 — Kiểm tra và sử dụng trong Codex (2026-12-11)

Trạng thái: **COMPLETED cho phạm vi hướng dẫn Revision 4**. Tài liệu yêu cầu dùng runtime hiện có, không bổ sung API/quyền, không chạy lại các kiểm tra hay nghiệm thu thêm UI/Remote CI; không có thay đổi Rust trong lượt này.

### Tóm tắt báo cáo trước khi bổ sung

Revision 1 triển khai bounded reader qua FileService/overlay và MCP stdio, ghi nhận validation local/full-suite lịch sử cùng một test graph ignored. Revision 2 bổ sung guide, xác minh ba mẫu gọi thật và các suite liên quan; lần compile unit đầu gặp SIGBUS, chạy lại incremental tắt đã pass. Revision 3 hướng dẫn đọc ngắn, đối chiếu snapshot và demo terminal, có status/doctor cùng MCP smoke trên ForgeRust project 10 và demo non-TTY. Chưa xác minh webshop, external UI hoặc Remote CI; giữ nguyên lịch sử và không chuyển các kết quả đó thành bằng chứng mới.

### Thay đổi tài liệu

- Đọc `docs/read-file/revision-4.md`, đối chiếu guide và report hiện tại.
- Cập nhật [guide.md](guide.md): chạy status/doctor tại root của chính project cần đọc, đối chiếu project ID/project-local/enabled; không suy diễn cấu hình webshop từ project 10.
- Phân biệt `enabled` (cấu hình) với một lần `file_read` thành công (tool runtime). Hướng dẫn mở lại client tại cùng root và kiểm tra danh sách MCP sau khi cài/đổi binary.
- Cập nhật mẫu yêu cầu Codex: path thật, dòng 1–15, max 4096 byte, không numbered content; trả `source`, `bytes_returned`, `next_line` để kiểm tra.
- Giữ nguyên hướng dẫn same-session overlay, continuation/checksum, source limit, lỗi và khác biệt renderer client/demo đã có từ Revision 2–3.
- Thêm phần phạm vi bằng chứng: smoke trước chỉ thuộc project 10; demo fixture không chứng minh UI Codex/Claude hoặc live file_read renderer.
- Mọi sửa guide/report qua ForgeRust MCP edit workspace/FileService; không chỉnh file runtime, cấu hình client, database nghiệp vụ hoặc trạng thái worker.

### Kiểm chứng và nghiệm thu

- Đã đối chiếu nội dung hướng dẫn với Revision 4 và bằng chứng lịch sử trong report, giữ nguyên contract cùng giới hạn đã công bố.
- Không chạy lại status/doctor, MCP smoke, demo, test suite, check/clippy hoặc full all-target trong lượt tài liệu này, đúng phạm vi Revision 4. Không có số test PASS mới.
- Không claim đã gọi tool từ Codex project webshop/2343; không có nghiệm thu TTY/UI external hay Remote CI mới.
- Hoàn tất phần tài liệu được yêu cầu; không cần build/cài lại CLI vì runtime không đổi. Không commit/push Git.



