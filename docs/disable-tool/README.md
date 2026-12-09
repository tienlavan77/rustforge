# Disable Built-in Tool Search trong Codex CLI

## Mục tiêu

Tắt **Built-in Tool Search của Codex CLI** nhưng vẫn mở các MCP tools cần thiết của ForgeRust, đặc biệt:

```text
code_search
code_read
```

Không nhầm hai cơ chế sau:

```text
Built-in Tool Search
  -> cơ chế để Codex tự tìm và nạp schema của tools

MCP code_search
  -> tool tìm code của ForgeRust
```

## Khuyến nghị

Có thể tắt Built-in Tool Search nếu muốn Codex CLI có behavior deterministic hơn, nhưng không nên tắt MCP server ForgeRust hoặc các tool code-navigation cần thiết.

Cấu hình mong muốn về mặt behavior:

```text
Built-in Tool Search: disabled
ForgeRust MCP server: enabled
code_search: enabled/exposed trực tiếp
code_read: enabled/exposed trực tiếp
```

Nên bật cả `code_search` và `code_read`. `code_search` chỉ cung cấp location/evidence như:

```text
path
start_line
end_line
sha256
```

`code_read` mới đọc source excerpt bounded và kiểm tra line range/checksum theo workflow của ForgeRust.

## Workflow bắt buộc của ForgeRust

```text
code_search -> code_read -> understand/change
             -> code_search -> code_read -> validate
```

Không nên chỉ bật `code_search` rồi tắt `code_read`, vì agent sẽ thiếu bước đọc source thực tế sau khi tìm được vị trí.

## Kiểm tra trước khi thay đổi cấu hình

Xác minh trong Codex CLI hiện tại:

```text
1. ForgeRust MCP server đã được đăng ký chưa?
2. code_search có được expose trực tiếp không?
3. code_read có được expose trực tiếp không?
4. Tool allowlist/denylist có chặn hai tool này không?
5. Tool schema có sẵn khi Codex khởi động không?
```

Nếu Codex CLI chỉ hỗ trợ allow/disable theo MCP server, hãy bật ForgeRust MCP server và chỉ disable các server không cần thiết. Nếu CLI hỗ trợ tool-level allowlist, chỉ allowlist các tool cần dùng, tối thiểu:

```text
code_search
code_read
```

## Cảnh báo về deferred tools

Nếu `code_search` hoặc `code_read` chỉ được cung cấp thông qua deferred discovery, việc tắt Built-in Tool Search có thể khiến Codex không tự thấy hoặc không nạp schema của chúng.

Trong trường hợp đó, cần expose trực tiếp hai tool trong MCP configuration hoặc dùng allowlist tương ứng. Không nên đoán tên key cấu hình cụ thể khi chưa biết version và schema của Codex CLI.

## Phân biệt với code search của ForgeRust

Tắt Built-in Tool Search không đồng nghĩa với tắt MCP `code_search`.

Với ForgeRust, `code_search` vẫn là công cụ navigation chính và phải được dùng xuyên suốt task. Kết quả search là candidate/evidence, không phải source content. Sau mỗi kết quả liên quan phải gọi `code_read` với `path`, `start_line`, `end_line` và `sha256` tương ứng.

## Kết luận

Lựa chọn khuyến nghị:

```text
Tắt Built-in Tool Search: có thể, nếu cần deterministic behavior
Giữ ForgeRust MCP server: bắt buộc
Expose code_search: bắt buộc
Expose code_read: nên bật cùng code_search
Disable các MCP server/tool không liên quan: nên làm
```

Không disable toàn bộ MCP server ForgeRust chỉ vì muốn tắt Built-in Tool Search. Hai cơ chế này có vai trò khác nhau.
