# Mô hình Code Index và Code Graph

## 1. Mục đích

NodeForge duy trì một chỉ mục mã nguồn có cấu trúc để agent tìm đúng file, symbol, quan hệ phụ thuộc và test liên quan trước khi đọc hoặc chỉnh sửa code.

Mô hình này tách hai lớp:

- **Code index:** metadata của file và symbol, gồm path, ngôn ngữ, checksum, kích thước và vị trí dòng.
- **Code graph:** các quan hệ giữa file, symbol, import/export, lời gọi hàm, reference, dependency và test.

Code index không thay thế source file. Source vẫn được đọc qua FileService/Code Cache và phải đối chiếu bằng SHA-256 trước khi dùng làm bằng chứng.

Database index mặc định:

```text
.forge/runtime/nf/index.db
```

Schema được áp dụng bởi:

```text
backend/src/infrastructure/sqlite/index-migrations.js
```

## 2. Nguyên tắc dữ liệu

### 2.1. Path là định danh dự án

`files.path` là project-relative path và phải duy nhất trong một database index. Không lưu absolute path làm định danh graph.

### 2.2. Checksum là hàng rào revision

Mỗi file được index cùng `sha256`. Khi agent nhận metadata cũ, Node phải kiểm tra checksum hiện tại trước khi cho phép đọc symbol hoặc sửa file.

```text
metadata receipt
  ├─ path
  ├─ sha256
  ├─ symbol_map
  └─ code_graph

source read/edit
  └─ chỉ hợp lệ khi source SHA vẫn khớp
```

Candidate hoặc graph relation chỉ là gợi ý cho tới khi source receipt được xác nhận fresh.

### 2.3. Graph không chứa toàn bộ source

Các bảng graph lưu metadata và quan hệ, không phải bản sao đầy đủ của source. Việc đọc nội dung dùng FileService/Code Cache với giới hạn path, checksum và quyền role.

## 3. Các bảng cốt lõi

### 3.1. `files`

Lưu một record cho mỗi file được index:

```sql
CREATE TABLE files (
  file_id TEXT PRIMARY KEY,
  path TEXT NOT NULL UNIQUE,
  language TEXT,
  sha256 TEXT,
  size_bytes INTEGER,
  summary TEXT,
  indexed_at TEXT NOT NULL
);
```

Ví dụ:

```json
{
  "file_id": "file-owner-sdk-stream",
  "path": "backend/src/application/owner-sdk-stream.js",
  "language": "javascript",
  "sha256": "sha256:...",
  "size_bytes": 48321,
  "summary": "Coordinates owner SDK streaming and checkpoint persistence.",
  "indexed_at": "2026-11-29T05:10:05.000Z"
}
```

`summary` hỗ trợ retrieval nhanh và mô tả mục đích file, nhưng không thay thế checksum hoặc source bytes.

### 3.2. `symbols`

Lưu symbol thuộc một file:

```sql
CREATE TABLE symbols (
  symbol_id TEXT PRIMARY KEY,
  file_id TEXT NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  start_line INTEGER,
  end_line INTEGER,
  summary TEXT,
  FOREIGN KEY (file_id) REFERENCES files(file_id) ON DELETE CASCADE
);
```

Ví dụ:

```json
{
  "symbol_id": "symbol-create-owner-sdk-stream",
  "file_id": "file-owner-sdk-stream",
  "name": "createOwnerSdkStream",
  "kind": "function",
  "start_line": 22,
  "end_line": 291
}
```

`kind` có thể là function, class, method, export, constant hoặc loại symbol do parser hỗ trợ.

### 3.3. `imports_exports`

Biểu diễn import/export giữa file nguồn và file liên quan:

```sql
CREATE TABLE imports_exports (
  relation_id TEXT PRIMARY KEY,
  file_id TEXT NOT NULL,
  related_file_id TEXT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  is_broken INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY (file_id) REFERENCES files(file_id) ON DELETE CASCADE,
  FOREIGN KEY (related_file_id) REFERENCES files(file_id) ON DELETE SET NULL
);
```

Ví dụ:

```json
{
  "file": "backend/src/application/owner-sdk-stream.js",
  "related_file": "backend/src/application/owner-execution-checkpoint.js",
  "name": "executionDigest",
  "kind": "import",
  "is_broken": 0
}
```

`is_broken=1` cho biết relation đã được phát hiện nhưng target không còn resolve được hoặc không hợp lệ ở revision hiện tại.

### 3.4. `calls`

Biểu diễn caller symbol gọi target symbol:

```sql
CREATE TABLE calls (
  call_id TEXT PRIMARY KEY,
  source_file_id TEXT NOT NULL,
  target_symbol_id TEXT,
  caller_symbol_id TEXT,
  line INTEGER,
  FOREIGN KEY (source_file_id) REFERENCES files(file_id) ON DELETE CASCADE,
  FOREIGN KEY (target_symbol_id) REFERENCES symbols(symbol_id) ON DELETE SET NULL,
  FOREIGN KEY (caller_symbol_id) REFERENCES symbols(symbol_id) ON DELETE SET NULL
);
```

Ví dụ:

```json
{
  "source_file": "backend/src/application/owner-sdk-stream.js",
  "caller_symbol": "stream",
  "target_symbol": "ownerExecutionCheckpoint.start",
  "line": 94
}
```

Target hoặc caller có thể null khi parser chỉ xác định được một phía.

### 3.5. `references`

Lưu reference từ file/symbol tới symbol khác:

```sql
CREATE TABLE "references" (
  reference_id TEXT PRIMARY KEY,
  source_file_id TEXT NOT NULL,
  target_symbol_id TEXT,
  line INTEGER,
  FOREIGN KEY (source_file_id) REFERENCES files(file_id) ON DELETE CASCADE,
  FOREIGN KEY (target_symbol_id) REFERENCES symbols(symbol_id) ON DELETE SET NULL
);
```

Reference hỗ trợ truy vấn “symbol này được dùng ở đâu?” khác với `calls`, vốn mô tả quan hệ gọi thực thi.

### 3.6. `tests_map`

Liên kết test file với source file được kiểm tra:

```sql
CREATE TABLE tests_map (
  test_id TEXT PRIMARY KEY,
  test_file_id TEXT NOT NULL,
  source_file_id TEXT NOT NULL,
  test_name TEXT,
  FOREIGN KEY (test_file_id) REFERENCES files(file_id) ON DELETE CASCADE,
  FOREIGN KEY (source_file_id) REFERENCES files(file_id) ON DELETE CASCADE
);
```

Ví dụ:

```json
{
  "test_file": "backend/tests/unit/owner-execution-checkpoint.test.js",
  "source_file": "backend/src/application/owner-execution-checkpoint.js",
  "test_name": "checkpoints record tool boundaries and reconcile edited files"
}
```

### 3.7. `dependency_edges`

Biểu diễn dependency cấp file:

```sql
CREATE TABLE dependency_edges (
  source_file_id TEXT NOT NULL,
  target_file_id TEXT,
  kind TEXT NOT NULL,
  is_broken INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (source_file_id, target_file_id, kind),
  FOREIGN KEY (source_file_id) REFERENCES files(file_id) ON DELETE CASCADE,
  FOREIGN KEY (target_file_id) REFERENCES files(file_id) ON DELETE SET NULL
);
```

`kind` có thể mô tả import, require, test dependency hoặc quan hệ parser đã chuẩn hóa.

### 3.8. FTS và embedding

Index có thêm các lớp phục vụ retrieval:

- `file_content_fts`: tìm kiếm nội dung file bằng FTS5.
- `symbol_content_fts`: tìm kiếm nội dung và metadata symbol.
- `symbol_embeddings`: vector embedding của symbol, gắn với `content_checksum`.
- `embedding_jobs`: hàng đợi tạo/cập nhật embedding.
- `index_metadata`: version của chỉ mục.

Embedding phải bị coi là stale khi `content_checksum` không khớp source hiện tại.

## 4. Mô hình Code Graph

Code graph được hiểu là tập đỉnh và cạnh:

```text
File ──contains──> Symbol
File ──imports───> File
File ──exports───> Symbol/File
Symbol ──calls───> Symbol
File/Symbol ──references──> Symbol
Test ──covers───> File
File ──depends──> File
```

Ví dụ graph rút gọn:

```text
owner-sdk-stream.js
  ├─ contains: createOwnerSdkStream
  ├─ imports: owner-execution-checkpoint.js
  ├─ imports: owner-execution-tools.js
  ├─ calls: checkpointStore.start
  ├─ calls: checkpointStore.patch
  └─ calls: checkpointStore.markStopped

owner-execution-checkpoint.test.js
  └─ covers: owner-execution-checkpoint.js
```

Graph giúp agent:

- tìm caller trước khi sửa symbol;
- tìm file phụ thuộc khi thay đổi contract;
- tìm test liên quan;
- phát hiện import/dependency bị hỏng;
- chọn scope đọc nhỏ nhưng đủ bằng chứng;
- xây dựng candidate retrieval theo symbol thay vì tìm toàn repository.

## 5. Projection trả cho agent

Một projection hợp lệ có thể có dạng:

```json
{
  "path": "backend/src/application/owner-sdk-stream.js",
  "language": "javascript",
  "sha256": "sha256:...",
  "size_bytes": 48321,
  "summary": "Coordinates owner SDK streaming and checkpoint persistence.",
  "symbols": [
    {
      "name": "createOwnerSdkStream",
      "kind": "function",
      "start_line": 22,
      "end_line": 291,
      "summary": "Creates the owner SDK stream and records execution checkpoints."
    }
  ],
  "imports": [
    {
      "path": "backend/src/application/owner-execution-checkpoint.js",
      "name": "executionDigest",
      "kind": "import"
    }
  ],
  "calls": [
    {
      "caller": "stream",
      "target": "checkpointStore.start",
      "line": 94
    }
  ],
  "tests": [
    {
      "path": "backend/tests/unit/owner-execution-checkpoint.test.js",
      "name": "checkpoints record tool boundaries and reconcile edited files"
    }
  ]
}
```

Projection chỉ là dữ liệu dẫn đường. Trước khi đọc source hoặc sửa file, agent phải dùng source receipt có:

```text
path + sha256 + symbol_map + code_graph
```

## 6. Luồng lập chỉ mục

```text
Scan project files
  ↓
Parse language/source
  ↓
Upsert files
  ↓
Upsert symbols
  ↓
Resolve imports/exports
  ↓
Resolve calls/references
  ↓
Map tests/dependencies
  ↓
Update FTS
  ↓
Queue or refresh embeddings
  ↓
Publish index version
```

Khi file thay đổi:

1. Tính SHA-256 mới.
2. Nếu SHA không đổi, giữ metadata hiện tại.
3. Nếu SHA đổi, cập nhật file và xóa/cập nhật symbol graph phụ thuộc.
4. Cập nhật FTS.
5. Đánh dấu embedding cũ stale bằng checksum.
6. Tạo embedding job mới nếu pipeline embedding được bật.
7. Chỉ công bố revision khi transaction hoàn tất.

## 7. Quy tắc nhất quán và an toàn

- Mọi foreign key phải trỏ tới file/symbol cùng revision logic của index.
- Xóa file phải cascade symbol, relation, test map và embedding liên quan theo schema.
- Không dùng graph stale để cấp quyền sửa file.
- `is_broken` phải được giữ lại để retrieval biết relation lỗi thay vì tự suy diễn target.
- Không coi candidate path là authorization; quyền sửa vẫn do Node tool policy kiểm tra.
- Không ghi source secret hoặc provider prompt vào code index.
- Không dùng dirty toàn repository để suy ra file do agent thay đổi.
- `changed_paths` của execution phải lấy từ owner execution receipt, không lấy từ graph index.

## 8. Phân biệt Code Index, Code Graph và Receipt

| Thành phần | Mục đích | Dữ liệu chính |
|---|---|---|
| Code index | Tìm file/symbol và kiểm tra revision | path, language, SHA, size, lines |
| Code graph | Hiểu quan hệ code | imports, calls, references, dependencies, tests |
| Owner receipt | Chứng minh execution đã làm gì | tool calls, changed paths, checksums, commit SHA, mutation state |
| Handoff checkpoint | Điều phối phase/step | current step, next step, decision, receipt reference |

Code index nói:

```text
File này tồn tại và có symbol nào?
```

Code graph nói:

```text
File/symbol này liên quan tới file/symbol nào?
```

Owner receipt nói:

```text
Execution này thực sự đã sửa file nào và mutation đã hoàn tất chưa?
```

Handoff checkpoint nói:

```text
Forge nên điều phối role/step nào tiếp theo?
```

## 9. Kết luận

Code Index và Code Graph là lớp truy xuất có checksum, dùng để giảm phạm vi khám phá và tăng độ chính xác của agent. Chúng không phải nguồn sự thật cho mutation runtime.

Mô hình an toàn của NodeForge là:

```text
Code Index/Graph
  → tìm candidate và symbol evidence
  → xác nhận source SHA
  → agent đọc/sửa qua Node-owned tools
  → Owner receipt ghi changed_paths/checksum/tool outcome
  → Handoff checkpoint điều phối phase/step
```

Nhờ phân tách này, graph stale hoặc dirty pre-existing ngoài plan không thể làm sai receipt mutation, và receipt mutation không bị suy luận ngược từ toàn bộ Git status hoặc candidate index.
