# Mô tả Edit Section Cache

> Trạng thái: thiết kế, chưa triển khai production code.
> Phạm vi: vùng chỉnh sửa tạm thời cho agent theo từng project ForgeRust.

## 1. Tách hai loại cache

ForgeRust cần phân biệt rõ hai lớp:

```text
ForgeRust process/service
├── CodeCache dùng chung cho dịch vụ
│   └── cache đọc source/index hiện tại
│
└── EditCache / EditWorkspace
    └── tách riêng theo từng project
        └── các edit session của agent
```

### 1.1. CodeCache dùng chung

`CodeCache` là hạ tầng đọc source dùng chung trong process ForgeRust:

```text
CodeCache
  -> dùng cho code_read
  -> tối ưu đọc source
  -> giữ full file + fingerprint + checksum
  -> LRU/TTL/capacity
```

Dùng chung không có nghĩa là trộn dữ liệu giữa các project. Cache key bắt buộc giữ project scope:

```rust
(project_id, normalized_relative_path)
```

Ví dụ:

```text
(project_10, "src/lib.rs")
(project_11, "src/lib.rs")
```

là hai entry riêng biệt. Có thể đặt một `Arc<CodeCache>` ở cấp service/process để nhiều session dùng chung, nhưng quyền truy cập vẫn lấy từ trusted `Session.project_id`.

### 1.2. EditCache / EditWorkspace theo project

Vùng chỉnh sửa phải tách khỏi `CodeCache` và có namespace riêng theo project. Để hỗ trợ nhiều agent hoặc nhiều phiên trong cùng project, key nên gồm cả workspace/session:

```rust
EditCacheKey {
    project_id: u64,
    workspace_id: WorkspaceId,
    normalized_relative_path: String,
}
```

Mô hình lưu trữ:

```text
EditCache[project_id]
  -> workspace/session A
  -> workspace/session B
  -> staged files
```

Nếu sản phẩm chỉ cho phép một workspace duy nhất trên mỗi project, có thể dùng `(project_id, normalized_relative_path)`. Tuy nhiên mô hình có `workspace_id` an toàn hơn vì ngăn các agent nhìn thấy hoặc ghi đè edit của nhau.

## 2. Quan hệ giữa CodeCache và EditCache

Khi `code_read` đọc một file, thứ tự ưu tiên là:

```text
EditCache overlay > CodeCache > FileService
```

Flow:

```text
code_read(project P, path X)
  1. tìm EditCache[P][workspace][X]
  2. nếu có staged content -> trả staged content
  3. nếu không có -> đọc CodeCache[(P, X)]
  4. nếu CodeCache miss -> đọc qua FileService
```

Response nên phân biệt nguồn dữ liệu:

```json
{
  "project_id": 10,
  "path": "src/lib.rs",
  "content": "...",
  "sha256": "sha256:...",
  "source": "edit_overlay",
  "dirty": true
}
```

Hoặc với source đã commit:

```json
{
  "source": "file_service_cache",
  "dirty": false
}
```

Nội dung staged không được coi là đã commit hoặc đã index.

## 3. Edit lifecycle

### 3.1. Bắt đầu workspace

Agent yêu cầu tạo edit workspace. `project_id` phải lấy từ trusted MCP session, không lấy từ tool arguments để cấp quyền.

```text
begin_edit_session
  -> tạo workspace/session theo project context
  -> state = active
```

### 3.2. Ghi staged content

Tool chỉnh sửa chỉ ghi vào `EditCache`/`EditWorkspace`, không ghi file thật:

```text
agent -> workspace_write/code_edit
       -> validate project scope và relative path
       -> kiểm tra base checksum nếu được cung cấp
       -> lưu staged content
       -> disk chưa thay đổi
```

Sau đó `code_read` trong cùng workspace phải thấy nội dung staged.

Staged file nên giữ tối thiểu:

```rust
StagedFile {
    base_sha256: String,
    staged_sha256: String,
    content: bytes/string,
    normalized_relative_path: String,
}
```

`base_sha256` là checksum của file khi bắt đầu sửa; `staged_sha256` là checksum của nội dung overlay.

### 3.3. Commit

Khi agent kết thúc và yêu cầu commit:

```text
EditCache[project][workspace]
  -> kiểm tra checksum hiện tại trên disk == base_sha256
  -> nếu lệch: conflict, không ghi đè
  -> nếu khớp: FileService ghi atomic xuống disk
  -> đóng/xóa workspace
  -> invalidate CodeCache của project/path
  -> enqueue worker index
```

`FileService` vẫn là boundary duy nhất để ghi file thật. Không commit bằng direct filesystem access ngoài `FileService`.

### 3.4. Discard

```text
edit_session_discard
  -> xóa staged overlay
  -> disk không thay đổi
  -> không enqueue worker
  -> không thay đổi code index
```

Nếu agent kết thúc bất thường, workspace cần TTL/cleanup và phải được đánh dấu chưa commit; không tự động ghi xuống disk.

## 4. Worker và code index

Worker chỉ xử lý file sau khi commit thành công:

```text
Agent write
  -> EditCache/project workspace
  -> disk chưa đổi
  -> chưa enqueue worker

Agent commit
  -> FileService ghi disk
  -> CodeCache invalidate
  -> enqueue index job

Worker
  -> FileService đọc revision mới
  -> tính checksum
  -> cập nhật code_index_files
  -> code_search thấy revision mới
```

`code_search` trước commit chỉ thấy snapshot database/index đã commit. Không được để `code_search` hiện tại đọc nhầm nội dung staged.

Nếu cần tìm nội dung chưa commit, phải có API/search riêng cho overlay, ví dụ `edit_search`; không thay đổi semantics của `code_search` để trộn staged và committed data.

## 5. Checksum và freshness

Checksum có ba vai trò khác nhau:

```text
FileService current checksum
  = checksum của bytes hiện tại trên disk

CodeCache checksum
  = checksum entry đọc/cache với freshness fingerprint

Code index checksum
  = snapshot checksum do worker lấy từ FileService và persist

EditWorkspace
  = base_sha256 của disk + staged_sha256 của overlay
```

Khi commit, phải kiểm tra optimistic concurrency:

```text
current_disk_sha256 == base_sha256
```

Nếu không khớp, trả conflict và không ghi đè thay đổi bên ngoài.

## 6. Project isolation và security invariants

Bắt buộc giữ:

```text
project_id lấy từ trusted Session
arguments.project_id không được dùng làm authorization
CodeCache key = (project_id, normalized_relative_path)
EditCache key gồm project_id + workspace_id + normalized_relative_path
FileService là boundary đọc/ghi disk
path traversal và absolute path bị từ chối
staged content không được coi là indexed/current
worker chỉ chạy sau commit disk
```

Workspace của project này không được đọc hoặc ghi staged content của project khác. Workspace/session của agent này cũng không mặc nhiên được nhìn thấy edit của agent khác.

## 7. Kiến trúc tổng thể

```text
ForgeRustService
├── shared CodeCache
│   └── key = (project_id, relative_path)
│
├── ProjectEditStore
│   └── project_id
│       └── workspace_id/session_id
│           └── relative_path -> StagedFile
│
└── Worker/index pipeline
    └── chỉ nhận file sau commit disk
```

Các boundary chính:

```text
CodeCache       = cache đọc chung của ForgeRust
EditCache       = overlay chỉnh sửa riêng theo project/workspace
FileService     = boundary đọc/ghi disk
Worker          = cập nhật index sau commit
code_search     = chỉ tìm snapshot đã commit/index
code_read       = ưu tiên staged overlay nếu workspace có file
```

## 8. Phases triển khai đề xuất

### Phase 0 — Contract và documentation

Chốt session lifecycle, staged content semantics, base/staged checksum, commit conflict, crash/restart behavior, size limit, TTL/cleanup và project authorization.

### Phase 1 — Read-only workspace model

Tạo `EditWorkspace`, `StagedFile`, `WorkspaceState` và test rằng staged read hoạt động nhưng disk không đổi.

### Phase 2 — Staged write

Thêm `workspace_write` hoặc `code_edit`. Test rằng write chỉ thay đổi overlay; `code_read` trong workspace thấy nội dung mới.

### Phase 3 — Commit/discard

Thêm commit atomic qua FileService, conflict detection và discard. Test không ghi đè khi base checksum đã thay đổi.

### Phase 4 — Cache/index integration

Sau commit, invalidate CodeCache, enqueue worker và xác nhận `code_index_files.sha256`/`code_search` cập nhật sau worker hoàn tất.

## 9. Definition of Done cho hướng EditCache

```text
1. CodeCache và EditCache là hai lớp độc lập.
2. EditCache được cô lập theo project và workspace/session.
3. Write/edit trước commit không thay đổi disk.
4. Read trong cùng workspace thấy staged content.
5. Commit kiểm tra base checksum và không ghi đè conflict.
6. Commit dùng FileService để ghi disk.
7. Sau commit CodeCache được invalidate và worker được enqueue.
8. code_search không thấy staged content trước commit.
9. Discard/TTL cleanup không thay đổi disk.
10. Không dùng caller project_id để cấp quyền.
```
