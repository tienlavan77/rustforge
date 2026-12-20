# Native Agent — Phase N0, Revision 1 Report

Ngày / Date: 2026-12-12.
Trạng thái / Status: **N0 PASS — baseline offline được xác định; có thể bàn giao N1.**
Nguồn: [revision-1.md](revision-1.md), SHA-256 `a0c295dc3a32bbcde8ddca1e65bd17e81f573cd4cc09f071d555900d1ee9f1b0`.

## Tóm tắt trước khi lập báo cáo / Prior status

Chưa có `revision-1-rp.md` trong thư mục phase N0; đây là báo cáo đầu tiên. File yêu cầu thực tế nằm ở `docs/navtive-agent/phase-N0/revision-1.md`, trong khi đường dẫn user nêu là `docs/native-agent/phase-N0/revision-1.md`. Đã đọc đúng file hiện có và plan chung tại `docs/native-agent/plan.md`; không đổi tên hoặc tạo bản sao kế hoạch.

The N0 revision report did not exist; this is its initial report. The actual revision directory is spelled `navtive-agent`; the shared plan is under `native-agent`.

Báo cáo ACP hiện tại giữ Phase 1 **PARTIAL**: Codex đã có live/remote evidence lịch sử, Claude version/discovery guard fail-closed đã triển khai nhưng Claude contract/live/discovery đầy đủ chưa được nghiệm thu. Full local trước đây 416/0/4 và Remote CI SHA `07cb04276cd5d7a075012bbf2f44765addbefea8` là bằng chứng lịch sử, không phải kết quả N0 mới. N0 không nâng trạng thái acceptance ACP.

The ACP workstream remains PARTIAL. Prior local/live/remote evidence is historical and is not reused as validation of this dirty working tree.

## Phạm vi đã thực hiện / Scope performed

N0 chỉ kiểm kê routing, xác minh checksum và chạy regression offline. Không sửa source, tests, workflow, CLI/config, behavior ACP hoặc native provider; không cài adapter, gửi prompt live, commit/push hay chạy Remote CI trong lượt N0. Không chạy formatter ở chế độ ghi file.

N0 only inventories routing, verifies checksums, and executes offline regression. No implementation/configuration change or live prompt was made.

Plan chung mới nhất ưu tiên native Anthropic trước; native OpenAI/Codex để sau. Chưa thêm interface/backend native ở N0.

## Baseline Git và toolchain / Git and toolchain baseline

- Branch: `ci/phase3-search-validation`.
- HEAD: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`.
- Đây là **HEAD + dirty working tree + untracked source/test**, không phải nghiệm thu source chỉ tại HEAD.
- Staged: không có; các mục ` M` dưới đây là unstaged.
- Không stash/reset/checkout; source tồn tại trước lượt chạy được giữ nguyên.
- rustc: `1.100.0 (0ef1bc386 2026-11-09)`.
- cargo: `1.100.0 (3acc79c0c 2026-11-05)`.
- Node: `v26.12.1`; bubblewrap: `0.12.0`; Python: `3.15.2`.

Git status trước test và sau test giống hệt nhau, trước khi tạo report này:

~~~text
 M docs/agent-acp/phase-1/report.md
 M src/cli/commands/agent.rs
 M src/cli/commands/agent_runner.rs
 M src/cli/commands/mod.rs
 M tests/agent_acp.rs
 M tests/agent_runner_live.rs
?? .forgerust/edit-transactions/
?? docs/agent-acp/phase-1/audit.md
?? docs/agent-acp/phase-1/revision-11.md
?? docs/agent-acp/phase-1/revision-12.md
?? docs/agent-acp/phase-1/revision-13.md
?? docs/native-agent/
?? docs/navtive-agent/
?? src/cli/commands/agent_contract.rs
?? tests/agent_claude_contract.rs
?? tests/support/agent_pty.py
~~~

Các file source/test untracked tham gia build gồm `agent_contract.rs`, `agent_claude_contract.rs` và helper `agent_pty.py`; đã đưa vào manifest. Các runtime artifacts `.forgerust/edit-transactions/` không được stage hoặc commit.

## Kiểm kê routing và boundary / Routing and boundary inventory

| Thành phần / Component | Contract đối chiếu / Observed contract |
| --- | --- |
| CLI parser | AgentCommand chỉ allowlist `codex`, `claude`; chưa nhận `native-anthropic`. |
| Dispatcher | Agent command gọi `agent::execute`; bridge riêng gọi `agent_session::run_bridge`. |
| Codex ACP | Executable absolute từ FORGERUST_CODEX_ACP; isolated runner yêu cầu runtime/profile/node và pinned version; không fallback native. |
| Claude ACP | Mapping FORGERUST_CLAUDE_ACP giữ nguyên. Khi có FORGERUST_CLAUDE_CODE, probe executable thật; discovery policy vẫn reject khi evidence=false. Đây chưa phải runner Claude usable. |
| Version/discovery | Claude minimum 2.1.328; marker không cấp quyền. Policy setting sources rỗng, external MCP/hooks/plugins=false; giữ fail-closed. |
| ACP transport | Protocol 1, bounded frames/prompt, request/session correlation, text flush/filter, end_turn success, cancel và cleanup. |
| Runner/namespace | AgentRunner, bubblewrap, private scratch, namespace relay; broker giữ credential phía host. |
| Broker | Chỉ fixed gateway routes và MCP endpoint host chọn; framing/header/body/response bounds, không arbitrary proxy. |
| MCP session/catalog | BoundMcpSession token/session/project-bound; kiểm tra catalog read-only/staged, readiness và no implicit commit. |
| FileService | Scratch/runtime bootstrap và project file operations giữ boundary hiện tại; model không có quyền filesystem trực tiếp. |

Đã dùng `code_search(include_related=true) -> code_read(expected_sha256)` cho routing, transport, policy, runner, session/catalog, FileService và A/B isolation test. Related arrays trả rỗng ở các truy vấn đã dùng; không suy thêm caller/test graph từ đó.

Broker/namespace Python không có indexed symbol kết quả; `prepare_codex_from_profile` không có exact indexed method. Đọc fallback qua FileService `file_read` đúng path/range/checksum (runner lines 63–195; namespace 1–95; broker 1–180; scratch 1–127). Không claim Python/helper method có symbol graph evidence.

## Prerequisite và tài nguyên test / Prerequisites and owned resources

- MariaDB local TCP qua 127.0.0.1, dùng tài khoản test đã được operator cấp quyền từ trước. Credential chỉ nằm trong process environment; không ghi vào report.
- Tạo một base schema UUID riêng với prefix `forgerust_mcp_test_n0_`, exit **0**. DATABASE_URL, FORGERUST_DATABASE_URL và FORGERUST_MCP_TEST_DATABASE_URL của test process đều trỏ base disposable đó.
- Fixture::isolated tự tạo schema UUID riêng, migrate và cleanup từng fixture; không ghi/xóa database nghiệp vụ.
- Python/bubblewrap có trên máy; namespace/broker unit tests đã thực thi và PASS, không tắt isolation.
- TMPDIR và log của lượt chạy đặt trong `.forgerust/tmp/native-n0-a80e680f4d3941e695020f2807f19beb/`.
- Drop đúng base schema do lượt N0 sở hữu trong finally: exit **0**; không xóa database theo wildcard/prefix.
- Không đọc credential store và không chạy model request.

## Validation offline mới / Fresh offline validation

Các lệnh Cargo check/test dưới đây đều đặt `CARGO_INCREMENTAL=0`; tests chạy `--test-threads=1`. Đây là từng targeted run riêng, không cộng thành full all-target aggregate.

| Lệnh / Command | Exit | Passed | Failed | Ignored |
| --- | --- | --- | --- | --- |
| cargo fmt --all --check | 0 | N/A | N/A | N/A |
| git diff --check | 0 | N/A | N/A | N/A |
| cargo check --all-targets | 0 | N/A | N/A | N/A |
| cargo test --lib agent -- --test-threads=1 | 0 | 17 | 0 | 0 |
| cargo test --test agent_acp -- --test-threads=1 | 0 | 1 | 0 | 0 |
| cargo test --test agent_mcp -- --test-threads=1 | 0 | 7 | 0 | 0 |
| cargo test --test agent_runner_live -- --test-threads=1 | 0 | 0 | 0 | 2 |
| cargo test --test agent_claude_contract -- --test-threads=1 | 0 | 1 | 0 | 1 |
| cargo test --test file_read -- --test-threads=1 | 0 | 2 | 0 | 0 |

Existing warnings ở check/build không được sửa để bảo toàn baseline. Không dùng `--ignored` hoặc `--include-ignored`.

Ignored giữ nguyên:

1. `codex_upstream_live_completion_mcp_and_cancel`: cần explicit live consent và pinned runtime/profile.
2. `codex_cli_real_pty_ctrl_c`: cần live consent và runtime/profile; N0 không gửi model request.
3. `claude_actual_version_admission`: opt-in operator-selected executable; N0 không chạy probe opt-in.

Scope of evidence:

- CLI integration: missing configuration, relative path, unverified profile refusal cho cả codex/claude; stdout không lộ sentinel.
- Agent unit: frame/session/identity/error handling, delta-before-final, cancellation, permission single-use, broker/namespace/profile boundaries và detached fixture cleanup.
- MCP integration: endpoint/token negative matrix, A/B project isolation, MCP declarations, readiness và staged no-implicit-commit.
- FileRead integration: disk/overlay guards, bounded excerpt và MCP production path.
- Claude forged-marker denial PASS; không suy từ đó rằng upstream Claude handshake/tool/stream/cancel đã hoạt động.
- Real model/Claude discovery/host UI approval/host-wide reap: **NOT VERIFIED trong N0**.
- Full serial all-target regression: **NOT RUN ở N0**; vẫn là gate riêng của plan khi source native thay đổi.
- Remote CI mới: **NOT RUN**, đúng scope N0; CI cũ chỉ áp dụng SHA cũ.

## Manifest checksum trước/sau / Before-after checksum manifest

Đối chiếu **340 file** trong src, tests, Cargo.toml/lock, .cargo, .github/workflows, migrations, scripts, gồm cả untracked source/test: **0 checksum thay đổi**, danh sách file và HEAD không đổi. Manifest tổng SHA-256 được tính bằng read-only local checksum utility; checksum các file liên quan bên dưới cũng được đối chiếu qua FileService reads. Không mutate file để lấy checksum.

The pre/post read-only manifest covers 340 build/source/test/config files, including untracked sources. No file content, file set, HEAD, or pre-report Git status changed.

Danh sách chính / Relevant file inventory (SHA-256 trước = sau):

| Path | SHA-256 |
| --- | --- |
| `src/cli/command.rs` | `564139c9885886723e3320782d1a1e3bed23d83581f7b55ee7de2108257f4902` |
| `src/cli/dispatcher.rs` | `5965444f3b9d988b91ef661357a942c08729f3999df74afd15536a5f35e6bff0` |
| `src/cli/commands/mod.rs` | `8be3d5ad6241fb52fa1de31c0cfb632bb96b40df6259d44f083f3ce0a0b4f7dd` |
| `src/cli/commands/agent.rs` | `786f63a92198d3fa4803d33b0244d027d25258b61cbb9b1cd895cc43d30bc810` |
| `src/cli/commands/agent_contract.rs` | `8c4bac9791f21f2a65279649ce1a7110a56a4b5367adbc1233708134132b3834` |
| `src/cli/commands/agent_tests.rs` | `86d332d435a5d7aecb8da4f410500a5150b2e1a04c744031c0841bfa0bc1e35d` |
| `src/cli/commands/agent_runner.rs` | `4423fbd2c29623d9c85049ceca7708f3d9e78d32ae4e3b50fae9182cf3016b9c` |
| `src/cli/commands/agent_broker.py` | `d02cd84de805d56a5a020f60d2d26dc386f99d79fb0c73224df68383fbecb0ba` |
| `src/cli/commands/agent_namespace.py` | `6fe7186690558295c838520cfda3bd816114ffb333c42c428cc0cff41183f9de` |
| `src/modules/mcp/agent_session.rs` | `484be6c7e61240d283705e10a2a5518bf44a547fcae417f02ac702b585fae035` |
| `src/modules/files/agent_workspace.rs` | `d808a2f0bafb97c053ee14c4c7b4925f6715b50d8e2c111c7154f52f319ede5c` |
| `src/modules/files/service.rs` | `29743bb0be3f3f80c85143bec104fd03b1cc21ee4963fd2c7bd71275860c5023` |
| `tests/agent_acp.rs` | `4cbabb4714df19a0c7787b77bfdaf6f15490ee4f7f9e4e6a0e71546b834e9900` |
| `tests/agent_mcp.rs` | `27f9e0ad4f961e9ff4f338ac308cba8d8ebfc63efb4c9c2b38a8d9e4f9cfc4bc` |
| `tests/agent_runner_live.rs` | `f6b3433e4447c7b0500bb1bc3d83b76c8fdbde45588f0d357aa68e15c3cecf86` |
| `tests/agent_claude_contract.rs` | `56f20230016bd0a538534adc22fcec866c7a900b363bef3f3e5a0b8e204415e0` |
| `tests/file_read.rs` | `6717ae895ec5bf07ea4863c478f892ed82575172dd67108866ac793aa18e0c85` |
| `tests/support/mcp_http.rs` | `5a43114abcc615e4e32d10ebffd23e5b884a112f416cc1ad20b6f2fa4c59a5f4` |
| `tests/support/agent_pty.py` | `b2282218d8fb2956de468d35b1085c4392a31529496fc60bc988daac88d8c309` |
| `Cargo.toml` | `1a038181844fc10fe15a4a07ef0167d6da57b4d05ed28fa5b9c5b7cf577aab23` |
| `Cargo.lock` | `29fcf45f3936f0a8ab901d8c6fbf99dfc0834eaf1f1099ea819085e18f338fcc` |
| `.github/workflows/agent-acp.yml` | `a500059c38cea7f16ed323edcee78a7b03cc285f466a841632f75ee957aacdce` |

## Kết luận và bàn giao N1 / Conclusion and N1 handoff

**N0 PASS**: baseline nhận diện đầy đủ, các gate offline bắt buộc exit 0, routing được đối chiếu và source/test/config giữ nguyên. Report được tạo qua MCP EditWorkspace/FileService sau khi snapshot hậu kiểm; thay đổi docs này không làm source baseline thành clean tree.

N1 có thể dùng manifest này để so sánh khi thêm shared native contracts. Giữ nguyên hai ACP backend; native-anthropic phải là routing độc lập, không fallback hai chiều và không truyền native API credential vào ACP subprocess.

ACP Phase 1 vẫn **PARTIAL** theo evidence hiện có; N0 PASS không đồng nghĩa Claude integrated/live/discovery PASS, và không thay thế full regression/Remote CI cho source native tương lai.
