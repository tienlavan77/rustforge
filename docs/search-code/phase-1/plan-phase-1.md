# Phase 1 — Deterministic Human-Language Code Search

> Trạng thái: kế hoạch triển khai
>
> Phạm vi: Rust-first MVP, project-scoped, không dùng LLM hoặc embedding.
>
> Tổ chức code: `src/modules/tools`, không tạo cấu trúc `models/tools`.

## 1. Mục tiêu Phase 1

Phase 1 xây dựng phiên bản search đầu tiên cho phép người dùng nhập câu truy vấn tiếng Việt hoặc tiếng Anh và nhận về các file/symbol đã tồn tại trong Code Index của ForgeRust.

```text
Human query
  -> normalize deterministic
  -> search actual indexed rows
  -> rank explainably
  -> return current file/symbol evidence
```

Phase 1 chưa mở rộng graph relation. Graph expansion chỉ được đưa vào Phase 2 sau khi search projection và ranking cơ bản có test ground truth ổn định.

## 2. Kết quả bắt buộc

Phase 1 chỉ được coi là hoàn thành khi đáp ứng toàn bộ:

```text
- search trên dữ liệu đã index thật;
- giới hạn tuyệt đối theo project_id;
- hỗ trợ query tiếng Việt và tiếng Anh ở mức alias deterministic;
- trả file và symbol tồn tại trong database;
- ranking deterministic;
- trả matched_fields để giải thích kết quả;
- trả checksum và index_version;
- không trả stale result như current;
- CLI và HTTP nếu có đều dùng chung tool;
- không query trực tiếp từ CLI handler;
- không thêm LLM/embedding;
- có negative test chống cross-project leak.
```

## 3. Không nằm trong Phase 1

```text
- graph traversal callers/callees/imports;
- tự resolve quan hệ chưa có trong Code Graph;
- semantic search cho JavaScript, TypeScript, JSX, TSX, PHP hoặc CSS;
- FULLTEXT projection;
- vector database hoặc embedding;
- LLM query expansion;
- source-content search ngoài metadata đã index;
- tự đọc filesystem trong search tool;
- chỉnh sửa hoặc enqueue index job từ search;
- dùng search result để cấp quyền đọc/ghi source.
```

Các ngôn ngữ ngoài Rust chỉ được thêm vào khi có fixture production-path và database evidence tương ứng. Parser smoke test không đủ để đánh dấu semantic search đã hoàn tất.

## 4. Kiến trúc code

Tổ chức Phase 1:

```text
src/
├── modules/
│   ├── code_index/
│   │   ├── index_repository.rs
│   │   ├── model.rs
│   │   └── ...
│   └── tools/
│       ├── mod.rs
│       └── code_search.rs
```

### 4.1. `src/modules/tools/mod.rs`

Khai báo tool:

```rust
pub mod code_search;
```

Nếu `src/modules/mod.rs` chưa export `tools`, thêm:

```rust
pub mod tools;
```

### 4.2. `src/modules/tools/code_search.rs`

Đây là entry point dùng chung cho CLI và HTTP adapter. Tool chịu trách nhiệm:

```text
- nhận SearchRequest;
- validate request;
- normalize query;
- gọi repository;
- rank các row đã index;
- kiểm tra current/stale evidence;
- trả SearchResponse.
```

Tool không được:

```text
- tự viết SQL inline;
- tự scan source folder;
- tự suy luận symbol relation;
- tự tạo path không có trong index;
- enqueue hoặc mutate code index.
```

### 4.3. Repository

Ban đầu có thể mở rộng `src/modules/code_index/index_repository.rs`. Nếu SQL search làm file quá lớn, tách:

```text
src/modules/code_index/search_repository.rs
```

Repository là nơi duy nhất chứa SQL search. Mọi query phải bind `project_id` ở điều kiện bắt buộc.

## 5. Contract Phase 1

### 5.1. Request

```rust
pub struct SearchRequest {
    pub project_id: u64,
    pub query: String,
    pub language: Option<String>,
    pub path_prefix: Option<String>,
    pub kind: Option<String>,
    pub limit: u32,
}
```

Validation:

```text
project_id > 0
query sau trim không rỗng
limit mặc định 10
limit tối đa 50
language nếu có phải là giá trị không rỗng
path_prefix phải là relative path
path_prefix không được chứa ..
kind nếu có không được rỗng
```

Phase 1 chưa có `include_related`, vì graph expansion thuộc Phase 2.

### 5.2. Response

```rust
pub struct SearchResponse {
    pub project_id: u64,
    pub query: String,
    pub terms: Vec<String>,
    pub index_version: Option<u64>,
    pub results: Vec<SearchResult>,
}
```

```rust
pub struct SearchResult {
    pub path: String,
    pub symbol_key: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub language: Option<String>,
    pub score: i64,
    pub matched_fields: Vec<MatchedField>,
    pub sha256: String,
    pub index_version: u64,
    pub status: SearchResultStatus,
}
```

```rust
pub enum MatchedField {
    Path,
    Language,
    FileSummary,
    SymbolKey,
    SymbolName,
    SymbolKind,
    SymbolSummary,
    Signature,
}
```

```rust
pub enum SearchResultStatus {
    Current,
    Stale,
    Unsupported,
}
```

Serialization phải dùng giá trị lowercase ổn định trong JSON:

```text
"path"
"symbol_key"
"current"
```

## 6. Dữ liệu được phép tìm kiếm

Phase 1 chỉ sử dụng các cột đã có trong Code Index thật của ForgeRust.

### File fields

```text
code_index_files.project_id
code_index_files.path
code_index_files.language
code_index_files.summary
code_index_files.sha256
code_index_files.index_version
```

### Symbol fields

```text
code_index_symbols.project_id
code_index_symbols.file_id
code_index_symbols.symbol_key
code_index_symbols.name
code_index_symbols.kind
code_index_symbols.summary
code_index_symbols.signature
code_index_symbols.content_sha256
```

Không được coi SQL table name, route name hoặc quan hệ suy ra từ source là symbol/edge nếu chúng không có row tương ứng trong Code Index hoặc Code Graph.

## 7. Query normalization

Implement deterministic normalizer trong `src/modules/tools/code_search.rs` hoặc một module private cùng file.

Các bước:

```text
1. trim;
2. lowercase Unicode;
3. normalize các khoảng trắng liên tiếp;
4. tách token;
5. giữ token kỹ thuật có `::`, `_`, `-`, `/`;
6. bỏ stop words thông dụng;
7. mở rộng alias Việt/Anh;
8. loại token trùng;
9. giữ thứ tự ổn định.
```

Alias Phase 1:

```text
đăng ký       -> register, registration, signup
đăng nhập     -> login, signin, authenticate
người dùng    -> user, account
mật khẩu      -> password, hash_password, verify_password
vai trò       -> role
quyền         -> permission, authorization
index         -> index, indexing
file          -> file, source
hàm           -> function, method
```

Yêu cầu test:

```text
"đăng ký user" có register và user
"AuthService::register" giữ được symbol token
"  LOGIN   USER  " normalize ổn định
token alias không tạo duplicate
```

Không gọi LLM, network service hoặc filesystem trong normalizer.

## 8. Search query và project scope

Repository phải thực hiện search theo `project_id` trước khi áp dụng các điều kiện khác:

```sql
WHERE project_id = ?
```

Không được nhận `project_id` từ query text. Project ID chỉ đến từ request đã được CLI/API adapter xác định.

Các filter:

```text
language = language filter
path_prefix = path LIKE '{prefix}%'
kind = symbol kind filter
```

Path filter phải bảo đảm:

```text
src/auth không match src/authorize nếu semantics yêu cầu directory prefix
```

Có thể dùng prefix chuẩn hóa thành `src/auth/` khi input là directory.

## 9. Ranking Phase 1

Ranking phải chạy cùng một input nhiều lần cho cùng một thứ tự.

Điểm ban đầu:

```text
exact symbol_key       +100
exact symbol name       +80
symbol name token       +50
symbol summary token    +35
signature token         +30
file path token         +25
file summary token      +20
language filter match   +10
```

Chỉ cộng điểm khi field thật sự chứa token hoặc exact match. Mỗi result phải ghi các field đã match vào `matched_fields`.

Tie-breaker bắt buộc:

```text
1. score giảm dần;
2. path tăng dần;
3. symbol_key tăng dần, null đứng trước hoặc sau theo quy ước cố định.
```

Không dùng thời gian, database row order không xác định hoặc random tie-breaker.

## 10. Current/stale evidence

Kết quả được coi là `current` khi metadata file và symbol thuộc cùng revision index hợp lệ theo repository hiện tại.

Nếu repository phát hiện checksum/index version không còn khớp với bản ghi file hiện hành:

```text
status = stale
```

Mặc định Phase 1 không trả stale result trong `results`. Nếu cần debug, có thể bổ sung option sau, nhưng không được làm stale trông giống current.

`sha256` và `index_version` phải lấy từ row index thật, không tính lại hoặc tự đặt giá trị giả trong search tool.

Nếu chưa có một cột/global publication version đủ rõ để chứng minh current, response phải dùng `index_version` của row và tài liệu phải đánh dấu validation còn giới hạn; không được tuyên bố mạnh hơn evidence hiện có.

## 11. CLI adapter

Thêm command dưới project command hiện tại:

```bash
forgerust project search \
  --project-id <id> \
  --query "tìm code xử lý đăng ký user" \
  --limit 10
```

Options Phase 1:

```text
--project-id <id>
--query <text>
--language <language>
--path <relative-prefix>
--kind <symbol-kind>
--limit <n>
--json
```

Flow:

```text
CLI parse
  -> SearchRequest
  -> CodeSearchTool
  -> SearchResponse
  -> text hoặc JSON formatter
```

CLI không chứa SQL, alias dictionary hoặc ranking formula.

Text output tối thiểu:

```text
Query: tìm code xử lý đăng ký user
Project: 10
Terms: register, registration, signup, user

1. src/modules/auth/service.rs
   Symbol: src/modules/auth/service.rs::AuthService::register
   Kind: method
   Score: 180
   Matched: symbol_name, symbol_summary, path
   SHA-256: sha256:...
   Index version: 3
   Status: current
```

## 12. HTTP adapter Phase 1

HTTP endpoint có thể triển khai sau CLI nhưng phải dùng cùng `CodeSearchTool`:

```http
GET /api/projects/{project_id}/search?q=...
```

Phase 1 HTTP yêu cầu:

```text
- authentication hiện có;
- project_id lấy từ route;
- không cho query override project scope;
- limit tối đa 50;
- JSON contract giống CLI --json;
- không trả source bytes;
- không mutate index.
```

Nếu chưa có route/auth contract đủ ổn định, HTTP được đánh dấu deferred; CLI và service vẫn phải hoàn thành trước.

## 13. Test plan

### 13.1. Unit tests

Đặt test gần tool hoặc trong module test hiện có:

```text
normalizes_vietnamese_query
normalizes_english_query
preserves_qualified_rust_symbol
expands_aliases_without_duplicates
rejects_empty_query
rejects_zero_project_id
clamps_or_rejects_limit_above_max
rejects_parent_path
ranking_is_deterministic
ranking_returns_matched_fields
```

### 13.2. Repository tests

Dùng database fixture thật của project:

```text
search_is_project_scoped
search_filters_language
search_filters_path_prefix
search_filters_kind
search_reads_indexed_checksum
search_reads_index_version
search_does_not_return_unindexed_path
```

### 13.3. Integration fixture Rust

Fixture phải đi qua production indexing path, không chỉ instantiate model thủ công:

```text
source fixture
  -> parser registry
  -> index repository
  -> code_index_files
  -> code_index_symbols
  -> CodeSearchTool
  -> assertion
```

Case tối thiểu:

```text
query: "đăng ký user"
expected: AuthService::register hoặc file chứa symbol này nằm top result
expected file: src/modules/auth/service.rs
expected language: rust
expected checksum: bằng row index thật
expected status: current
```

Case ambiguity:

```text
query có register
nhiều symbol register được trả theo score/path deterministic
không tự tuyên bố các symbol là cùng một relation
```

Case cross-project:

```text
cùng symbol/path ở project A và B
search project A
không được trả row của project B
```

Case stale:

```text
thay đổi source hoặc index revision theo fixture
stale row không được đánh dấu current
```

## 14. Acceptance criteria

### PASS

```text
1. `project search` nhận query tiếng Việt/Anh.
2. Search lấy dữ liệu từ Code Index thật.
3. Project scope được áp dụng trong mọi query.
4. Result path tồn tại trong code_index_files.
5. Symbol result tồn tại trong code_index_symbols hoặc symbol_key là None.
6. Score và thứ tự deterministic.
7. matched_fields giải thích score.
8. checksum/index_version có trong response.
9. stale không bị trả như current.
10. Không có graph relation nào được suy luận trong Phase 1.
11. Test cross-project pass.
12. Không thêm LLM/embedding dependency.
```

### BLOCKED

```text
- query không có project scope;
- trả path không có trong index;
- lấy source trực tiếp ngoài FileService/index contract;
- resolve quan hệ bằng tên giống nhau;
- ambiguous được trả như exact relation;
- checksum/index_version giả hoặc bị bỏ qua;
- ranking không ổn định;
- search làm enqueue/rebuild/mutate index.
```

## 15. Thứ tự commit triển khai

```text
1. feat: add code search models in modules tools
2. feat: add deterministic query normalization
3. feat: add project-scoped indexed search repository
4. feat: add explainable result ranking
5. test: add Rust code search integration fixture
6. feat: add project search CLI
7. test: verify checksum version and stale handling
8. feat: add authenticated project search endpoint (optional Phase 1)
```

Không commit graph expansion trong Phase 1. Graph expansion bắt đầu ở Phase 2 sau khi các acceptance criteria trên đã PASS.

## 16. Phase 1 handoff sang Phase 2

Phase 2 chỉ bắt đầu khi có evidence:

```text
- Rust search fixture PASS;
- CLI output đã kiểm tra trên project thật;
- cross-project isolation PASS;
- stale behavior đã test;
- actual graph edge schema đã được đọc và xác minh;
- relation status đã được xác định từ database row thật.
```

Phase 2 mới xem xét:

```text
resolved imports/dependencies
resolved callers/callees
resolved tests
ambiguous/unresolved debug output
related-file ranking
```

Mọi relation Phase 2 vẫn phải dựa trên Code Graph thật của ForgeRust, không dựa trên suy đoán từ tên file hoặc tên symbol.
