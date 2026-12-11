//! Test terminal projection isolation, bounds and review state without touching payloads.
//! Test cách ly projection terminal, giới hạn và state review không đổi payload.

/// Exercise projection between production staging and durable commit without changing bytes.
/// Chạy projection giữa staging production và durable commit, không đổi bytes.
#[tokio::test]
async fn production_staging_render_commit_and_discard_preserve_bytes() {
    use forgerust::modules::files::checksum;
    use forgerust::modules::tools::edit_overlay::EditWorkspace;
    let mut f = support::Fixture::isolated().await;
    let root = support::test_tmp_root("phase5-display");
    let id = f.project(&root).await;
    let workspace = EditWorkspace::new();
    let binding = workspace.begin(id);
    for path in ["src/preview.rs", "docs/preview.md"] {
        let source = (0..128)
            .map(|i| format!("// fixture line {i}\n"))
            .collect::<String>();
        let status = workspace
            .write_file(
                &f.state.files,
                id,
                &binding,
                path,
                source.as_bytes().to_vec(),
                None,
            )
            .await
            .unwrap();
        let event = fixture(&source, path);
        let mut viewer = Viewer::new(project(&event, Visibility::ApprovedContent));
        viewer.handle(Action::Toggle);
        viewer.handle(Action::Diff);
        assert!(viewer.handle(Action::Confirm));
        assert_eq!(workspace.status(id, &binding).unwrap(), status);
        assert_eq!(event.content.unwrap().as_bytes(), source.as_bytes());
    }
    workspace
        .commit(&f.state.files, id, &binding)
        .await
        .unwrap();
    for path in ["src/preview.rs", "docs/preview.md"] {
        let source = (0..128)
            .map(|i| format!("// fixture line {i}\n"))
            .collect::<String>();
        let file = f.state.files.read_file(id, path).await.unwrap();
        assert_eq!(file.content, source.as_bytes());
        assert_eq!(file.checksum, checksum::calculate(source.as_bytes()));
    }
    let discard = workspace.begin(id);
    workspace
        .write_file(
            &f.state.files,
            id,
            &discard,
            "discard.md",
            b"never written".to_vec(),
            None,
        )
        .await
        .unwrap();
    workspace.discard(id, &discard).unwrap();
    assert!(f.state.files.read_file(id, "discard.md").await.is_err());
    f.state.files.remove_project_root(id).await.unwrap();
    f.cleanup().await;
}

#[path = "support/mcp_http.rs"]
mod support;

use forgerust::cli::tool_display::{
    Action, Mode, Operation, Stage, ToolEvent, Viewer, Visibility, project,
};

/// Construct immutable trusted fixture metadata independently of the payload extension.
/// Tạo metadata fixture tin cậy bất biến, độc lập extension payload.
fn fixture<'a>(content: &'a str, path: &'a str) -> ToolEvent<'a> {
    ToolEvent {
        operation: Operation::Write,
        stage: Stage::Staged,
        path: Some(path),
        content: Some(content),
        diff: Some("-old\n+new"),
        line_range: None,
        matches: None,
        upstream_truncated: false,
        binding: (1, 1),
    }
}

/// Rust and Markdown previews have equal logical-line counts and preserve input bytes.
/// Preview Rust và Markdown có cùng số dòng logic, giữ nguyên bytes input.
#[test]
fn extension_independent_preview_and_payload_integrity() {
    let source = (0..128).map(|i| format!("line {i}\n")).collect::<String>();
    for path in ["src/test.rs", "docs/test.md", "data.json"] {
        let input = fixture(&source, path);
        let before = source.clone();
        let view = project(&input, Visibility::ApprovedContent);
        assert_eq!(view.preview.len(), 3);
        assert_eq!(view.hidden_lines, Some(125));
        let mut viewer = Viewer::new(view);
        for action in [
            Action::Toggle,
            Action::Down,
            Action::Diff,
            Action::Confirm,
            Action::Close,
        ] {
            viewer.handle(action);
        }
        assert_eq!(source, before);
        assert_eq!(input.content, Some(before.as_str()));
    }
}

/// Count empty/final/CRLF logical lines without inventing a trailing empty line.
/// Đếm dòng logic rỗng/cuối/CRLF, không tạo thêm dòng rỗng cuối.
#[test]
fn logical_lines_are_exact() {
    for (input, total) in [
        ("", 0),
        ("one", 1),
        ("one\n", 1),
        ("a\r\nb\r\nc\r\n", 3),
        ("a\nb\nc\nd\n", 4),
    ] {
        let view = project(&fixture(input, "test.md"), Visibility::ApprovedContent);
        assert_eq!(view.preview.len(), total.min(3));
        assert_eq!(view.hidden_lines, Some(total.saturating_sub(3)));
    }
}

/// Escape controls and bound wide Unicode, post-sanitization bytes and huge single lines.
/// Escape control và giới hạn Unicode rộng, byte sau làm sạch và dòng đơn rất dài.
#[test]
fn unicode_control_and_byte_bounds() {
    for text in [
        "界".repeat(9000),
        "😀".repeat(9000),
        "\u{1b}]52;clipboard\u{7}\r\u{202e}".repeat(9000),
    ] {
        let view = project(&fixture(&text, "test.rs"), Visibility::ApprovedContent);
        assert!(view.clipped);
        assert_eq!(
            view.hidden_lines,
            Some(0),
            "long line does not hide extra logical lines"
        );
        assert!(view.preview.iter().map(String::len).sum::<usize>() <= 512);
        for line in &view.preview {
            assert!(unicode_width::UnicodeWidthStr::width(line.as_str()) <= 120);
            assert!(!line.chars().any(|c| c.is_control() || c == '\u{202e}'));
        }
    }
}

/// Hide sensitive/unclassified payloads and reject metadata escape paths even in expanded views.
/// Ẩn payload nhạy cảm/chưa phân loại và từ chối path escape kể cả view mở rộng.
#[test]
fn metadata_stream_and_unknown_are_fail_closed() {
    for (stage, operation, visibility) in [
        (Stage::Staged, Operation::Write, Visibility::MetadataOnly),
        (
            Stage::Receiving,
            Operation::Write,
            Visibility::ApprovedContent,
        ),
        (Stage::Failed, Operation::Read, Visibility::ApprovedContent),
        (
            Stage::Complete,
            Operation::Unknown,
            Visibility::ApprovedContent,
        ),
        (Stage::Staged, Operation::Edit, Visibility::ApprovedContent),
        (
            Stage::Staged,
            Operation::Delete,
            Visibility::ApprovedContent,
        ),
        (Stage::Staged, Operation::Patch, Visibility::ApprovedContent),
    ] {
        let mut input = fixture("FAKE_TOKEN_SECRET", "/root/secret\u{1b}]0;spoof\u{7}");
        input.stage = stage;
        input.operation = operation;
        let mut viewer = Viewer::new(project(&input, visibility));
        viewer.handle(Action::Toggle);
        let text = viewer.render(120, 20, false, true);
        assert!(!text.contains("FAKE_TOKEN_SECRET"));
        assert!(!text.contains("/root/secret"));
        assert!(!text.contains('\u{1b}'));
    }
}

/// Invalidate expanded data across bindings and block confirm until a new event is loaded.
/// Vô hiệu dữ liệu mở rộng khi binding đổi, chặn confirm đến lúc load event mới.
#[test]
fn stale_and_streaming_block_review() {
    let mut viewer = Viewer::new(project(
        &fixture("review body", "test.rs"),
        Visibility::ApprovedContent,
    ));
    viewer.handle(Action::Toggle);
    assert!(
        viewer.handle(Action::Confirm),
        "intent only; no commit is executed"
    );
    viewer.invalidate((2, 1));
    assert!(viewer.mode == Mode::Stale);
    assert!(!viewer.handle(Action::Confirm));
    let out = viewer.render(80, 10, false, true);
    assert!(out.contains("stale"));
    assert!(!out.contains("review body"));
    let mut event = fixture("FRAGMENT_SECRET", "test.rs");
    event.stage = Stage::Receiving;
    let mut receiving = Viewer::new(project(&event, Visibility::ApprovedContent));
    receiving.handle(Action::Toggle);
    assert!(receiving.mode == Mode::Collapsed);
    assert!(!receiving.handle(Action::Confirm));
}

/// Reflow and scroll safe retained data while machine output remains empty.
/// Reflow và cuộn dữ liệu an toàn đã giữ, output machine vẫn rỗng.
#[test]
fn keys_resize_diff_and_machine_channels() {
    let source = (0..100)
        .map(|i| format!("line {i} extended text\n"))
        .collect::<String>();
    let mut viewer = Viewer::new(project(
        &fixture(&source, "test.rs"),
        Visibility::ApprovedContent,
    ));
    assert!(!viewer.render(80, 20, false, false).contains('\u{1b}'));
    viewer.handle(Action::Toggle);
    let initial = viewer.render(80, 3, false, true);
    viewer.handle(Action::PageDown);
    assert_ne!(initial, viewer.render(80, 3, false, true));
    viewer.handle(Action::PageUp);
    viewer.handle(Action::Up);
    assert_eq!(initial, viewer.render(80, 3, false, true));
    assert_ne!(initial, viewer.render(8, 3, false, true));
    viewer.handle(Action::Diff);
    assert!(viewer.render(80, 10, false, true).contains("+new"));
    viewer.handle(Action::Collapse);
    assert!(viewer.mode == Mode::Collapsed);
    assert!(viewer.render(80, 10, true, true).is_empty());
    viewer.handle(Action::Close);
    assert!(viewer.render(80, 10, false, true).is_empty());
}

/// Keep upstream truncation distinct from preview omission and disk commit distinct from staging.
/// Phân biệt tool truncate với preview ẩn và disk commit với staging.
#[test]
fn truncation_and_stage_metadata_are_distinct() {
    let mut input = fixture("a\nb\nc\nd", "test.rs");
    input.upstream_truncated = true;
    input.line_range = Some((10, 13));
    input.operation = Operation::Read;
    let mut viewer = Viewer::new(project(&input, Visibility::ApprovedContent));
    let text = viewer.render(240, 10, false, false);
    assert!(text.contains("tool result truncated") && text.contains("excerpt"));
    assert!(text.contains("còn 1 dòng trong kết quả này"));
    input.operation = Operation::Commit;
    input.stage = Stage::PostProcessingPending;
    let view = project(&input, Visibility::ApprovedContent);
    assert!(
        view.summary
            .contains("disk committed — post-processing pending")
    );
    assert!(view.preview.is_empty());
}
