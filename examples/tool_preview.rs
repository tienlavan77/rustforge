//! Interactive fixture client for the independent ForgeRust terminal renderer.
//! Client fixture tương tác cho renderer terminal ForgeRust độc lập.

use crossterm::{
    cursor,
    event::{self, Event, KeyCode},
    execute,
    terminal::{self, ClearType},
};
use forgerust::cli::tool_display::{
    Action, Operation, Stage, ToolEvent, Viewer, Visibility, project,
};
use std::io::{self, IsTerminal, Write};

/// Restore terminal state even when event processing returns an error.
/// Khôi phục state terminal kể cả khi xử lý event trả lỗi.
struct TerminalGuard;
impl Drop for TerminalGuard {
    /// Release raw mode and alternate screen without panicking during cleanup.
    /// Thoát raw mode và alternate screen, không panic lúc cleanup.
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(io::stdout(), cursor::Show, terminal::LeaveAlternateScreen);
    }
}

/// Render approved synthetic text only; this client never calls project mutation tools.
/// Chỉ render text giả lập đã được phép; client không gọi mutation tool của project.
fn main() -> io::Result<()> {
    let source = (1..=128)
        .map(|i| format!("Fixture line {i}\n"))
        .collect::<String>();
    let args: Vec<String> = std::env::args().collect();
    let receiving = args.iter().any(|a| a == "--receiving");
    let event = ToolEvent {
        operation: Operation::Write,
        stage: if receiving {
            Stage::Receiving
        } else {
            Stage::Staged
        },
        path: Some("fixtures/preview.md"),
        content: Some(&source),
        diff: Some("--- a/preview.md\n+++ b/preview.md\n@@ -1 +1 @@\n-old\n+new"),
        line_range: None,
        matches: None,
        upstream_truncated: false,
        binding: (1, 1),
    };
    let mut viewer = Viewer::new(project(&event, Visibility::ApprovedContent));
    let machine = args.iter().any(|a| a == "--machine");
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal() && !machine;
    if !interactive {
        print!("{}", viewer.render(120, 20, machine, false));
        return Ok(());
    }
    terminal::enable_raw_mode()?;
    let _guard = TerminalGuard;
    execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
    loop {
        let (width, height) = terminal::size()?;
        execute!(
            io::stdout(),
            cursor::MoveTo(0, 0),
            terminal::Clear(ClearType::All)
        )?;
        let text = viewer.render(
            width as usize,
            (height as usize).saturating_sub(5),
            false,
            true,
        );
        write!(io::stdout(), "{}", text.replace('\n', "\r\n"))?;
        io::stdout().flush()?;
        match event::read()? {
            Event::Key(key) => {
                let action = match key.code {
                    KeyCode::Char('v') | KeyCode::Enter => Some(Action::Toggle),
                    KeyCode::Esc => Some(Action::Collapse),
                    KeyCode::Up => Some(Action::Up),
                    KeyCode::Down => Some(Action::Down),
                    KeyCode::PageUp => Some(Action::PageUp),
                    KeyCode::PageDown => Some(Action::PageDown),
                    KeyCode::Char('d') => Some(Action::Diff),
                    KeyCode::Char('c') => Some(Action::Confirm),
                    KeyCode::Char('s') => {
                        viewer.invalidate((1, 2));
                        None
                    }
                    KeyCode::Char('q') => break,
                    _ => None,
                };
                if let Some(action) = action
                    && viewer.handle(action)
                {
                    // This is a review intent, with no mutation callback in the fixture client.
                    // Đây là ý định review; client fixture không có callback mutation.
                    write!(
                        io::stdout(),
                        "\r\nConfirmation requested — no commit performed"
                    )?;
                    io::stdout().flush()?;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
            }
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
    Ok(())
}
