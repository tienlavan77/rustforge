# R1 — Kiểm tra thiếu sót Phase 1 Code Search

> Ngày kiểm tra: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-1-rp.md`
>
> Phạm vi: đối chiếu báo cáo với implementation hiện tại và yêu cầu Phase 1 trong `docs/searche-code/plan-phase-1.md`.

## 1. Kết luận tổng quát

Phase 1 đã có **search foundation chạy được**, nhưng chưa nên đánh dấu hoàn tất tuyệt đối.

Trạng thái phù hợp:

```text
FOUNDATION: PASS
CLI: PASS ở mức implementation
UNIT TEST: PASS theo report
INTEGRATION DATABASE: THIẾU
STALE VALIDATION: THIẾU TEST RIÊNG
HTTP ADAPTER: DEFERRED
PHASE 1 RELEASE: PARTIAL / NOT COMPLETE
```

Báo cáo `phase-1-rp.md` đã nêu ba giới hạn chính: thiếu HTTP endpoint, thiếu repository integration fixture và thiếu stale checksum mutation fixture. R1 xác nhận các điểm này và bổ sung thêm các vấn đề về vị trí SQL, project resolution, normalization, ranking evidence và test coverage.

## 2. Phần đã được xác nhận

### 2.1. Tool dùng chung đã tồn tại

Implementation hiện có:

```text
src/modules/tools/code_search.rs
src/modules/tools/mod.rs
src/modules/mod.rs
```

`code_search.rs` đang chứa:

```text
SearchRequest
MatchedField
SearchResultStatus
SearchResult
SearchResponse
search()
validate()
normalize()
rank()
```

Cách đặt trong `modules/tools` phù hợp với quyết định kiến trúc đã thống nhất.

### 2.2. CLI đã được nối vào tool

`ProjectCommand::Search` đã có các option:

```text
--project-id
--query
--language
--path
--kind
--limit
--json
```

CLI gọi `crate::modules::tools::code_search::search()` thay vì tự gọi parser hoặc tự scan source. Đây là hướng đúng.

### 2.3. SQL search có project scope

Query chính có điều kiện:

```sql
WHERE f.project_id=?
```

Các query metadata cũng bind cùng `request.project_id`. Đây là nền tảng cần thiết để chống cross-project leakage.

Tuy nhiên, cần integration test database thực tế để chứng minh scope chứ chưa chỉ dựa trên code review.

### 2.4. Ranking có tie-breaker ổn định

Kết quả được sort theo:

```text
score giảm dần
path tăng dần
symbol_key tăng dần
```

Điều này đáp ứng yêu cầu deterministic ở mức cơ bản.

### 2.5. Evidence được trả về

`SearchResult` hiện trả:

```text
path
symbol_key
name
kind
language
score
matched_fields
sha256
index_version
status
```

`SearchResponse` trả:

```text
project_id
query
terms
index_version
results
```

Đây là contract phù hợp với mục tiêu grounded search.

## 3. Các phần còn thiếu bắt buộc

## 3.1. Thiếu integration test với database thật

Báo cáo ghi `cargo test --all-targets --no-fail-fast: PASS`, nhưng các test đã được nêu chỉ chứng minh compile/unit behavior. Chưa có fixture riêng chứng minh toàn bộ flow:

```text
database rows
  -> SQL search
  -> normalize query
  -> rank
  -> SearchResponse
```

Cần thêm test production-path, tốt nhất tại:

```text
tests/search_code.rs
```

Test phải insert/index dữ liệu qua schema thật hoặc dùng pipeline index thật, không chỉ test `normalize()`.

Bắt buộc kiểm tra:

```text
query "đăng ký user" trả đúng indexed Rust rows
AuthService::register có thứ hạng ổn định
file path và symbol_key đến từ rows thật
language/path/kind filter hoạt động
limit hoạt động
empty result không lỗi
```

## 3.2. Chưa có cross-project negative integration test

Code có bind `project_id`, nhưng chưa có bằng chứng test thực tế:

```text
project A có src/modules/auth/service.rs
project B có cùng path hoặc cùng symbol
search project A
không được trả row của project B
```

Đây là release gate, không nên chỉ ghi trong kế hoạch.

## 3.3. Chưa có stale checksum mutation fixture

Implementation kiểm tra `code_index_metadata`, `status`, `index_version` và `content_sha256`. Tuy nhiên chưa có test riêng chứng minh các trường hợp:

```text
checksum symbol khác checksum file
metadata status không phải ready
row index_version lớn hơn publication version
file đã thay đổi nhưng row cũ vẫn còn
```

Cần xác định rõ expected behavior:

```text
stale bị loại khỏi kết quả mặc định
hoặc
stale được trả nhưng status luôn là stale
```

Báo cáo hiện chưa chứng minh behavior này bằng database fixture.

## 3.4. Chưa có HTTP adapter

Báo cáo đã ghi HTTP deferred. Vì vậy không thể đánh dấu toàn bộ contract Phase 1 PASS nếu acceptance criteria vẫn yêu cầu HTTP adapter.

Cần chọn và ghi rõ một trong hai trạng thái:

```text
Option A: HTTP là điều kiện Phase 1 -> Phase 1 chưa hoàn tất.
Option B: HTTP chính thức chuyển sang Phase 1.1/Phase 2 -> cập nhật plan và release gate.
```

Không nên ghi chung là foundation implemented rồi diễn đạt như toàn bộ Phase 1 đã xong.

## 3.5. Repository boundary chưa đúng như kế hoạch

Kế hoạch Phase 1 nói SQL search thuộc repository:

```text
src/modules/code_index/index_repository.rs
hoặc search_repository.rs
```

Nhưng implementation hiện tại đặt SQL trực tiếp trong:

```text
src/modules/tools/code_search.rs
```

Điều này chưa phù hợp với boundary đã ghi trong kế hoạch:

```text
tool = request validation, normalization, orchestration, ranking
repository = SQL/database access
```

Cần phase follow-up:

```text
src/modules/code_index/search_repository.rs
```

Tool gọi repository thay vì gọi `sqlx::query_as()` trực tiếp.

Nếu cố ý giữ SQL trong tool cho MVP, phải cập nhật lại plan/report và chấp nhận đây là deviation có chủ đích. Không nên vừa ghi repository-only vừa để SQL trong tool.

## 3.6. Query normalization chưa xử lý đúng cụm từ tiếng Việt

Implementation tokenize bằng whitespace:

```rust
for raw in query.to_lowercase().split_whitespace()
```

Alias hiện được áp dụng cho token đơn như `đăng`, `ký`, `người`, `dùng`, `mật`, `khẩu`. Vì vậy:

```text
"đăng ký user"
```

không được xử lý như một alias cụm `đăng ký`; token `đăng` vẫn giữ nguyên, còn `ký` mới mở rộng thành `register`.

Tương tự:

```text
"đăng nhập"
"người dùng"
"mật khẩu"
"vai trò"
```

bị tách thành các token đơn và có thể mất nghĩa cụm.

Cần bổ sung longest-match phrase normalization:

```text
đăng ký      -> register, registration, signup
đăng nhập    -> login, signin, authenticate
người dùng   -> user, account
mật khẩu     -> password, hash_password, verify_password
vai trò      -> role
```

Sau đó mới xử lý token đơn. Phải thêm unit test cho từng cụm.

## 3.7. Ranking đang ghi nhận field chưa đủ chính xác

Trong `rank()`, `text` gồm:

```text
symbol_key
name
kind
file_summary
symbol_summary
signature
```

Nhưng nhánh fallback dùng nhiều field chung và luôn push:

```text
MatchedField::FileSummary
```

khi bất kỳ field trong `text` chứa term. Do đó một match ở `kind`, `symbol_key`, `name` hoặc `signature` có thể bị ghi nhận sai là `file_summary` nếu chưa rơi vào nhánh trước.

Cần tách kiểm tra theo từng field:

```text
file_summary -> FileSummary
symbol_key -> SymbolKey
name -> SymbolName
kind -> SymbolKind
symbol_summary -> SymbolSummary
signature -> Signature
```

Không dùng một `text` aggregate nếu response yêu cầu explainable ranking.

Ngoài ra, hiện tại match token thường dùng `contains()`, nên cần quyết định rõ:

```text
substring match có được tính điểm hay không;
word/token boundary có cần hay không;
```

Quy tắc này phải được test để tránh score không như người dùng mong đợi.

## 3.8. `language` hiện vừa là filter vừa là query-scored field

SQL filter đã xử lý `language`, nhưng ranking còn cộng điểm `Language` nếu term query trùng language. Đây không sai, nhưng cần ghi rõ behavior:

```text
--language rust
```

là filter cứng; không cần score để đảm bảo language match.

Nếu không truyền filter, query `rust` có thể score language. Đây là behavior cần test hoặc loại bỏ để ranking đơn giản hơn.

## 3.9. `kind` filter chỉ áp dụng cho symbol rows

Query dùng left join file với symbol và điều kiện:

```sql
(? IS NULL OR s.kind=?)
```

Khi `kind` được truyền, file-only rows bị loại. Đây có thể là behavior đúng, nhưng phải ghi vào contract:

```text
kind filter chỉ trả symbol results
```

Nếu mục tiêu là tìm file theo kind hoặc file summary thì cần query semantics khác. Hiện report chưa mô tả điểm này.

## 3.10. Path prefix cần test boundary

Implementation normalize prefix thành dạng có slash, đây là hướng tốt. Tuy nhiên cần test các trường hợp:

```text
--path src/auth
match src/auth/service.rs
không match src/authorize.rs

--path src/auth/
cho cùng kết quả

--path /
không vượt project root

--path ..
bị reject
```

`path_prefix` chỉ là database-relative path; không được coi là filesystem path đã được quyền đọc.

## 3.11. `SearchResultStatus::Unsupported` chưa có đường tạo rõ ràng

Enum có:

```text
Current
Stale
Unsupported
```

Nhưng `rank()` hiện chỉ tạo `Current` hoặc `Stale`. Nếu Phase 1 chưa có unsupported result thì nên:

```text
- bỏ enum Unsupported khỏi MVP;
hoặc
- mô tả rõ điều kiện tạo Unsupported và thêm test.
```

Không nên expose status mà implementation không thể sinh ra trong contract hiện tại.

## 3.12. Chưa xác nhận `code_index_metadata` là source of truth đầy đủ

Search query đọc:

```sql
SELECT index_version,status
FROM code_index_metadata
WHERE project_id=?
```

Cần đối chiếu migration và writer để xác nhận:

```text
bảng tồn tại trong mọi deployment;
status ready được ghi sau khi index/reconciliation hoàn tất;
index_version cùng semantics với file.index_version;
metadata được cập nhật atomic với projection;
```

Nếu metadata chỉ đại diện graph/facts publication mà không đại diện file index publication, dùng nó để đánh dấu mọi search row `current` có thể quá mạnh. Cần test và tài liệu hóa semantics thật.

## 4. Các điểm báo cáo cần chỉnh

### 4.1. Không gọi Phase 1 là hoàn tất tuyệt đối

Dòng kết luận hiện đã tương đối đúng:

```text
Cần bổ sung integration fixture database và HTTP adapter trước khi gọi Phase 1 hoàn tất tuyệt đối.
```

Nên đổi trạng thái đầu báo cáo thành:

```text
Kết quả: foundation implemented; Phase 1 acceptance pending
```

### 4.2. Ghi rõ SQL boundary deviation

Nếu chưa refactor repository, báo cáo phải ghi:

```text
Deviation: SQL hiện nằm trong modules/tools/code_search.rs; chưa tách search_repository.rs.
```

### 4.3. Ghi rõ test count không đồng nghĩa integration coverage

`37 unit tests: PASS` không chứng minh database search scope, stale behavior hoặc ranking trên rows thật. Báo cáo nên tách:

```text
unit tests
repository integration tests
end-to-end CLI tests
```

## 5. Backlog R1 đề xuất

### P0 — trước khi gọi Phase 1 PASS

```text
1. Thêm tests/search_code.rs dùng database fixture thật.
2. Thêm cross-project isolation test.
3. Thêm checksum/index-version stale mutation test.
4. Sửa phrase normalization cho alias tiếng Việt.
5. Sửa matched_fields để phản ánh đúng field thật.
6. Xác nhận code_index_metadata là publication source of truth.
7. Quyết định HTTP là điều kiện Phase 1 hay chuyển milestone.
```

### P1 — cải thiện boundary và contract

```text
8. Tách SQL từ code_search.rs sang search_repository.rs.
9. Thêm CLI integration smoke test cho --json.
10. Test path prefix boundary và kind filter semantics.
11. Quyết định giữ hoặc bỏ Unsupported status.
12. Bổ sung current/stale behavior vào JSON contract documentation.
```

### Deferred đúng hướng

```text
13. Graph expansion.
14. JavaScript/TypeScript/JSX/TSX/PHP/CSS semantic search.
15. FULLTEXT projection.
16. Embedding/LLM query expansion.
```

## 6. Acceptance criteria sau khi sửa

```text
[ ] database integration fixture pass
[ ] cross-project negative test pass
[ ] stale checksum/version fixture pass
[ ] Vietnamese phrase normalization pass
[ ] matched_fields không gán sai field
[ ] project scope có test runtime
[ ] path/kind/language filters có test
[ ] metadata publication semantics được xác minh
[ ] HTTP status được quyết định và tài liệu hóa
[ ] SQL boundary deviation được xử lý hoặc ghi rõ
[ ] CLI JSON smoke pass
[ ] không có graph relation suy diễn
[ ] không có LLM/embedding trong MVP
```

## 7. Kết luận R1

Implementation hiện tại đủ để gọi là **Phase 1 search foundation**. Nó chưa đủ evidence để gọi là **Phase 1 production acceptance hoàn chỉnh**.

Thiếu quan trọng nhất không phải graph hay LLM, mà là:

```text
database integration evidence
cross-project isolation evidence
stale checksum/version evidence
phrase normalization correctness
matched-field correctness
publication metadata semantics
```

Ưu tiên tiếp theo là bổ sung các bằng chứng P0 và sửa các lỗi correctness nhỏ ở normalization/ranking. Chỉ sau đó mới quyết định HTTP adapter và chuyển sang Phase 2 graph expansion.
