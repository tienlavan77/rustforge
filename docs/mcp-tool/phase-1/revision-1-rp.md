# ForgeRust MCP Tool — Phase 1 Report (Revision 1)

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PASS local; remote exact-SHA CI: NOT RUN

## Phạm vi đã triển khai / Implemented scope

- Thêm MCP JSON-RPC server chạy qua stdio trong `src/modules/mcp/server.rs`.
- Thêm CLI `forgerust mcp-server` với `--project-root` và `--project-id`; hai option loại trừ lẫn nhau.
- Resolve project từ ID hoặc root hiện tại; session được bind bằng `McpSessionContext` bất biến. Khi không truyền context, server thử resolve project hiện tại và cho phép global-only session nếu thư mục hiện tại chưa đăng ký.
- Hỗ trợ `initialize`, `initialized`, `ping`, `tools/list` và `tools/call`.
- Static tools Phase 1:
  - `skills_discover`
  - `skills_load`
  - `skills_discover_and_load`
- MCP adapter dùng lại shared skill search/load và agent workflow hiện có; không tạo SQL, ranking hoặc source-loader riêng.
- Skill project được load qua `FileService`; skill global dùng global source loader và canonical confinement.
- Bổ sung guard để `skills_load` không thể đổi `project_id` của trusted session.
- Giữ checksum, revision, status, scope, content-size và reference-size guards của domain hiện tại.
- Bổ sung test protocol bootstrap, static tool list và project-context override.
- Làm ổn định test search bằng slug UUID để tránh dữ liệu fixture MariaDB dùng chung ảnh hưởng kết quả.

## Boundary và bảo mật / Boundary and security

MCP không nhận root tuyệt đối, loader, FileService handle hoặc quyền truy cập filesystem từ tool arguments. Project context được server tạo trước khi xử lý request. Session project A chỉ truy vấn global và project A; project B không được chọn qua `skills_load`. MCP không cung cấp arbitrary filesystem, shell, network fetch hay LLM/embedding tool.

Input và output được giới hạn theo shared domain: query tối đa 512 ký tự, search tối đa 50 kết quả, content tối đa 1 MiB, reference tối đa 64 mục và 512 KiB mỗi reference. Protocol response đi stdout; CLI diagnostics đi stderr.

## Error handling / Xử lý lỗi

JSON không hợp lệ trả JSON-RPC parse error; method/tool không tồn tại trả protocol error. Lỗi skill được trả dưới dạng MCP error ổn định, không đưa SQL credentials hoặc nội dung filesystem vào response. Checksum/revision/source failures không bị biến thành kết quả search rỗng.

## Validation evidence

Đã chạy thành công:

```text
cargo fmt
cargo check --all-targets
cargo test --lib modules::mcp::server::tests --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Các test trên đều PASS. Full suite ghi nhận 2 test `#[ignore]` có điều kiện môi trường riêng: migration graph cần `R6_ISOLATED_DATABASE_URL` và worker test relation hiện chưa có row production tương ứng. Cargo vẫn hiển thị một số warning không chặn build (`unused_mut`, `dead_code`, dependency `rpassword`). Remote exact-SHA CI là **NOT RUN**. Các test ignored được giữ nguyên, không xoá để làm xanh giả.

## Chưa làm trong Phase 1 / Deferred

- MCP HTTP/Streamable HTTP và Agent SDK client: deferred sang MCP Phase 3.
- Dynamic tool registry và `tools/list_changed`: deferred sang MCP Phase 2.
- Admin skill registry mutation: deferred sang Phase 2/4.
- Watcher/incremental ingest, membership authorization mới và automatic commit/push: deferred.
- No-context mode hiện chỉ fallback sang global-only khi current directory không resolve được project; CLI `--project-root` vẫn yêu cầu root đã đăng ký để bảo đảm exact-root validation.

## Kết luận / Conclusion

MCP Phase 1 đạt acceptance local cho stdio transport, trusted project context, static skill tools, scope isolation, loader binding, checksum/revision guards và bounded responses. Việc tích hợp HTTP/SDK và registry động tiếp tục theo các phase kế hoạch sau.
