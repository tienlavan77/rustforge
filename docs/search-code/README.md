# Kế hoạch Human-Language Code Search cho ForgeRust

> Trạng thái: kế hoạch MVP
>
> Mục tiêu: cho phép người dùng nhập truy vấn bằng ngôn ngữ tự nhiên và nhận về các file/symbol liên quan dựa trên Code Index và Code Graph thật của ForgeRust.
>
> Nguyên tắc: không dùng LLM trong core search; kết quả phải truy xuất từ index đã lưu, có project scope, checksum và index version.

## 1. Mục tiêu

Ví dụ truy vấn:

```text
find code handling user registration and default role assignment
```

hoặc:

```text
tìm code xử lý đăng ký user và gán role mặc định
```

Kết quả cần trả về:

```text
src/modules/auth/service.rs
  AuthService::register

src/modules/auth/handler.rs
  register

src/modules/auth/dto.rs
  RegisterRequest
  RegisterResponse
```

Mỗi kết quả phải nêu được:

```text
project_id
path
symbol_key nếu có
kind
score
matched_fields
sha256
index_version
resolution status của relation liên quan
```

Search chỉ trả candidate evidence. Không dùng kết quả search hoặc graph stale để cấp quyền đọc/ghi/sửa source.

## 2. Phạm vi MVP

MVP bao gồm:

```text
- tìm file theo path, language và summary;
- tìm symbol theo symbol_key, name, kind, summary và signature;
- chuẩn hóa query tiếng Việt/tiếng Anh ở mức deterministic;
- alias dictionary nhỏ cho các thuật ngữ phổ biến;
- weighted ranking có thể giải thích;
- lọc theo project_id, language, path và kind;
- mở rộng file liên quan qua graph đã resolve;
- loại edge stale/ambiguous/unresolved khỏi exact related mặc định;
- CLI search;
- JSON output;
- HTTP read API sau khi service ổn định;
- test project scope và checksum/version evidence.
```

MVP không bao gồm:

```text
- LLM query expansion;
- embedding bắt buộc;
- tự đọc source ngoài FileService;
- tự sinh file path không có trong Code Index;
- authorization mutation dựa trên search result;
- semantic graph hoàn chỉnh cho mọi ngôn ngữ.
```

## 3. Kiến trúc

```text
Human query
    |
    v
QueryNormalizer
    |
    +-- lowercase/whitespace normalization
    +-- Vietnamese/English aliases
    +-- filters/path/language/kind
    |
    v
SearchService
    |
    +-- SearchRepository
    |     +-- code_index_files
    |     +-- code_index_symbols
    |     +-- graph edge tables
    |
    +-- deterministic ranking
    +-- current index/version guard
    |
    v
GraphExpansionService
    |
    +-- resolved imports/dependencies
    +-- resolved callers/callees
    +-- resolved tests
    |
    v
SearchResult / RelatedFile
    |
    v
CLI or authenticated HTTP API
```

Đề xuất tổ chức theo `modules/tools`, không phải `models/tools`:

```text
src/modules/tools/
├── mod.rs
└── code_search.rs
```

`code_search.rs` là tool dùng chung cho CLI và HTTP API. Các contract search có thể đặt trong module tool này hoặc dùng lại model hiện có của `code_index`; không tạo một tầng `models` riêng chỉ cho search.

SQL vẫn thuộc repository của Code Index:

```text
src/modules/code_index/index_repository.rs
```

Nếu query search phát triển lớn, có thể tách:

```text
src/modules/code_index/search_repository.rs
```

Không đặt SQL, filesystem access hoặc ranking trực tiếp trong CLI handler, HTTP handler hay migration.

## 4. Contract dữ liệu

### 4.1. Search request

```rust
SearchRequest {
    project_id: u64,
    query: String,
    language: Option<String>,
    path_prefix: Option<String>,
    kind: Option<String>,
    limit: u32,
    include_related: bool,
    relation: Option<String>,
}
```

Invariant:

```text
project_id > 0
query không rỗng
limit bị giới hạn server-side
path_prefix là relative path
relation chỉ nhận giá trị được hỗ trợ
```

### 4.2. Search result

```json
{
  "project_id": 10,
  "query": "đăng ký tài khoản và gán role",
  "index_version": 3,
  "results": [
    {
      "path": "src/modules/auth/service.rs",
      "symbol_key": "src/modules/auth/service.rs::AuthService::register",
      "kind": "method",
      "language": "rust",
      "score": 184.5,
      "matched_fields": ["symbol", "summary", "path"],
      "sha256": "sha256:...",
      "status": "current",
      "related": []
    }
  ]
}
```

`status` của result phải phân biệt:

```text
current
stale
unsupported
```

Relation trong `related` phải giữ:

```text
relation
path
symbol_key nếu có
resolution_status
resolution_reason
confidence
source/target checksum nếu có
```

## 5. Query normalization

MVP không dùng LLM. Normalizer thực hiện:

```text
1. trim input;
2. lowercase Unicode;
3. normalize whitespace;
4. tách token và bỏ punctuation không cần thiết;
5. giữ token có ý nghĩa kỹ thuật như AuthService::register;
6. ánh xạ alias Việt/Anh deterministic;
7. nhận filter explicit từ CLI/API.
```

Alias ban đầu nên nhỏ và versioned:

```text
đăng ký        -> register, registration, signup, create user
đăng nhập      -> login, signin, authenticate
mật khẩu       -> password, hash_password, verify_password
gán quyền      -> assign role, role assignment, user_roles
người dùng     -> user, account
watcher        -> watcher, file watcher
index           -> index, indexing, code index
```

Không mở rộng alias vô hạn trong code. Nên đặt dictionary tại module riêng hoặc cấu hình versioned để test kết quả deterministic.

## 6. Search fields và ranking

### 6.1. Field ưu tiên

Tìm trên các field đã có trong index:

```text
code_index_files.path
code_index_files.language
code_index_files.summary
code_index_symbols.symbol_key
code_index_symbols.name
code_index_symbols.kind
code_index_symbols.summary
code_index_symbols.signature
```

Graph specifier/snapshot chỉ dùng bổ trợ, không thay source evidence:

```text
import_name
target_specifier
target_symbol_key_snapshot
```

### 6.2. Ranking MVP

Công thức ban đầu cần deterministic và giải thích được:

```text
score =
    exact_symbol_match       * 100
  + symbol_name_match        * 60
  + summary_match            * 40
  + signature_match          * 30
  + path_match               * 25
  + language_match           * 15
  + resolved_related_bonus   * 10
  - stale_penalty
  - broken_edge_penalty
```

Kết quả phải trả `matched_fields`, không chỉ trả score.

Không được dùng số điểm để biến edge ambiguous thành resolved.

### 6.3. SQL strategy

Phase MVP có thể dùng weighted `LIKE`/token predicates để triển khai nhanh. Sau khi đo query thực tế, cân nhắc MariaDB `FULLTEXT` projection:

```sql
code_index_search(
  id,
  project_id,
  file_id,
  symbol_id,
  path,
  language,
  kind,
  search_text,
  content_sha256,
  index_version
)
```

Nếu thêm projection, upsert/xóa phải cùng revision logic với file/symbol projection. Search row stale khi `content_sha256` không còn khớp file index hiện tại.

## 7. Graph expansion

Sau khi có top result, chỉ mở rộng relation từ các edge hiện hành:

```text
imports
exports nếu schema có
callers
callees
references
dependencies
tests
impact nếu API/service đã hỗ trợ
```

Default:

```text
chỉ lấy resolved edge
cùng project_id
cùng index/graph publication version
checksum còn hợp lệ
```

Opt-in nếu cần debug:

```text
include_unresolved
include_ambiguous
include_stale
include_unsupported
```

Các relation không exact phải hiển thị rõ:

```text
status = ambiguous
reason = multiple_matching_targets
```

Không trình bày chúng như quan hệ chắc chắn.

## 8. CLI

Thêm command:

```bash
forgerust project search \
  --project-id 10 \
  --query "tìm code xử lý đăng ký user và gán role" \
  --limit 10 \
  --include-related
```

Options đề xuất:

```text
--project-id <id>
--query <text>
--language <language>
--path <relative-prefix>
--kind <symbol-kind>
--limit <n>
--include-related
--relation <callers|callees|dependencies|tests|imports>
--json
```

CLI chỉ gọi `SearchService`; không query trực tiếp trong command handler và không tự scan filesystem.

Output text:

```text
Query: tìm code xử lý đăng ký user và gán role
Project: 10
Index version: 3

1. src/modules/auth/service.rs
   Symbol: AuthService::register
   Kind: method
   Language: rust
   Score: 184.5
   Matched: symbol, summary, path
   Checksum: sha256:...
   Status: current
```

## 9. HTTP API

Chỉ thêm sau khi SearchService và CLI có test ổn định:

```http
GET /api/projects/{id}/search?q=...
```

Query parameters:

```text
q
language
path
kind
limit
include_related
relation
include_unresolved
include_ambiguous
include_stale
```

Yêu cầu:

```text
- authentication;
- project scope từ path parameter;
- không nhận project_id khác trong query để override path;
- giới hạn limit;
- không trả source bytes ngoài contract;
- không expose secret/protected path ngoài FileService policy.
```

## 10. Kiểm chứng chất lượng

Không đánh giá search chỉ bằng cảm giác hoặc số lượng result. Dùng hai lớp:

### 10.1. Fixture có ground truth

Ví dụ fixture Rust:

```text
query: "đăng ký tài khoản và gán role"
expected top results:
  src/modules/auth/service.rs
  src/modules/auth/handler.rs
acceptable related:
  src/modules/auth/dto.rs
  src/modules/roles/repository.rs
must not return as exact:
  stale/ambiguous/unresolved target
```

Mỗi case lưu:

```text
query
expected top-1
top-5 acceptable files
must-not-return files
expected relation status
expected index version/checksum behavior
```

### 10.2. Metrics

Tối thiểu:

```text
precision@1
precision@5
recall@5
MRR
false-positive rate
stale-result rate
cross-project leak count
```

Quan trọng nhất:

```text
false-positive rate
cross-project leak count
stale-result rate
```

Một result unresolved có thể chấp nhận nếu có reason rõ ràng. Một result resolve sai target là lỗi nghiêm trọng hơn.

## 11. Test plan

### Unit tests

```text
query_normalizer_handles_vietnamese_aliases
query_normalizer_preserves_rust_symbol_keys
ranking_is_deterministic
ranking_reports_matched_fields
invalid_limit_is_rejected
relative_path_filter_rejects_traversal
```

### Repository/service tests

```text
search_is_project_scoped
search_returns_current_checksum
search_excludes_stale_by_default
search_can_opt_in_ambiguous
search_filters_language
search_filters_path_prefix
search_filters_symbol_kind
related_files_use_resolved_edges_only
```

### Integration tests

```text
tests/search_code.rs
```

Bắt buộc:

```text
human query -> normalized terms -> indexed Rust results
query returns AuthService::register fixture
related files come from actual graph rows
ambiguous edge remains marked ambiguous
cross-project result không leak
checksum/index_version được trả đúng
```

### Watcher regression

Sau source change:

```text
search result cũ bị stale hoặc thay thế
search result mới xuất hiện
related edge được cập nhật sau reconciliation
```

## 12. Thứ tự triển khai

```text
1. Chốt SearchRequest/SearchResponse/RelatedFile contract.
2. Chốt query normalization và alias dictionary nhỏ.
3. Implement SearchRepository với project scope bắt buộc.
4. Implement deterministic ranking.
5. Implement SearchService.
6. Thêm CLI `project search`.
7. Thêm JSON output.
8. Viết Rust fixture có ground truth.
9. Thêm graph expansion chỉ dùng resolved/current edges.
10. Chạy precision/recall fixture tests.
11. Thêm HTTP read API.
12. Đo query performance và cân nhắc FULLTEXT projection.
13. Mở rộng fixture cho JS/CSS/PHP khi có source fixture thật.
14. Chỉ sau khi keyword search ổn định mới cân nhắc embedding/LLM query expansion.
```

## 13. Phân chia commit đề xuất

```text
1. feat: add project-scoped search contracts
2. feat: normalize human code search queries
3. feat: rank indexed files and symbols deterministically
4. feat: add project search CLI
5. test: add Rust human-search fixture
6. feat: expand search results through current graph edges
7. test: verify search scope checksum and stale filtering
8. feat: add authenticated project search API
9. perf: add fulltext search projection if measured necessary
10. docs: publish search acceptance report
```

Không thêm LLM hoặc embedding vào các commit MVP.

## 14. Release gates

### PASS MVP

```text
query tiếng Việt/Anh trả đúng Rust fixture top result
search chỉ đọc project scope được yêu cầu
result có path/symbol/score/matched_fields/checksum/index_version
related file đến từ graph row thật
stale/ambiguous edge không bị trình bày như exact
cross-project negative test pass
CLI và service dùng chung
```

### PARTIAL

```text
keyword search hoạt động nhưng graph expansion hoặc HTTP API chưa hoàn tất
```

### BLOCKED

```text
cross-project leak
trả path không tồn tại trong index
trả stale result như current
resolve ambiguous edge thành exact
score không deterministic
query làm worker/index mutation
```

## 15. Optional semantic layer sau MVP

Có thể bổ sung sau khi keyword/graph search ổn định:

```text
human query
  -> keyword aliases
  -> optional embedding/LLM query expansion
  -> SearchService hiện tại
  -> database-backed results
```

Nếu dùng LLM:

```text
- LLM chỉ tạo terms/filter;
- không cho LLM tự tạo path hoặc relation;
- kết quả cuối phải đến từ Code Index/Graph;
- LLM unavailable thì keyword search vẫn chạy;
- log model/version/query expansion để audit;
- không đưa secret/source không cần thiết vào prompt.
```

Embedding phải gắn với:

```text
content_checksum
embedding_model
index_version
status
```

Khi source checksum đổi, embedding phải stale.

## 16. Kết luận

Kiến trúc phù hợp nhất cho ForgeRust là:

```text
Human query
  -> deterministic normalization + Việt/Anh aliases
  -> Code Index search
  -> explainable ranking
  -> current graph expansion
  -> checksum/version validation
  -> related files
```

MVP không cần LLM. Ưu tiên đầu tiên là làm cho kết quả:

```text
đúng project
đúng index
đúng checksum
đúng graph status
có lý do xếp hạng
có test ground truth
```

Sau khi SearchService chứng minh được chất lượng trên fixture Rust và project thật, mới mở rộng semantic search cho JS/CSS/PHP hoặc thêm embedding/LLM query expansion.
