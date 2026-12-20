# Code cleanup audit — Phase 0/1 report

Ngày: 2026-12-20

## Tóm tắt

Đã đối chiếu bốn DELETE CANDIDATE trong `docs/audits/code-cleanup-audit.md` trước khi sửa. Ba mục không phải dead code: `skills::parser::list_value` được `parse_skill()` gọi trực tiếp; `agent::supervised` được test production path gọi; CLI Status hiện chỉ là command surface chưa có dispatcher implementation rõ ràng nên chưa xóa. `tui::layout_transcript` là dead helper thật, không có caller; renderer và tests dùng `wrap_transcript_line` trực tiếp.

## Thay đổi

- Xóa riêng `layout_transcript` khỏi `src/cli/commands/chat_session/tui.rs`.
- Không xóa parser helper, agent wrapper, CLI Status, retry, auth, filesystem, lock, timeline, checkpoint, continuation hoặc MCP boundary.

## Validation

- `cargo fmt --all --check`: PASS.
- `cargo check --all-targets`: PASS.
- TUI targeted tests: 4 passed / 1 failed. Failure `final_rows_are_visible` đã tồn tại ở assertion layout (`composer_top + 4 < 12`) và không liên quan tới việc xóa helper không được gọi.

## Trạng thái

Phase 0 inventory hoàn tất. Cleanup patch đầu tiên an toàn về compile/reference, nhưng targeted TUI suite chưa sạch do failure nền hiện hữu. Chưa tiếp tục xóa mục khác cho đến khi có product decision cho CLI Status và có kế hoạch xử lý riêng failure layout; không chạy Remote CI ở bước này.

## Inventory follow-up

- `list_value` có caller production tại `parse_skill()` cho `languages`, `tasks` và `triggers`; giữ nguyên.
- `supervised` được gọi bởi `agent_stdio_protocol_matrix` và `agent_stream_before_completion_cancel_and_descendants`; giữ nguyên để bảo vệ transport/cancel contract.
- `Status` có enum/parser test và dispatcher trả thông báo chưa triển khai; chưa xóa vì đây là product surface cần quyết định remove/implement.
- `::retry` có help text, parser branch và runtime error rõ ràng; chưa xóa hoặc triển khai mù vì cần request persistence/idempotency contract.

Targeted evidence sau inventory:

```text
cargo test --lib cli::commands::agent::tests::agent_stdio_protocol_matrix -- --test-threads=1
1 passed / 0 failed
cargo check --all-targets: PASS
cargo fmt --all --check: PASS
```

Không còn DELETE CANDIDATE an toàn trong danh sách Phase 1 ngoài `layout_transcript` đã xử lý. Bước tiếp theo cần product decision cho `Status`/`::retry` hoặc chuyển sang các refactor Phase 3, không tiếp tục xóa source dựa trên caller count.

## Phase 3 review — provider transport deduplication

Đã đối chiếu `ChatTransport::round`, `OpenAiChat::send`, `AnthropicTransport::chat_text` và `chat_round`. Các hàm có cùng hình thức đọc response bounded, nhưng error contract khác nhau có chủ đích:

- OpenAI chat text/tool round map lỗi về `BadGateway`, `UpstreamHttp` hoặc `ContextBudgetExceeded`.
- Anthropic text/tool round phải giữ `UpstreamTransport`, `UpstreamPayloadLimit`, `UpstreamProtocol` và parse error riêng.
- Tool round còn có context-budget validation và response parser khác text-only.

Vì vậy chưa trích helper dùng chung: refactor lúc này dễ làm thay đổi error code, redaction hoặc zero-dispatch behavior. Kết luận: **PRESERVE** cho nhóm transport, không có cleanup an toàn trong patch hiện tại.

`cargo check --all-targets` vẫn PASS sau cleanup. Không thay đổi provider behavior và không chạy Remote CI ở bước này.

## Phase 4 review — search metadata snapshot

Đã refactor `search_repository::fetch_rows` để đọc index rows, index metadata và publication metadata trong cùng một read transaction. `code_search::search` dùng kết quả snapshot duy nhất, bỏ query `fetch_publication` lặp lại trong request path. Project binding vẫn được áp dụng ở cả ba query; output `index_version`, `graph_version`, `resolver_version` không đổi.

Validation targeted sẽ chạy riêng cho `search_code` và `search_api`, sau đó `cargo check --all-targets`.

## Parser selection review

`index_worker::index_job` trước đây gọi `ParserRegistry::supports()` rồi gọi `parse_scanned_file()`, khiến registry duyệt parser hai lần. Đã đổi worker để `parse()` là điểm chọn duy nhất; `UnsupportedLanguage` được map về skip reason hiện có, còn lỗi parser thật tiếp tục fail job. Không đổi parser registry, parser adapters hoặc unsupported-language semantics.

Targeted worker/search validation sẽ được chạy sau patch này.

## Failure impact review — current cleanup patches

Đã đối chiếu các failure full regression với các file cleanup/refactor hiện tại:

| Failure | Liên quan patch hiện tại | Kết luận |
|---|---:|---|
| `tui::final_rows_are_visible` | `tui.rs` có xóa helper không được gọi | Không ảnh hưởng; assertion layout vẫn fail độc lập ở `composer_top + 4 < 12` |
| `worker_watcher::live_worker_deletes_target_from_current_graph` | `index_worker.rs` đã đổi parser selection | Không còn tái hiện sau patch; chạy lại 9/9 PASS |
| `search_code` | `search_repository.rs`, `code_search.rs` | 16/16 PASS |
| `search_api` | metadata snapshot refactor | 5/5 PASS |
| `projects_api` graph 500 | không đi qua code search snapshot/parser worker | Không liên quan; vẫn fail độc lập |
| MCP catalog incomplete | không chạm MCP registry | Không liên quan |
| native acceptance/permission/preflight | không chạm native bridge | Không liên quan |
| auth/chat CLI refresh, PTY timeout | không chạm auth/session CLI trong cleanup patch | Không liên quan/environment-bound |
| daemon/edit workspace failures | không chạm các module này | Không liên quan |

Kết luận: các patch cleanup/refactor hiện tại không tạo ra failure mới trong boundary đã thay đổi. Worker timeout ban đầu đã không tái hiện sau parser-selection patch. TUI assertion, graph API 500 và các native/MCP/CLI failures vẫn là failure nền hoặc environment-specific cần xử lý riêng.
