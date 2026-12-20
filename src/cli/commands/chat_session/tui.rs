//! Retained-state terminal UI for interactive chat.
//! Giao diện terminal giữ state cho chat tương tác.

use std::{
    io::{self, IsTerminal, Stdout, Write},
    time::Instant,
};

use crossterm::{
    cursor::{MoveTo, Show},
    event::{DisableMouseCapture, EnableMouseCapture, MouseEvent, MouseEventKind},
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Alignment, Margin, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Text},
    widgets::{Block, Borders, Paragraph},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Retained chat state and the only terminal renderer for interactive chat.
/// State chat giữ lại và renderer duy nhất của terminal chat tương tác.
pub(super) struct ChatTui {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    history: Vec<String>,
    composer: String,
    cursor: usize,
    viewport: TranscriptViewport,
    mouse_capture: bool,
    native_copy: bool,
    agent_name: String,
    session_id: String,
    working_since: Option<Instant>,
    working_frame: usize,
    working_detail: Option<String>,
    tool_entries: std::collections::HashMap<String, usize>,
}

#[derive(Default)]
struct TranscriptViewport {
    area: Rect,
    top: Option<usize>,
    last_top: usize,
    width: u16,
    wrapped_entries: usize,
    rows: Vec<String>,
}

impl TranscriptViewport {
    /// Scroll only over the transcript; reaching the bottom resumes following new output.
    /// Chỉ cuộn trên vùng hội thoại; cuộn tới cuối sẽ theo dõi tiếp nội dung mới.
    fn mouse(&mut self, event: MouseEvent) -> bool {
        if !self.area.contains(Position::new(event.column, event.row)) {
            return false;
        }
        let top = self.top.unwrap_or(self.last_top);
        let next = match event.kind {
            MouseEventKind::ScrollUp => top.saturating_sub(3),
            MouseEventKind::ScrollDown => top.saturating_add(3).min(self.last_top),
            _ => return false,
        };
        self.top = (next < self.last_top).then_some(next);
        next != top
    }

    /// Wrap only appended entries unless the content width changes.
    /// Chỉ ngắt dòng nội dung mới, trừ khi độ rộng hiển thị thay đổi.
    fn visible_rows<'a>(&'a mut self, history: &[String], area: Rect, width: u16) -> Text<'a> {
        self.area = area;
        if area.is_empty() || width == 0 {
            return Text::default();
        }
        if self.width != width {
            self.width = width;
            self.wrapped_entries = 0;
            self.rows.clear();
        }
        for entry in &history[self.wrapped_entries..] {
            for line in entry.split('\n') {
                wrap_transcript_line(&line.replace('\t', "    "), width.into(), &mut self.rows);
            }
        }
        self.wrapped_entries = history.len();
        let height = usize::from(area.height);
        self.last_top = self.rows.len().saturating_sub(height);
        self.top = self.top.filter(|top| *top < self.last_top);
        let start = self.top.unwrap_or(self.last_top);
        Text::from(
            self.rows[start..]
                .iter()
                .take(height)
                .map(|row| Line::from(row.as_str()))
                .collect::<Vec<_>>(),
        )
    }
}

fn layout_transcript(history: &[String], width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for entry in history {
        for line in entry.split('\n') {
            wrap_transcript_line(&line.replace('\t', "    "), width, &mut rows);
        }
    }
    rows
}

fn wrap_transcript_line(mut line: &str, width: usize, rows: &mut Vec<String>) {
    if line.is_empty() {
        rows.push(String::new());
        return;
    }
    while !line.is_empty() {
        let mut used = 0;
        let mut end = 0;
        let mut break_at = None;
        let mut in_space = true; // Leading indentation is not a word break.
        for (offset, grapheme) in line.grapheme_indices(true) {
            let space = grapheme.chars().all(char::is_whitespace);
            if space && !in_space {
                break_at = Some(offset);
            }
            let cells = grapheme.width();
            if used + cells > width {
                break;
            }
            used += cells;
            end = offset + grapheme.len();
            in_space = space;
        }
        if end == line.len() {
            rows.push(line.to_owned());
            break;
        }
        if let Some(offset) = break_at.filter(|offset| *offset > 0) {
            rows.push(line[..offset].to_owned());
            line = line[offset..].trim_start_matches(char::is_whitespace);
        } else if end > 0 {
            rows.push(line[..end].to_owned());
            line = &line[end..];
        } else if let Some(grapheme) = line.graphemes(true).next() {
            // A double-width grapheme cannot fit a one-column terminal.
            rows.push("�".to_owned());
            line = &line[grapheme.len()..];
        }
    }
}

impl ChatTui {
    /// Enter the alternate screen and restore it if initialization fails.
    /// Vào alternate screen và khôi phục nếu khởi tạo thất bại.
    pub(super) fn enter() -> super::Result<Option<Self>> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Ok(None);
        }
        enable_raw_mode()?;
        let setup = (|| -> io::Result<Self> {
            execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
            let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
            terminal.clear()?;
            Ok(Self {
                terminal,
                history: Vec::new(),
                composer: String::new(),
                cursor: 0,
                viewport: TranscriptViewport::default(),
                mouse_capture: true,
                native_copy: false,
                agent_name: String::new(),
                session_id: String::new(),
                working_since: None,
                working_frame: 0,
                working_detail: None,
                tool_entries: Default::default(),
            })
        })();
        match setup {
            Ok(ui) => Ok(Some(ui)),
            Err(error) => {
                restore_terminal();
                Err(error.into())
            }
        }
    }

    /// Add a sanitized transcript entry without drawing or moving the viewport.
    /// Thêm mục hội thoại đã lọc mà không vẽ hay di chuyển vùng xem.
    pub(super) fn push(&mut self, text: impl AsRef<str>) {
        self.history.push(super::safe_chat_text(text.as_ref()));
    }

    /// Replace the correlated tool block while preserving intervening messages.
    /// Thay block tool đúng correlation, giữ nguyên các tin nhắn xen giữa.
    pub(super) fn update_tool(&mut self, call: &str, text: &str) {
        let text = format!("\n{}\n", text.trim_matches('\n'));
        if let Some(index) = self.tool_entries.get(call).copied() {
            self.history[index] = super::safe_chat_text(&text);
            self.viewport.wrapped_entries = 0;
            self.viewport.rows.clear();
        } else {
            self.tool_entries.insert(call.into(), self.history.len());
            self.push(text);
        }
    }

    /// Apply a mouse wheel event to the transcript; native copy leaves mouse ownership to the terminal.
    /// Áp dụng cuộn chuột cho hội thoại; native copy giao quyền chuột cho terminal.
    pub(super) fn mouse(&mut self, event: MouseEvent) -> bool {
        if !self.mouse_capture || self.native_copy {
            return false;
        }
        self.viewport.mouse(event)
    }

    pub(super) fn is_native_copy(&self) -> bool {
        self.native_copy
    }

    /// Return the complete raw transcript for an external pager.
    /// Trả toàn bộ transcript thô cho pager bên ngoài.
    pub(super) fn pager_text(&self) -> String {
        self.history.join("\n")
    }

    /// Leave ratatui while an external pager owns the terminal.
    /// Rời ratatui khi pager bên ngoài sở hữu terminal.
    pub(super) fn suspend_for_pager(&mut self) -> io::Result<()> {
        if self.native_copy {
            return Ok(());
        }
        disable_raw_mode()?;
        execute!(
            io::stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            MoveTo(0, 0),
            Clear(ClearType::All),
            Show
        )?;
        self.mouse_capture = false;
        self.native_copy = true;
        Ok(())
    }

    /// Re-enter ratatui after the external pager exits.
    /// Vào lại ratatui sau khi pager bên ngoài kết thúc.
    pub(super) fn resume_from_pager(&mut self) -> io::Result<()> {
        if !self.native_copy {
            return Ok(());
        }
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        self.terminal.clear()?;
        self.mouse_capture = true;
        self.native_copy = false;
        Ok(())
    }

    /// Append text to the current agent block without creating a new role block.
    /// Nối text vào block agent hiện tại thay vì tạo thêm block vai trò.
    pub(super) fn append_last(&mut self, text: impl AsRef<str>) {
        if let Some(last) = self.history.last_mut() {
            last.push_str(&super::safe_chat_text(text.as_ref()));
        } else {
            self.push(text);
        }
    }

    /// Set the identity shown in the composer title.
    /// Đặt identity hiển thị trong tiêu đề ô soạn.
    pub(super) fn set_context(&mut self, agent_name: &str, session_id: &str) {
        self.agent_name.clear();
        self.agent_name.push_str(agent_name);
        self.session_id.clear();
        self.session_id.push_str(session_id);
    }

    /// Replace the composer state before rendering the next frame.
    /// Cập nhật state ô soạn trước khi vẽ frame tiếp theo.
    pub(super) fn set_composer(&mut self, composer: &str, cursor: usize) {
        self.composer.clear();
        self.composer.push_str(composer);
        self.cursor = cursor;
    }

    /// Start or clear the transient working indicator for the active request.
    /// Bắt đầu hoặc xóa chỉ báo đang xử lý tạm thời của request hiện tại.
    pub(super) fn set_working(&mut self, started: Option<Instant>) {
        self.working_since = started;
        self.working_detail = None;
        if started.is_none() {
            self.working_frame = 0;
        }
    }

    /// Set the bounded activity text shown beside the transient spinner.
    /// Đặt mô tả hoạt động bounded hiển thị cạnh spinner tạm thời.
    pub(super) fn set_working_detail(&mut self, detail: Option<&str>) {
        self.working_detail = detail.map(str::to_owned);
    }

    /// Advance the spinner and report whether the next frame should be painted.
    /// Tiến spinner và báo có cần vẽ frame kế tiếp hay không.
    pub(super) fn tick_working(&mut self) -> bool {
        if self.working_since.is_none() {
            return false;
        }
        self.working_frame = self.working_frame.wrapping_add(1);
        true
    }

    /// Draw the transcript and composer into disjoint regions.
    /// Vẽ hội thoại và ô soạn vào hai vùng không đè lên nhau.
    pub(super) fn draw(&mut self) -> super::Result<()> {
        if self.native_copy {
            return Ok(());
        }
        self.terminal.draw(|frame| {
            draw_frame(
                frame,
                &self.history,
                &mut self.viewport,
                &self.composer,
                self.cursor,
                self.mouse_capture,
                &self.agent_name,
                &self.session_id,
                self.working_since,
                self.working_frame,
                self.working_detail.as_deref(),
            );
        })?;
        Ok(())
    }
}

/// Leave up to two blank rows above the composer without hiding the transcript in short terminals.
/// Chừa tối đa hai dòng trống trên ô nhập mà không che hội thoại khi terminal thấp.
fn draw_frame(
    frame: &mut Frame<'_>,
    history: &[String],
    viewport: &mut TranscriptViewport,
    composer: &str,
    cursor: usize,
    mouse_capture: bool,
    agent_name: &str,
    session_id: &str,
    working_since: Option<Instant>,
    working_frame: usize,
    working_detail: Option<&str>,
) {
    let area = frame.area();
    let input_width = area.width.saturating_sub(2).max(1);
    let measured_rows = super::input_rows("> ", composer, cursor, usize::from(input_width));
    let max_input_rows = 3usize;
    let visible_input_rows = measured_rows.0.len().clamp(1, max_input_rows);
    let status_height = usize::from(area.height >= 6 && area.width >= 3);
    let composer_box_height = if status_height == 1 {
        (visible_input_rows as u16 + 2).min(area.height.saturating_sub(2).max(1))
    } else {
        1.min(area.height)
    };
    let composer_height = composer_box_height + status_height as u16 + status_height as u16;
    let above_composer = area.height.saturating_sub(composer_height);
    let gap = above_composer.saturating_sub(1).min(2);
    let history_area = Rect::new(area.x, area.y, area.width, above_composer - gap);
    let working_area = Rect::new(
        area.x,
        area.y + above_composer,
        area.width,
        status_height as u16,
    );
    let input_area = Rect::new(
        area.x,
        area.y + above_composer + status_height as u16,
        area.width,
        composer_box_height,
    );
    let metadata_area = Rect::new(
        area.x,
        area.y + above_composer + status_height as u16 + composer_box_height,
        area.width,
        status_height as u16,
    );
    let padding = match history_area.width {
        10.. => 2,
        5..=9 => 1,
        _ => 0,
    };
    let content_area = history_area.inner(Margin::new(padding, 0));
    let text = viewport.visible_rows(history, content_area, content_area.width);
    let mut in_user = false;
    let history_text = text.lines.iter().map(|line| {
        let starts_user = line
            .spans
            .first()
            .is_some_and(|span| span.content.as_ref().starts_with("> "));
        if starts_user {
            in_user = true;
        } else if line.spans.is_empty()
            || line.spans.iter().all(|span| span.content.trim().is_empty())
        {
            in_user = false;
        }
        if in_user {
            line.clone().style(
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            line.clone()
        }
    });
    let history_text = Text::from_iter(history_text);
    frame.render_widget(Paragraph::new(history_text), content_area);
    let inside = if status_height == 1 {
        let title = format!(
            "agent: {} - session: {} | F2: {}",
            if agent_name.is_empty() {
                "Agent"
            } else {
                agent_name
            },
            if session_id.is_empty() {
                "-"
            } else {
                session_id
            },
            if mouse_capture { "Scroll" } else { "Native" }
        );
        let input_status = {
            let lines = composer.lines().count().max(1);
            format!(
                "INPUT | {lines} line{} | Enter: send | Shift+Enter: newline",
                if lines == 1 { "" } else { "s" }
            )
        };
        let input_status_width = UnicodeWidthStr::width(input_status.as_str()) as u16;
        let status_gap = u16::from(working_area.width > input_status_width);
        let working_width = working_area
            .width
            .saturating_sub(input_status_width.saturating_add(status_gap));
        let working_rect = Rect::new(
            working_area.x,
            working_area.y,
            working_width,
            working_area.height,
        );
        let input_status_rect = Rect::new(
            working_area.x + working_width + status_gap,
            working_area.y,
            working_area
                .width
                .saturating_sub(working_width + status_gap),
            working_area.height,
        );
        frame.render_widget(
            Paragraph::new(input_status).alignment(Alignment::Right),
            input_status_rect,
        );
        if let Some(started) = working_since {
            let spinner = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][working_frame % 10];
            let activity = working_detail.unwrap_or("Agent đang xử lý…");
            let working = format!(
                "{spinner} {activity} · {:.1}s",
                started.elapsed().as_secs_f64()
            );
            frame.render_widget(Paragraph::new(working), working_rect);
        }
        frame.render_widget(
            Paragraph::new(title).alignment(Alignment::Right),
            metadata_area,
        );
        let block = Block::default().borders(Borders::ALL);
        let inside = block.inner(input_area);
        frame.render_widget(block, input_area);
        inside
    } else {
        input_area
    };
    if !inside.is_empty() {
        let (rows, x, y) = super::input_rows("> ", composer, cursor, usize::from(inside.width));
        let start = y.saturating_sub(usize::from(inside.height.saturating_sub(1)));
        let visible = rows
            .iter()
            .skip(start)
            .take(usize::from(inside.height))
            .map(String::as_str)
            .collect::<Vec<_>>();
        frame.render_widget(Paragraph::new(visible.join("\n")), inside);
        frame.set_cursor_position((inside.x + x as u16, inside.y + (y - start) as u16));
    }
}

/// Release mouse capture and return the user's original terminal screen.
/// Tắt bắt chuột và trả lại màn hình terminal ban đầu.
fn restore_terminal() {
    let _ = execute!(
        io::stdout(),
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );
    let _ = disable_raw_mode();
}

impl Drop for ChatTui {
    /// Restore terminal state even when chat exits through an error.
    /// Khôi phục terminal kể cả khi chat thoát qua lỗi.
    fn drop(&mut self) {
        restore_terminal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use ratatui::backend::TestBackend;

    /// Show the final response rows with a two-row gap above the composer.
    /// Hiện các dòng cuối của phản hồi, cách ô nhập hai dòng.
    #[test]
    fn final_rows_are_visible() {
        let mut terminal = Terminal::new(TestBackend::new(12, 12)).unwrap();
        let mut viewport = TranscriptViewport::default();
        let history = vec![
            super::super::user_entry("đầu"),
            super::super::agent_entry("12345678\nhai\nba\n"),
        ];
        terminal
            .draw(|frame| {
                draw_frame(
                    frame,
                    &history,
                    &mut viewport,
                    "",
                    0,
                    true,
                    "",
                    "",
                    None,
                    0,
                    None,
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), " ");
        let has_hai = (0..12).any(|x| (0..8).any(|y| buffer[(x, y)].symbol() == "h"));
        let has_ba = (0..12).any(|x| (0..8).any(|y| buffer[(x, y)].symbol() == "b"));
        assert!(has_hai && has_ba);
        let composer_top = (0..12).find(|&y| buffer[(0, y)].symbol() == "┌");
        assert!(composer_top.is_some());
        let composer_top = composer_top.unwrap();
        assert!(composer_top > 0);
        assert!((0..12).any(|x| buffer[(x, composer_top - 1)].symbol() != " "));
        assert!(composer_top + 4 < 12);
        assert!((0..12).any(|x| buffer[(x, composer_top + 4)].symbol() != " "));
    }

    /// Keep exactly one separator between consecutive user messages and replies.
    /// Giữ đúng một dòng phân cách giữa các tin nhắn và phản hồi liên tiếp.
    #[test]
    fn separates_user_messages_and_replies() {
        let history = vec![
            super::super::user_entry("đầu\n"),
            super::super::agent_entry("\nphản hồi\n"),
            super::super::user_entry("tiếp"),
        ];
        let mut viewport = TranscriptViewport::default();
        let area = Rect::new(0, 0, 20, 6);
        viewport.visible_rows(&history, area, area.width);
        assert_eq!(viewport.rows, ["", "> đầu", "", "phản hồi", "", "> tiếp"]);
    }

    /// Wrap Vietnamese by words and avoid splitting a multi-codepoint emoji.
    /// Ngắt dòng tiếng Việt theo từ và không tách emoji gồm nhiều mã ký tự.
    #[test]
    fn wraps_transcript_words_and_graphemes() {
        let mut rows = Vec::new();
        wrap_transcript_line("  chào  bạn nhé", 8, &mut rows);
        wrap_transcript_line("abc👩‍💻def", 4, &mut rows);
        wrap_transcript_line("", 4, &mut rows);
        assert_eq!(rows, ["  chào", "bạn nhé", "abc", "👩‍💻de", "f", ""]);
    }

    /// Reflow existing entries when the window width changes.
    /// Ngắt lại nội dung đã có khi đổi độ rộng cửa sổ.
    #[test]
    fn transcript_reflows_on_width_change() {
        let history = vec!["chào bạn".to_owned()];
        let mut viewport = TranscriptViewport::default();
        let area = Rect::new(0, 0, 12, 3);
        assert_eq!(viewport.visible_rows(&history, area, 8).lines.len(), 1);
        assert_eq!(viewport.visible_rows(&history, area, 4).lines.len(), 2);
        assert_eq!(viewport.visible_rows(&history, area, 8).lines.len(), 1);
    }

    /// Preserve a manually scrolled position on append and follow again at the bottom.
    /// Giữ vị trí cuộn tay khi thêm nội dung và theo dõi lại khi về cuối.
    #[test]
    fn scroll_stays_pinned_until_bottom() {
        let area = Rect::new(0, 0, 20, 3);
        let mut viewport = TranscriptViewport::default();
        let mut history: Vec<_> = (0..8).map(|i| i.to_string()).collect();
        viewport.visible_rows(&history, area, area.width);
        let wheel = |kind, row| MouseEvent {
            kind,
            row,
            column: 0,
            modifiers: KeyModifiers::NONE,
        };
        assert!(!viewport.mouse(wheel(MouseEventKind::ScrollUp, 3)));
        assert_eq!(viewport.top, None);
        assert!(viewport.mouse(wheel(MouseEventKind::ScrollUp, 1)));
        assert_eq!(viewport.top, Some(2));
        history.push("8".into());
        assert_eq!(
            viewport.visible_rows(&history, area, area.width).lines[0].to_string(),
            "2"
        );
        viewport.mouse(wheel(MouseEventKind::ScrollDown, 1));
        viewport.mouse(wheel(MouseEventKind::ScrollDown, 1));
        assert_eq!(viewport.top, None);
        assert_eq!(
            viewport.visible_rows(&history, area, area.width).lines[2].to_string(),
            "8"
        );
    }
}
