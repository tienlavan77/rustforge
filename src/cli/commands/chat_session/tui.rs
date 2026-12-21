//! Inline chat facade: native terminal scrollback with a mutable live tail and composer.
//! Facade chat inline: scrollback terminal native cùng tail live và composer thay đổi.
use super::{
    display_model::DisplayModel, inline_renderer::InlineRenderer, terminal_guard::TerminalGuard,
};
use crossterm::event::MouseEvent;
use std::{
    io::{self, IsTerminal},
    time::Instant,
};

pub(super) struct ChatTui {
    renderer: InlineRenderer,
    input: Option<super::input_broker::InputControl>,
    guard: TerminalGuard,
    model: DisplayModel,
    composer: String,
    cursor: usize,
    suspended: bool,
    agent_name: String,
    session_id: String,
    session_title: String,
    working_since: Option<Instant>,
    working_frame: usize,
    working_detail: Option<String>,
}
impl ChatTui {
    /// Enter main-screen inline editing for interactive terminals only.
    /// Vào chỉnh sửa inline trên màn hình chính chỉ khi terminal tương tác.
    pub(super) fn enter() -> super::Result<Option<Self>> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Ok(None);
        }
        let guard = TerminalGuard::enter()?;
        let renderer = InlineRenderer::new()?;
        Ok(Some(Self {
            renderer,
            input: None,
            guard,
            model: DisplayModel::default(),
            composer: String::new(),
            cursor: 0,
            suspended: false,
            agent_name: String::new(),
            session_id: String::new(),
            session_title: String::new(),
            working_since: None,
            working_frame: 0,
            working_detail: None,
        }))
    }
    /// Coordinate cursor queries with the sole input reader.
    /// Phối hợp truy vấn cursor với reader input duy nhất.
    pub(super) fn bind_input(&mut self, control: super::input_broker::InputControl) {
        self.input = Some(control);
    }
    /// Queue a sanitized ordered output block.
    /// Xếp block output đúng thứ tự đã lọc control sequence.
    pub(super) fn push(&mut self, text: impl AsRef<str>) {
        self.model.push(super::safe_chat_text(text.as_ref()));
    }
    /// Update a tool by call ID without rewriting native scrollback.
    /// Cập nhật tool theo call ID mà không ghi đè scrollback native.
    pub(super) fn update_tool(&mut self, call: &str, text: &str) {
        self.model.tool(
            call,
            super::safe_chat_text(&format!("\n{}\n", text.trim_matches('\n'))),
        );
    }
    /// Let the terminal own mouse scrolling and selection.
    /// Để terminal quản lý cuộn chuột và chọn text.
    pub(super) fn mouse(&mut self, _: MouseEvent) -> bool {
        false
    }
    /// Report whether the optional pager currently owns the terminal.
    /// Báo pager tùy chọn có đang sở hữu terminal không.
    pub(super) fn is_native_copy(&self) -> bool {
        self.suspended
    }
    /// Return logical history for the optional full transcript pager.
    /// Trả history logical cho pager transcript đầy đủ tùy chọn.
    pub(super) fn pager_text(&self) -> String {
        self.model.transcript()
    }
    /// Hand the main screen to a pager without discarding scrollback.
    /// Giao màn hình chính cho pager mà không loại bỏ scrollback.
    pub(super) fn suspend_for_pager(&mut self) -> io::Result<()> {
        self.renderer.clear()?;
        self.guard.suspend()?;
        self.suspended = true;
        Ok(())
    }
    /// Resume the same composer/model after a pager exits.
    /// Khôi phục cùng composer/model sau khi pager thoát.
    pub(super) fn resume_from_pager(&mut self) -> io::Result<()> {
        self.guard.resume()?;
        self.renderer = InlineRenderer::new()?;
        self.suspended = false;
        Ok(())
    }
    /// Append assistant deltas directly to the active segment without a stale wrap cache.
    /// Nối delta assistant vào segment active, không có cache wrap cũ.
    pub(super) fn append_last(&mut self, text: impl AsRef<str>) {
        self.model.append(&super::safe_chat_text(text.as_ref()));
    }
    /// Show the selected agent/session beside the composer.
    /// Hiển thị agent/session được chọn cạnh composer.
    pub(super) fn set_context(&mut self, agent_name: &str, session_id: &str, title: Option<&str>) {
        self.agent_name = agent_name.into();
        self.session_id = session_id.into();
        self.session_title = super::safe_chat_text(title.unwrap_or("Chưa có tiêu đề"));
    }
    /// Refresh the title after the first completed user exchange.
    /// Cập nhật tiêu đề sau trao đổi user đầu hoàn tất.
    pub(super) fn set_session_title(&mut self, title: Option<&str>) {
        self.session_title = super::safe_chat_text(title.unwrap_or("Chưa có tiêu đề"));
    }
    /// Preserve the editable draft and its byte cursor across background output.
    /// Giữ draft chỉnh sửa và byte cursor qua output nền.
    pub(super) fn set_composer(&mut self, composer: &str, cursor: usize) {
        self.composer = composer.into();
        self.cursor = cursor;
    }
    /// Start or complete live activity and seal finished output.
    /// Bắt đầu hoặc hoàn tất hoạt động live và khép output đã xong.
    pub(super) fn set_working(&mut self, started: Option<Instant>) {
        self.working_since = started;
        self.working_detail = None;
        if started.is_none() {
            self.working_frame = 0;
            self.model.seal();
        }
    }
    /// Set a compact current tool/activity description.
    /// Đặt mô tả tool/hoạt động hiện tại ngắn gọn.
    pub(super) fn set_working_detail(&mut self, detail: Option<&str>) {
        self.working_detail = detail.map(str::to_owned);
    }
    /// Tick only while an active request needs animation.
    /// Chỉ tick khi request active cần animation.
    pub(super) fn tick_working(&mut self) -> bool {
        if self.working_since.is_none() {
            return false;
        }
        self.working_frame = self.working_frame.wrapping_add(1);
        true
    }
    /// Publish immutable rows then repaint the bounded live composer area.
    /// Xuất dòng bất biến rồi vẽ lại vùng composer live bounded.
    pub(super) fn draw(&mut self) -> super::Result<()> {
        if self.suspended {
            return Ok(());
        }
        let input = self.input.clone();
        if let Some(input) = input {
            input.exclusive(|| self.draw_inline())?;
        } else {
            self.draw_inline()?;
        }
        Ok(())
    }
    /// Keep resize cursor queries and frame drawing under one input ownership guard.
    /// Giữ truy vấn cursor resize và vẽ frame trong cùng guard sở hữu input.
    fn draw_inline(&mut self) -> io::Result<()> {
        let width = self.renderer.width()?;
        if self.working_since.is_none() {
            self.model.seal();
        }
        let (published, tail) = self.model.publish(usize::from(width), 3);
        self.renderer.publish(&published)?;
        let identity = format!(
            "agent: {} | Session: {} - {}",
            self.agent_name, self.session_title, self.session_id
        );
        let status = if let Some(started) = self.working_since {
            let spinner =
                ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][self.working_frame % 10];
            format!(
                "{spinner} {} · {:.1}s",
                self.working_detail.as_deref().unwrap_or("Đang làm việc…"),
                started.elapsed().as_secs_f64()
            )
        } else {
            String::new()
        };
        self.renderer
            .draw(&tail, &self.composer, self.cursor, &status, &identity)?;
        Ok(())
    }
}
impl Drop for ChatTui {
    /// Flush the final tail and release only the inline viewport on exit.
    /// Xuất tail cuối và chỉ giải phóng viewport inline khi thoát.
    fn drop(&mut self) {
        if !self.suspended {
            self.model.seal();
            if let Ok(width) = crossterm::terminal::size().map(|(width, _)| width) {
                let (rows, _) = self.model.publish(usize::from(width), 0);
                let _ = self.renderer.publish(&rows);
            }
            let _ = self.renderer.clear_session();
        }
    }
}
