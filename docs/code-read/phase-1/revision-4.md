# Code Read Phase 1 — Revision 4

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-3.md`  
> Trạng thái: **TARGETED ACCEPTANCE PASS — FULL ALL-TARGETS CHƯA HOÀN TẤT**

## 1. Kết luận từ report hiện tại

Revision 3 đã hoàn thiện phần handoff production path từ `code_search` sang `code_read` và có targeted evidence:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS (existing warnings only)
cargo test --lib code_read ...             PASS — 4 passed, 0 failed, 0 ignored
cargo test --test code_read ...            PASS — 5 passed, 0 failed, 0 ignored
cargo test --lib app_error ...             PASS — 3 passed, 0 failed, 0 ignored
cargo test --test search_code ...           PASS — 16 passed, 0 failed, 0 ignored
cargo test --test search_api ...            PASS — 5 passed, 0 failed, 0 ignored
full all-targets ...                        BLOCKED/NOT COMPLETED
 git diff --check                           PASS
```

Report xác nhận flow:

```text
code_search result path/start_line/end_line/sha256
  -> ReadCodeRequest
  -> FileService bounded full-file read
  -> ReadCodeResponse actual checksum and bounded excerpt
```

Vì vậy, **không cần lặp lại các sửa đổi đã hoàn tất ở Revision 2–3**. Việc còn lại là xử lý đúng trạng thái `full all-targets` và quyết định có thể đóng Phase 1 ở mức targeted acceptance hay chưa.

## 2. Vấn đề cần xử lý

### 2.1. `full all-targets` đang BLOCKED, không được ghi PASS

Run all-targets đã bị ngắt bởi các suite không liên quan chạy lâu. Đây là evidence hợp lệ cho trạng thái `BLOCKED/NOT COMPLETED`, nhưng chưa phải bằng chứng full validation pass.

Coder cần chọn một trong hai hướng, ghi rõ hướng đã chọn trong report:

#### Hướng A — Tiếp tục chạy full validation

Chạy lại serial với timeout/giám sát phù hợp:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu suite quá lâu, tách các test target để xác định target nào còn pending/failing:

```bash
cargo test --lib --no-fail-fast -- --test-threads=1
cargo test --tests --no-fail-fast -- --test-threads=1
```

Có thể chạy từng target dài riêng biệt, nhưng phải ghi exact command và kết quả. Không kill/restart process/database ngoài fixture nếu chưa được ủy quyền.

#### Hướng B — Đóng Phase 1 ở mức targeted acceptance

Nếu không thể hoàn tất all-targets trong môi trường hiện tại, giữ nguyên:

```text
Phase 1 Revision 4 acceptance: PASS (targeted local evidence)
Full all-targets: BLOCKED/NOT COMPLETED
```

Không dùng từ `FULL PASS`, `all-targets PASS` hoặc `Phase 1 fully validated`. Việc blocked do suite ngoài phạm vi không làm mất targeted evidence, nhưng phải được ghi rõ giới hạn.

### 2.2. Không mở Phase 2 trong cùng revision này

Revision 4 chỉ chốt Phase 1 evidence. Không thêm:

```text
CodeCache
TTL/sweeper
fingerprint/stat freshness
SourceWatcher cache update/eviction
MCP registry/schema/dispatch
HTTP route
forgerust-server daemon bridge
```

Handoff đã đủ để Phase 2 bắt đầu sau này, nhưng Phase 2 phải có revision/plan riêng.

## 3. Rà soát cuối implementation contract

Coder cần kiểm tra diff hiện tại và chỉ sửa nếu phát hiện regression cụ thể:

- Tất cả source read vẫn đi qua `FileService::read_file_bounded`.
- `project_id` được bind vào FileService và không có cross-project fallback.
- `path`, `start_line`, `end_line`, `sha256` từ `code_search` được truyền đúng sang request.
- `ReadCodeResponse.sha256` là checksum của bytes vừa đọc, không phải checksum stale từ index.
- `stale_against_expected=true` khi expected checksum khác actual checksum.
- `MAX_FULL_FILE_BYTES`, `MAX_READ_LINES` và `MAX_READ_RESPONSE_BYTES` vẫn bounded.
- Không có raw source, secret, token hoặc project root trong error/log/report.
- Không thêm `cache_hit` hoặc freshness claim khi Phase 2/3 chưa mở.

Nếu không có regression, không refactor hoặc đổi API chỉ để tạo thêm diff.

## 4. Đồng bộ report sau validation

Cập nhật `docs/code-read/report.md` theo kết quả thật:

### Nếu full all-targets PASS

Chỉ dùng wording sau khi command thực sự hoàn tất với exit code 0:

```text
full all-targets: PASS — <exact command/result>
Phase 1 Revision 4 acceptance gate: PASS (targeted + full local validation)
```

Vẫn giữ:

```text
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

### Nếu full all-targets tiếp tục BLOCKED hoặc không chạy lại

Giữ wording bảo thủ:

```text
full all-targets: BLOCKED/NOT COMPLETED — <reason>
Phase 1 Revision 4 acceptance gate: PASS (targeted local evidence)
```

Không xóa evidence cũ của Revision 3 và không biến interrupted run thành failure nếu chưa có failed test; phân biệt `failed` với `blocked/not completed`.

### Phase 0 và các phase sau

Giữ nguyên:

```text
Phase 0 architecture decision: COMPLETE / DOCUMENTED (no runtime implementation claim)
CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED (later phases)
```

## 5. Validation commands cần ghi lại

Tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib app_error --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Full validation, nếu chạy:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách kết quả:

```text
passed
failed
ignored
blocked/not completed
```

Một test bị `ignored` không được tính là PASS. Một suite bị ngắt không được tính là `failed` nếu không có failure assertion; phải ghi `blocked/not completed`.

## 6. Definition of Done Revision 4

Revision 4 hoàn tất khi:

```text
1. Targeted Phase 1 evidence của Revision 3 vẫn PASS.
2. Full all-targets được chạy xong PASS hoặc được ghi trung thực là BLOCKED/NOT COMPLETED.
3. report.md phân biệt rõ targeted PASS với full validation status.
4. Handoff search -> read và FileService boundary không bị thay đổi sai.
5. Phase 0 vẫn chỉ là architecture decision, không claim runtime.
6. Phase 2+ không bị mở trong revision này.
7. Không claim remote CI, production SLO hoặc full project acceptance nếu chưa có evidence.
```

## 7. Handoff cuối Phase 1 cho Phase 2

Khi Revision 4 được ghi nhận, Phase 2 có thể bắt đầu trên các contract đã ổn định:

```text
ReadCodeRequest/ReadCodeResponse: stable
FileService bounded full-file read: verified
search -> read metadata handoff: verified
checksum/stale semantics: verified
project isolation/path policy: targeted production evidence
full all-targets: explicitly PASS or BLOCKED, never implied
```

Phase 2 sẽ bổ sung `CodeCache` trong `forgerust-server`; không được dùng trạng thái Phase 1 để claim cache hit/miss, TTL hoặc watcher freshness.

## 8. Evidence limitations bắt buộc giữ nguyên

```text
Phase 0: decision complete, no runtime implementation claim.
Phase 1: targeted local evidence is strong and verified.
Full all-targets: only PASS if the complete command exits successfully.
Remote CI exact SHA: NOT VERIFIED unless actually run.
Production SLO: NOT CLAIMED.
CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED.
```
