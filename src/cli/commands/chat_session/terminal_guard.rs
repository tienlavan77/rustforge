//! Own raw input and bracketed paste without taking over the main terminal screen.
//! Sở hữu raw input và bracketed paste, không chiếm màn hình terminal chính.
use crossterm::{
    cursor::Show,
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode},
};
use std::io;

pub(super) struct TerminalGuard {
    active: bool,
}
impl TerminalGuard {
    /// Acquire interactive input modes and restore them if initialization fails.
    /// Lấy mode input tương tác và khôi phục nếu khởi tạo lỗi.
    pub(super) fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        if let Err(error) = execute!(io::stdout(), EnableBracketedPaste, Show) {
            let _ = disable_raw_mode();
            return Err(error);
        }
        Ok(Self { active: true })
    }
    /// Hand terminal input to an external pager without clearing existing output.
    /// Giao input terminal cho pager mà không xóa output hiện có.
    pub(super) fn suspend(&mut self) -> io::Result<()> {
        if self.active {
            let output = execute!(io::stdout(), DisableBracketedPaste, Show);
            let input = disable_raw_mode();
            if input.is_ok() {
                self.active = false;
            }
            output.and(input)?;
        }
        Ok(())
    }
    /// Restore editing modes when the pager returns.
    /// Khôi phục mode chỉnh sửa khi pager trả quyền.
    pub(super) fn resume(&mut self) -> io::Result<()> {
        if !self.active {
            *self = Self::enter()?;
        }
        Ok(())
    }
}
impl Drop for TerminalGuard {
    /// Restore terminal input on normal exit and unwinding.
    /// Khôi phục input terminal khi thoát thường và unwind.
    fn drop(&mut self) {
        let _ = self.suspend();
    }
}
