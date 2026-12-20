# Phase N6 — Revision 8 Report

Ngày: 2026-12-13.
Plan SHA-256: `5be5a815e9a402475c3ac420c41e87e4469a569eabd9cbd41149c929e4700b5b`.

**A whole-flow offline: PASS qua verifier production. B native lifecycle receipt offline: PASS. Production build/preflight giới hạn: PASS. Live A/B/C: NOT RUN. N6: PARTIAL.**

## Tóm tắt R7 trước khi bổ sung

Đã đọc toàn bộ `revision-7-rp.md`, gồm phần bổ sung triển khai và hướng dẫn R8. R7 ban đầu ghi BLOCKED A/B; phần bổ sung đã có ReadContract/ReadVerdict, hook RPC/text/terminal và EntryReceipt production. Unit proof 3/0/0 và receipt fixture 1/0/0 PASS, nhưng A whole-flow còn RangeMismatch, nhánh A cuối lượt lại chạy CLI cũ nên chưa có semantic proof whole-flow. B mới có test bridge fixture, chưa xác minh receipt qua toàn native CLI/session/pool lifecycle. R7 giữ N6 PARTIAL, live chưa chạy; không chuyển số liệu cũ thành PASS R8.

File báo cáo R8 chưa tồn tại; tạo mới, không sửa lịch sử R7.

## Nguyên nhân chính xác và sửa

Có hai vấn đề khác nhau:

1. Nhánh A trong child fixture đang gọi CLI thông thường thay vì verify_native; PASS của nhánh đó chỉ chứng minh tool flow cũ, chưa chứng minh verifier.
2. Fixture cũ chứa ba dòng, yêu cầu dòng 2. FileRead trả đúng [2,2] nhưng truncated=true vì vẫn còn dòng 3, next_line=3. Truncated ở FileRead có nghĩa còn trang của toàn file, kể cả range yêu cầu đã trả đủ. Verifier A yêu cầu truncated=false và gộp lỗi bước file_read thành RangeMismatch. Vì vậy không phải kết luận đã chứng minh dòng trả về lệch.

Không có bằng chứng numeric JSON là nguyên nhân. Trong lượt này em đã cập nhật tiến độ quá sớm từ nhánh cũ; sau khi đọc lại source đã đính chính và nối lại đúng verifier. Báo cáo dùng kết quả sau sửa, không dùng lượt PASS nhánh cũ.

R8 sửa fixture A thành hai dòng; dòng 2 là dòng cuối và vẫn đọc đúng [2,2]. Đây là fixture tổng hợp được pin trước request, không sửa expected từ explanation/result. SHA file được tính lại từ host FileService snapshot. B/C giữ fixture ba dòng của chúng.

Khôi phục strict equality requested/returned range; bỏ tolerance <=/>= còn trong verifier sau lượt phát triển trước. Dùng as_u64 + equality tường minh cho số project/range để từ chối null, chuỗi số, float hoặc số âm. Giữ nguyên checksum, stale flags, source=disk, truncated=false, project/session/actor binding và monotonic RPC.

## Canonical contract

- Range one-based, inclusive cả start và end; [2,2] nghĩa đúng một dòng số 2.
- ReadContract yêu cầu start>0, end>=start, non-empty snapshot và response đúng range đã pin. Không chấp nhận EOF clamp, offset, range rộng hơn hoặc cắt giữa dòng để đạt proof.
- LF và CRLF kết thúc dòng; newline cuối không tạo thêm dòng rỗng. Dòng cuối không newline vẫn tính một dòng. Content/checksum giữ nguyên byte, không normalize newline của source.
- File rỗng có response metadata [0,0], total_lines=0 và không đủ điều kiện cho non-empty ReadContract.
- FileRead truncated mô tả pagination toàn file, không chỉ range. Do proof A hiện yêu cầu false, fixture A kết thúc ở dòng được yêu cầu. Không đổi semantics FileService/FileRead hoặc bỏ guard truncated.
- Tool schema/range validation hiện hành vẫn one-based; producer tiếp tục dùng inclusive range. Không thêm flag/env/endpoint override hoặc tolerance.
- Verifier production dùng statement fixture pin bằng checksum, so sánh one-pass case/whitespace normalization hiện hành. Không suy expected range/checksum từ explanation. Grammar metadata trong support verifier không được dùng thay facts RPC thật.

Test native_r8_canonical_file_range khóa LF/CRLF, final newline/no-final-newline, empty file, exact range và semantics pagination ba dòng. Đây là test parser excerpt in-memory, không bypass filesystem.

## A — whole-flow đã nối đúng

Trong child fixture A:

1. Tạo schema/project/actor disposable; seed qua FileService, index source bằng parser/repository production, giữ expected symbol/code SHA/file SHA/range trong host memory.
2. Test transport chỉ cung cấp HTTP/SSE Anthropic Messages loopback qua seam cfg(test) đã có. Không thay orchestrator/dispatcher/domain code.
3. Chạy API production verify_native → agent_native::execute → bind/bridge → NativeConnection → production tools.
4. Proof nhận structured replies sau RPC ID correlation và termination receipt thực; kiểm tra code_search current candidate duy nhất, code_read cùng symbol/path/SHA và stale=false, file_read đúng path/SHA/range/source/truncation.
5. Text delta được verifier production đối chiếu statement tổng hợp duyệt trước; chỉ giữ matching position/bounded state. Không dùng stdout hash làm semantic verdict.
6. verify_native chỉ trả Pass khi đủ chain, text đúng, end_turn và execute/cleanup thành công. Parent collector vẫn yêu cầu end_turn → session_closed → pool_closed và child exit thành công; verdict trong process không tự chứng minh child exit.
7. Test giữ stdout hash như regression phụ, không dùng thay semantic assertion.

Test native_n8_range_mismatch_real_chain chạy cùng tool chain thật với host contract sai end=3 trong khi request/response vẫn [2,2]; phải trả RangeMismatch. Không bỏ test bắt lỗi.

ReadContract chỉ xác minh statement tổng hợp được host pin trước; không phải bộ đánh giá semantic tự do cho mọi source/ngôn ngữ. Facts được trích/kiểm chứng từ result chain thật, không gọi support FactBundle.checked với hai bộ metadata dựng sẵn để nhận proof.

## B — receipt đi qua native lifecycle

- Child B chạy CLI command production bằng dispatcher hiện có, staged profile, edit_file rồi file_read overlay.
- Hook cfg(test) sau RPC file_read gọi chính HostEditControl::observe_entry production của session đó; chỉ đăng ký observation, không tự tạo receipt/status.
- Test giữ boolean entry hiện hữu và EntryReceipt, không giữ HostEditControl/EditContext/lease/storage handle. Đã bỏ DiscardProbe cũ khỏi A/B/C child fixture.
- Callback test ở continuation xác nhận entry hiện hữu trước terminal/close; receipt chưa có terminal evidence nên còn SessionGone trước close. SessionGone không được coi Absent.
- Sau CLI execute await session/endpoint cleanup và pool close, cùng receipt phải là Absent.
- Host FileService snapshot trước stage và sau close giữ nguyên content/SHA; file_read nguồn staged được đối chiếu trong memory. Catalog không có edit_commit, không commit disk hoặc gọi publication/graph commit.
- Receipt authority, discard logic và production ownership contract không thay. R8 chỉ nối receipt hiện có vào native lifecycle test; hook/test accessor không có trong release.

## File thay đổi R8

| File | Thay đổi |
| --- | --- |
| src/modules/agent/acceptance.rs | Strict canonical range; numeric checks tường minh; helper và negative matrix |
| src/modules/agent/anthropic/tests/n6r4.rs | A verifier thật/fixture hai dòng; negative real-chain; B receipt qua CLI; bỏ storage probe cũ |
| src/modules/mcp/agent_session/native.rs | Hook cfg(test) đăng ký receipt qua production API sau file_read |
| src/modules/mcp/agent_edits.rs | Accessor project binding chỉ cfg(test), không mở thêm production authority |
| src/modules/mcp/agent_session.rs | Cho sibling test truy cập module native ở mức crate |
| src/modules/tools/file_read.rs | Chỉ thêm test canonical range; không đổi producer runtime |

Các thay đổi dirty/untracked khác đã có trước R8; không nhận toàn bộ diff so với HEAD là work R8.

## Validation mục tiêu thực chạy

| Lệnh | Kết quả |
| --- | --- |
| cargo test --lib native_n6_whole_cli_flow -- --test-threads=1 | 1 passed / 0 failed / 0 ignored, sau khi A nối verifier; B hook sau đó được kiểm tra bởi dedicated run cuối |
| cargo test --test native_cli_offline | Exit 0; 3 scenario A/B/C-SSE; bản cuối có A verifier và B production receipt, không storage probe |
| cargo test --lib native_proof_ -- --test-threads=1 | 4 passed / 0 failed / 0 ignored |
| cargo test --lib native_n8_range_mismatch_real_chain -- --test-threads=1 | 1 passed / 0 failed / 0 ignored; quan sát RangeMismatch đúng dự kiến |
| cargo test --lib native_r8_canonical_file_range -- --test-threads=1 | 1 passed / 0 failed / 0 ignored |
| cargo test --test native_acceptance_harness native_n6_collector_workspace_cli -- --test-threads=1 | 1 passed / 0 failed / 0 ignored |
| cargo build --bin forgerust | PASS, build lại sau wiring/test cuối |
| cargo check --bin forgerust | PASS |
| cargo fmt --all, cargo fmt --all --check, git diff --check | PASS |

Không cộng scenario harness=false vào libtest hoặc cộng lượt chạy lại. Negative matrix có 12 biến thể: start/end lệch, zero/string range, requested end sai, truncated=true, file checksum sai, project/stale/code checksum sai, search stale/ambiguous. Các nhóm lần lượt trả RangeMismatch/CodeMismatch/SearchMismatch, không nuốt lỗi thành PASS. Ba proof tests còn lại giữ kiểm tra foreign session/RPC, duplicate, explanation sai/ambiguous/overflow/encoding, missing terminal, cleanup thất bại và contract lỗi.

Lượt unit semantic/proof/receipt ban đầu trước khi sửa canonical không được dùng để claim whole-flow mới. Lượt PASS đầu của CLI cũ cũng không được tính là verifier PASS; đã đính chính trong commentary. Sau nối verifier và đổi fixture, các lượt chốt trong bảng đều PASS. Negative real-chain cố ý tạo mismatch nhưng test PASS vì lỗi đúng được phát hiện.

Warning production còn hai dead-code cũ (ProjectRepository, CodeCacheEntry); dedicated harness=false có 69 warning unused. Không suppress hoặc cargo fix ngoài phạm vi.

Không sửa cancellation receipt/deadline. Không chạy lại C-RPC/Unconfirmed/DB-lock matrix; C-SSE được giữ trong dedicated target do A/B cùng fixture executable. Không full suite, Remote CI, commit/push hoặc cài CLI.

## Production/live decision

| Phạm vi | R8 |
| --- | --- |
| A tool-chain + statement + lifecycle offline | PASS qua production handler/hooks với provider test-only |
| B stage/readback/disk/receipt native lifecycle offline | PASS |
| Range/checksum/project/invocation negative tests | PASS trong phạm vi trên |
| Binary production build | PASS |
| Production preflight thiếu key | PASS, không gọi provider |
| Production binary live A/B/C | NOT RUN / NOT VERIFIED |
| Remote CI / full-suite | NOT RUN |

Dedicated executable là artifact cfg(test), không phải binary production đang gọi gateway. A dùng handler native qua API host, không inject production endpoint bằng env; B/C đi qua CLI parser/dispatch như cũ. Không chuyển loopback PASS thành provider live PASS.

Preflight chạy binary workspace thật, thiếu key/config-file fail-closed và collector không công nhận completion; chưa chạy mới toàn matrix route/protocol/binding/owner/deadline. Không claim preflight bằng live acceptance.

Fixture/root/schema/actor của offline được tạo riêng và cleanup await bằng owner, kể cả assertion panic. Root dưới .forgerust/tmp, actor active/Admin; không dùng project 10 hoặc ghi fixture vào schema ứng dụng. Không direct SQL seed symbol/graph. Không kill query/worker khác hoặc cleanup schema wildcard.

Live provider request R8: 0. Usage/cost live: NOT OBSERVED. Không đọc/probe gateway credentials/model. Theo mục 5 plan R8, live chỉ sau duyệt riêng gateway/model /v1/messages, fixture/request/tool data, artifact, max tokens, timeout/request cap gồm continuation/total budget; không retry. /v1/responses-only là BLOCKED: protocol mismatch ngoài N6.

**Có thể nghiệm thu phạm vi offline R8. N6 vẫn PARTIAL vì live A/B/C chưa được thực hiện trên binary production với đủ evidence.**

## Artifact, source và phương pháp

HEAD: 303bdf1ff7fd5f18fccfe567e387b5e234fa5641; dirty/untracked source được giữ nguyên.

- target/debug/forgerust SHA-256: dc80af0bbf7dcbd88f8a425c9a91c125128f793e24794d0ba8fd58dd69613130
- target/debug/build/forgerust/ba01c10d52077775/out/native_cli_offline-ba01c10d52077775 SHA-256: 628342fef44e6845828890826ec7416ac4e2b0bd43302df8bd2a8dcca8e02f2c
- revision-8-source-manifest.json: 52 modified/untracked source/test/Cargo paths so với HEAD, gồm work có trước. Source SHA lấy qua FileService sau format; artifact đo lại bằng sha256sum sau build.
- Redacted config inventory chỉ là policy: Anthropic Messages/API version hiện hành; live runtime config/binding/credentials NOT LOADED. Không hash secret hoặc dump environment.
- Dùng code_search(include_related=true) và code_read SHA cho child fixture, negative real-chain, FileRead excerpt/test. Index acceptance.rs còn stale, code_read trả stale_index; dùng file_read hẹp kèm SHA thực để đọc/verify helper, không coi index cũ là evidence source hiện hành. Ghi rõ fallback.
- Edits R8 qua FileService/MCP workspace; format/build bằng Cargo. Không sửa file plan hoặc báo cáo R7.

## Hướng dẫn code cho Revision 9

Chi tiết: [Revision 9 — chuẩn bị nghiệm thu trên binary production](revision-9.md). Giữ kết quả A/B/C-SSE offline của R8 đúng phạm vi; không lặp lại sửa `RangeMismatch` hoặc dùng preflight thiếu key làm bằng chứng live.

1. **A:** Truy vết cách binary production gọi `verify_native` với `ReadContract` do host tin cậy tạo và cách collector nhận verdict bounded. Nhánh CLI thường không tự trở thành nhánh verifier. Giữ chính xác range `[2,2]` one-based inclusive, fixture hai dòng, checksum và guard `truncated=false` theo pagination toàn file. Không dùng stdout hash thay verdict.
2. **B:** Xác định đường host đăng ký `EntryReceipt` trước close và thu kết quả sau close trên binary production, không dựa hook `cfg(test)`. Phải có staged readback, entry tồn tại trước close, `Absent` sau owner discard và disk snapshot qua FileService không đổi. Không expose overlay/commit cho model; không quy lỗi quan sát thành `Absent`.
3. **C:** Chuẩn bị collector nhận delta thật rồi signal đúng child sở hữu; yêu cầu cancel/revoke trước drain theo lifecycle và receipt đúng invocation nếu có RPC cần bằng chứng. Không gộp C-RPC offline vào C-SSE live; thiếu bằng chứng giữ `Unconfirmed`.
4. **Gate:** Nếu đường production cho A/B chưa có cách triển khai an toàn trong host boundary, báo `BLOCKED` theo ca, không mở debug route/nới quyền. Pin binary SHA, source/config redacted manifest và fixture disposable. Chỉ chuẩn bị hồ sơ duyệt; không gọi live cho đến khi operator duyệt artifact, gateway/model, payload synthetic, timeout/request/token cap và budget. Giữ `/v1/messages`, không retry, không đổi ACP.
5. **Validation:** Chỉ chạy test hẹp cho code thay đổi và preflight không mạng; báo riêng offline, production preflight và live. N6 vẫn `PARTIAL` cho đến khi có đủ live evidence A/B/C.
