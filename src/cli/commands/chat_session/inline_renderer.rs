//! Main-screen inline output: publish stable rows above a small live composer viewport.
//! Output inline màn hình chính: xuất dòng ổn định phía trên viewport nhập nhỏ.
use ratatui::{
    Terminal, TerminalOptions, Viewport,
    backend::CrosstermBackend,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{Padding, Paragraph, Widget},
};
use std::io::{self, Stdout};

pub(super) struct InlineRenderer {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    height: u16,
    user_block: bool,
}
impl InlineRenderer {
    /// Reserve only the live output/composer area at the current shell position.
    /// Chỉ dành vùng output live/composer tại vị trí shell hiện tại.
    pub(super) fn new() -> io::Result<Self> {
        let (_, rows) = crossterm::terminal::size()?;
        let (_, current_row) = crossterm::cursor::position()?;
        crossterm::execute!(
            io::stdout(),
            crossterm::cursor::MoveTo(0, current_row.max(rows.saturating_sub(7)))
        )?;
        let terminal = Terminal::with_options(
            CrosstermBackend::new(io::stdout()),
            TerminalOptions {
                viewport: Viewport::Inline(7),
            },
        )?;
        Ok(Self {
            terminal,
            height: 7,
            user_block: false,
        })
    }
    /// Get the current terminal width after resize without recreating transcript history.
    /// Lấy độ rộng terminal sau resize mà không tạo lại lịch sử hội thoại.
    pub(super) fn width(&mut self) -> io::Result<u16> {
        self.terminal.autoresize()?;
        Ok(self.terminal.size()?.width.max(1))
    }
    /// Insert bounded batches into native scrollback, never replaying committed rows.
    /// Chèn batch bounded vào scrollback native, không in lại dòng đã commit.
    pub(super) fn publish(&mut self, rows: &[String]) -> io::Result<()> {
        for chunk in rows.chunks(128) {
            let lines: Vec<Line<'_>> = chunk
                .iter()
                .map(|row| {
                    let content = format!("  {row}  ");
                    let starts_user = row.trim_start().starts_with('>');
                    let starts_agent = row.starts_with("    ") || row.trim_start().starts_with('└');
                    if starts_user {
                        self.user_block = true;
                    } else if starts_agent {
                        self.user_block = false;
                    }
                    if self.user_block {
                        Line::from(Span::styled(content, Style::default().fg(Color::LightBlue)))
                    } else if row.trim_start().starts_with("└") {
                        Line::from(Span::styled(content, Style::default().fg(Color::Green)))
                    } else {
                        Line::from(content)
                    }
                })
                .collect();
            self.terminal.insert_before(chunk.len() as u16, |buffer| {
                Paragraph::new(Text::from(lines))
                    .block(ratatui::widgets::Block::default().padding(Padding::horizontal(0)))
                    .render(buffer.area, buffer);
            })?;
        }
        Ok(())
    }
    /// Draw only the mutable output tail, status and Unicode composer.
    /// Chỉ vẽ tail output thay đổi, trạng thái và composer Unicode.
    pub(super) fn draw(
        &mut self,
        tail: &[String],
        composer: &str,
        cursor: usize,
        status: &str,
        metadata: &str,
    ) -> io::Result<()> {
        let width = self.terminal.size()?.width.max(1);
        let content_width = usize::from(width.saturating_sub(4).max(1));
        let measured = super::input_rows("> ", composer, cursor, content_width);
        let available = usize::from(self.terminal.size()?.height)
            .saturating_sub(tail.len().min(3) + 6)
            .max(1);
        // Keep the inline viewport stable during a turn. Recreating it after a tool event
        // clears the terminal while the display model has already committed the user row.
        // Giữ viewport inline ổn định trong lượt; tạo lại sau tool sẽ xóa màn hình khi model
        // đã commit dòng user.
        let input_rows = measured.0.len().max(1).min(available);
        self.terminal.draw(|frame| {
            let area = frame.area();
            if area.is_empty() {
                return;
            }
            let live_height = (tail.len().min(3) as u16).min(area.height.saturating_sub(8));
            let status_y = (area.y + live_height + 1).min(area.bottom() - 1);
            let input_y = (status_y + 2).min(area.bottom());
            let input_height = (input_rows as u16).min(area.bottom().saturating_sub(input_y + 2));
            let live_area = Rect::new(area.x, area.y, area.width, live_height);
            let text = tail
                .iter()
                .take(usize::from(live_area.height))
                .map(|line| Line::from(line.as_str()))
                .collect::<Vec<_>>();
            frame.render_widget(Paragraph::new(Text::from(text)), live_area);
            if input_height < 1 {
                return;
            }
            let rule = "─".repeat(usize::from(area.width));
            frame.render_widget(
                Paragraph::new(rule.as_str()),
                Rect::new(area.x, input_y.saturating_sub(1), area.width, 1),
            );
            let input = Rect::new(area.x, input_y, area.width, input_height);
            let (rows, x, y) = super::input_rows("> ", composer, cursor, usize::from(input.width));
            let start = y.saturating_sub(usize::from(input.height.saturating_sub(1)));
            let visible_rows = rows
                .len()
                .saturating_sub(start)
                .min(usize::from(input.height));
            let vertical_pad = (usize::from(input.height).saturating_sub(visible_rows)) / 2;
            let text = if composer.is_empty() {
                "> Nhập tin nhắn…".to_owned()
            } else {
                rows.iter()
                    .skip(start)
                    .take(usize::from(input.height))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let text = if vertical_pad > 0 {
                format!("{}{}", "\n".repeat(vertical_pad), text)
            } else {
                text
            };
            frame.render_widget(Paragraph::new(text), input);
            let bottom_rule_y = input.y + input.height;
            frame.render_widget(
                Paragraph::new(rule.as_str()),
                Rect::new(area.x, bottom_rule_y, area.width, 1),
            );
            frame.render_widget(
                Paragraph::new(status),
                Rect::new(area.x, status_y, area.width, 1),
            );
            let metadata_y = input.y + input.height + 1;
            if metadata_y < area.bottom() {
                frame.render_widget(
                    Paragraph::new(metadata).alignment(ratatui::layout::Alignment::Right),
                    Rect::new(area.x, metadata_y, area.width, 1),
                );
            }
            frame.set_cursor_position((
                input.x + (x as u16).min(input.width.saturating_sub(1)),
                input.y + vertical_pad as u16 + ((y - start) as u16).min(input.height - 1),
            ));
        })?;
        Ok(())
    }
    /// Remove the live viewport while retaining all previously published chat in scrollback.
    /// Xóa viewport live, giữ chat đã xuất trong scrollback.
    pub(super) fn clear(&mut self) -> io::Result<()> {
        self.terminal.clear()?;
        self.terminal.show_cursor()
    }

    /// Erase the chat screen and terminal scrollback when the interactive session exits.
    /// Xóa màn hình chat và scrollback terminal khi phiên tương tác kết thúc.
    pub(super) fn clear_session(&mut self) -> io::Result<()> {
        use std::io::Write;
        self.terminal.show_cursor()?;
        let mut stdout = io::stdout().lock();
        // DEC private mode 3 clears scrollback on terminals that support it; the normal
        // clear keeps the behavior useful on terminals that ignore the private sequence.
        // DEC private mode 3 xóa scrollback trên terminal hỗ trợ; clear thường vẫn hữu ích
        // trên terminal bỏ qua private sequence.
        write!(stdout, "\x1b[?25h\x1b[2J\x1b[3J\x1b[H")?;
        stdout.flush()
    }
}
