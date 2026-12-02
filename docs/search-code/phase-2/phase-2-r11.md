# R11 — Hướng dẫn đóng nghiệm thu cuối Phase 2 Search

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-2-r10-rp.md`, `docs/search-code/phase-2-r10.md`, `docs/search-code/plan-2.md`.
>
> Trạng thái đầu vào: **RELATION-SPECIFIC EVIDENCE PASS / FULL PHASE 2 PARTIAL**.

## 1. Đánh giá R10

R10 đã đóng được các capability quan trọng:

```text
Phase 1 search: PASS
Resolved imports: PASS
Publication/version guard: PASS
Candidate evidence: PASS
Cross-project candidate isolation: PASS
CLI JSON process smoke: PASS
Calls: PASS evidence-based
References: PASS evidence-based
Dependencies: PASS evidence-based
```

R10 vẫn chưa đạt Full Phase 2 vì:

```text
Tests relation: DEFERRED
Live watcher revision: DEFERRED
Multi-relation deterministic: PASS foundation, duplicate fixture còn optional
```

Kết luận chính xác:

```text
Phase 2 graph expansion core: PASS
Calls/references/dependencies: PASS evidence-based
Full Phase 2 CLI/tool acceptance: PARTIAL
```

## 2. Mục tiêu R11

R11 là milestone quyết định có đóng Phase 2 hay chưa. Không viết lại các phần đã PASS. Chỉ cần:

```text
1. Hoàn thiện multi-relation deterministic fixture.
2. Chốt chính thức Tests relation: PASS hoặc DEFERRED có căn cứ.
3. Thử live watcher revision; nếu harness không ổn định thì ghi DEFERRED với evidence rõ.
4. Chạy regression toàn bộ.
5. Ghi acceptance report capability-by-capability.
```

R11 không triển khai:

```text
HTTP search API
LLM query expansion
embedding/vector search
semantic graph JS/TS/JSX/TSX/PHP/CSS
```

## 3. P0 — Multi-relation deterministic fixture

### 3.1. Mục tiêu

R10 mới chứng minh ordering nền. R11 cần fixture có nhiều relation thật cùng target để chứng minh output không phụ thuộc thứ tự MariaDB.

Fixture tối thiểu:

```text
source A --imports------> target B
source A --dependencies-> target B
source A --imports------> target C
```

Nếu schema cho phép duplicate edge, thêm duplicate để kiểm tra policy dedup.

### 3.2. Quy tắc output

Deduplicate theo:

```text
project_id
relation
source_id
target_id
```

Giữ các relation khác nhau riêng biệt:

```text
imports + dependencies tới cùng target
```

Ordering:

```text
score DESC
path ASC
symbol_key ASC
relation ASC
edge_id ASC
```

`edge_id` chỉ là tie-breaker trong cùng snapshot; không dùng làm semantic identity giữa các lần tạo fixture.

### 3.3. Assertions

```text
same_target_different_relations_are_preserved
duplicate_edges_follow_documented_policy
related_limit_is_stable
repeated_search_returns_same_order
SQL row insertion/order does not change semantic output
```

Nếu duplicate edge không hợp lệ theo schema, test phải ghi rõ duplicate bị database constraint loại bỏ; không gọi đó là dedup runtime.

## 4. P0 — Chốt Tests relation

R10 đã xác định các cột:

```text
test_file_id
source_file_id
```

Nhưng chưa xác minh đầy đủ:

```text
resolution/publication semantics
response direction
checksum/version semantics
```

R11 phải chọn một kết luận có evidence.

### Option A — PASS/IMPLEMENT

Chỉ chọn khi đã đọc migration, repository và graph publication code để chứng minh:

```text
test_file_id -> source_file_id
project_id được scope
relation có publication/version evidence
RelatedResult direction rõ
checksum/version có thể trả đúng
```

Sau đó thêm fixture production-path và test `relation=tests`.

### Option B — DEFERRED chính thức

Nếu chưa đủ evidence, ghi rõ trong report:

```text
Tests relation: DEFERRED
Reason: schema direction hoặc resolution/publication/response semantics chưa được xác minh đầy đủ từ code/migration hiện tại.
```

Đây là kết luận hợp lệ. Không được biến `DEFERRED` thành `PASS` chỉ vì bảng tồn tại.

## 5. P0 — Live watcher revision

### 5.1. Nếu harness hỗ trợ

Chạy toàn bộ flow thực:

```text
1. Index source A và target B.
2. Publish graph revision N.
3. Search A với include_related -> B current.
4. Sửa target B hoặc relation A trên filesystem.
5. Watcher nhận event và enqueue job.
6. Worker claim/index revision N+1.
7. Graph reconciliation publish revision mới.
8. Search lại.
```

Assertions:

```text
watcher enqueue thành công
worker job completed
checksum target thay đổi
index_version/graph_version thay đổi
edge cũ không còn current
edge mới có status/checksum/version đúng
```

### 5.2. Nếu harness không ổn định

Báo cáo phải phân biệt:

```text
repository/reconciliation stale mutation: PASS
live watcher revision: DEFERRED
```

Cần ghi lý do cụ thể:

```text
không có worker subprocess harness ổn định
hoặc test environment không kiểm soát được filesystem notification
```

Không gọi repository mutation là live watcher acceptance.

## 6. Regression gates không được giảm

Giữ nguyên các gate đã PASS:

```text
project scope cho seed/edge/candidate
publication/version guard
stale exact filtering
ambiguous không thành resolved
unresolved không thành resolved
candidate chỉ là evidence
CLI JSON stdout hợp lệ
calls/references/dependencies direction đúng
```

Không được sửa test bằng cách giảm assertion để làm report PASS.

## 7. Validation bắt buộc

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast
cargo test --all-targets --no-fail-fast
```

Nếu có live watcher test:

```bash
cargo test --test worker_watcher -- --nocapture
```

Report phải ghi số test thực tế, số passed/failed và test nào deferred. Không ghi `PASS` chung nếu command có test fail hoặc test bị skip mà không nêu rõ.

## 8. Acceptance matrix R11

| Capability | R10 | Điều kiện R11 |
|---|---|---|
| Phase 1 search | PASS | Không regression |
| Resolved imports | PASS | Giữ production fixture |
| Publication/version guard | PASS | Mutation tests pass |
| Candidate evidence | PASS | Candidate tests pass |
| Cross-project candidate | PASS | Isolation test pass |
| CLI JSON process smoke | PASS | Process test pass |
| Calls | PASS evidence-based | Không regression |
| References | PASS evidence-based | Không regression |
| Dependencies | PASS evidence-based | Không regression |
| Multi-relation deterministic | PASS foundation | Full multi-relation fixture pass |
| Tests relation | DEFERRED | Implement PASS hoặc DEFERRED có reason |
| Live watcher revision | DEFERRED | Live PASS hoặc DEFERRED có evidence |
| HTTP API | DEFERRED | Ngoài scope R11 |

## 9. Release decision

### Có thể đóng Full Phase 2 CLI/tool acceptance khi

```text
resolved imports PASS
calls/references/dependencies PASS evidence-based
candidate evidence PASS
publication/version guard PASS
cross-project isolation PASS
CLI JSON process smoke PASS
multi-relation deterministic fixture PASS
Tests relation có quyết định chính thức PASS hoặc DEFERRED có reason
Live watcher có kết luận PASS hoặc DEFERRED có evidence
```

`DEFERRED` không tự động ngăn đóng Phase 2 nếu report xác nhận rõ:

```text
Tests relation nằm ngoài verified scope do thiếu semantics.
Live watcher nằm ngoài test harness ổn định.
```

Tuy nhiên, nếu product yêu cầu Tests relation hoặc live watcher là bắt buộc, trạng thái vẫn là:

```text
Full Phase 2: PARTIAL
```

### Không được đóng Phase 2 khi

```text
multi-relation output vẫn phụ thuộc row order
Tests relation bị gắn PASS không có semantics
live watcher bị gọi PASS chỉ bằng mutation test
relation-specific regression bị bỏ qua
cross-project scope bị suy yếu
```

## 10. Thứ tự thực hiện R11

```text
1. Tạo multi-relation deterministic fixture.
2. Chạy assertions relation preservation/dedup/order/limit.
3. Đọc migration/repository để chốt Tests relation.
4. Nếu đủ evidence, implement fixture; nếu không, ghi DEFERRED có reason.
5. Chạy live watcher revision nếu harness hỗ trợ.
6. Nếu không, ghi rõ repository PASS và watcher DEFERRED.
7. Chạy toàn bộ validation commands.
8. Ghi docs/search-code/phase-2-r11-rp.md.
9. Đưa ra release decision theo capability matrix, không theo cảm giác.
```

## 11. Kết luận

R10 đã hoàn thành phần lớn verified graph expansion và có evidence riêng cho calls, references, dependencies. R11 là bước đóng nghiệm thu cuối:

```text
multi-relation deterministic evidence
Tests relation decision
live watcher classification
full regression
```

Nguyên tắc cuối cùng:

```text
Dùng code/index/database ForgeRust thật.
Relation phải đến từ graph row đã reconcile.
DEFERRED phải có lý do kỹ thuật cụ thể.
Không biến một capability PASS thành tuyên bố mọi capability PASS.
```
