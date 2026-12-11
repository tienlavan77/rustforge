//! Project safe tool events into bounded terminal views without changing tool data.
//! Chiếu event tool an toàn thành terminal view có giới hạn, không đổi dữ liệu tool.

use unicode_width::UnicodeWidthChar;

/// Trusted adapter policy, never deserialized from tool input.
/// Policy của adapter tin cậy, không deserialize từ input tool.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    MetadataOnly,
    ApprovedContent,
}

/// Known operation; unknown names never become arbitrary terminal labels.
/// Thao tác đã biết; tên lạ không trở thành nhãn terminal tùy ý.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Write,
    Edit,
    Patch,
    Delete,
    Read,
    FileRead,
    Grep,
    Diff,
    Status,
    Commit,
    Discard,
    Unknown,
}

impl Operation {
    /// Return a fixed safe operation label.
    /// Trả nhãn thao tác cố định, an toàn.
    fn label(self) -> &'static str {
        match self {
            Self::Write => "write_file",
            Self::Edit => "edit_file",
            Self::Patch => "apply_patch",
            Self::Delete => "delete_file",
            Self::Read => "code_read",
            Self::FileRead => "file_read",
            Self::Grep => "code_grep",
            Self::Diff => "edit_diff",
            Self::Status => "edit_status",
            Self::Commit => "edit_commit",
            Self::Discard => "edit_discard",
            Self::Unknown => "unknown_tool",
        }
    }
}

/// Domain stage supplied by a trusted adapter, not inferred from queue rows.
/// Mốc domain từ adapter tin cậy, không suy ra từ queue row.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    Receiving,
    #[default]
    Complete,
    Staged,
    Committed,
    PostProcessingPending,
    Failed,
}

impl Stage {
    /// Distinguish staged bytes from disk commit and pending post-processing.
    /// Phân biệt bytes staged với commit disk và post-processing đang chờ.
    fn label(self) -> &'static str {
        match self {
            Self::Receiving => "Đang nhận nội dung…",
            Self::Complete => "complete",
            Self::Staged => "staged — chưa ghi xuống disk",
            Self::Committed => "disk committed",
            Self::PostProcessingPending => "disk committed — post-processing pending",
            Self::Failed => "failed",
        }
    }
}

/// Immutable display input; no raw args or streaming fragments are retained.
/// Input hiển thị bất biến; không giữ raw args hoặc fragment stream.
pub struct ToolEvent<'a> {
    pub operation: Operation,
    pub stage: Stage,
    pub path: Option<&'a str>,
    pub content: Option<&'a str>,
    pub diff: Option<&'a str>,
    pub line_range: Option<(u32, u32)>,
    pub matches: Option<(usize, usize)>,
    pub upstream_truncated: bool,
    pub binding: (u64, u64),
}

/// Safe bounded display data, independent of source extension and transport payload.
/// Dữ liệu hiển thị an toàn có giới hạn, độc lập extension và payload transport.
pub struct ToolView {
    pub summary: String,
    pub preview: Vec<String>,
    pub hidden_lines: Option<usize>,
    pub clipped: bool,
    body: Vec<String>,
    diff: Vec<String>,
    binding: (u64, u64),
    ready: bool,
}

/// Terminal state is local presentation state, never mutation authorization.
/// State terminal chỉ là hiển thị cục bộ, không phải quyền mutation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Collapsed,
    Expanded,
    Diff,
    Stale,
    Closed,
}

/// Keyboard intent; confirmation opens a flow and never performs a commit.
/// Ý định bàn phím; xác nhận chỉ mở flow, không thực hiện commit.
#[derive(Clone, Copy)]
pub enum Action {
    Toggle,
    Diff,
    Up,
    Down,
    PageUp,
    PageDown,
    Collapse,
    Confirm,
    Close,
}

pub struct Viewer {
    view: ToolView,
    pub mode: Mode,
    offset: usize,
}

const BODY_BYTES: usize = 32 * 1024;

/// Reject unsafe or absolute paths instead of echoing arbitrary metadata.
/// Từ chối path không an toàn hoặc tuyệt đối thay vì echo metadata tùy ý.
fn safe_path(path: Option<&str>) -> &str {
    path.filter(|p| {
        !p.is_empty()
            && p.len() <= 160
            && !p.starts_with('/')
            && !p.contains(['\\', ':'])
            && !p.chars().any(|c| c.is_control() || !c.is_ascii())
            && p.split('/').all(|c| {
                !c.is_empty()
                    && c != "."
                    && c != ".."
                    && c.chars()
                        .all(|v| v.is_ascii_alphanumeric() || "._-".contains(v))
            })
    })
    .unwrap_or("[path hidden]")
}

/// Sanitize terminal controls and directional formatting with a post-escape UTF-8 byte cap.
/// Làm sạch control terminal và định dạng hướng chữ, giới hạn byte UTF-8 sau xử lý.
fn safe_text(text: &str, budget: usize) -> String {
    let mut result = String::new();
    for ch in text.chars() {
        let c = if ch.is_control()
            || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
        {
            '�'
        } else {
            ch
        };
        if result.len() + c.len_utf8() > budget {
            break;
        }
        result.push(c);
    }
    result
}

/// Bound one logical line by terminal columns and bytes, reserving room for ellipsis.
/// Giới hạn dòng logic theo cột terminal và byte, chừa chỗ cho ellipsis.
fn clip_line(text: &str, columns: usize, bytes: usize) -> (String, bool) {
    let mut out = String::new();
    let mut width = 0;
    let budget = bytes.saturating_sub(3);
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if width + w > columns.saturating_sub(1) || out.len() + c.len_utf8() > budget {
            out.push('…');
            return (out, true);
        }
        out.push(c);
        width += w;
    }
    (out, false)
}

/// Retain only approved text under a fixed post-sanitization memory bound.
/// Chỉ giữ text đã được phép dưới giới hạn bộ nhớ sau làm sạch cố định.
fn bounded_lines(text: &str) -> (Vec<String>, bool) {
    let mut used = 0;
    let mut lines = Vec::new();
    for line in text.lines() {
        if lines.len() == 1024 || used + 4 >= BODY_BYTES {
            return (lines, true);
        }
        let safe = safe_text(line, BODY_BYTES - used - 1);
        let partial = safe.chars().count() < line.chars().count();
        used += safe.len() + 1;
        lines.push(safe);
        if partial {
            return (lines, true);
        }
    }
    (lines, false)
}

/// Project a complete trusted event; metadata-only and streaming events retain no payload.
/// Chiếu event tin cậy hoàn chỉnh; metadata-only và stream không giữ payload.
pub fn project(event: &ToolEvent<'_>, visibility: Visibility) -> ToolView {
    let ready = !matches!(event.stage, Stage::Receiving | Stage::Failed)
        && event.operation != Operation::Unknown;
    let mut summary = format!(
        "{} {} — {}",
        event.operation.label(),
        safe_path(event.path),
        event.stage.label()
    );
    if let Some((start, end)) = event.line_range.filter(|(s, e)| *s > 0 && e >= s) {
        summary.push_str(&format!(" lines {start}-{end} (excerpt)"));
    }
    if let Some((shown, total)) = event.matches.filter(|(s, t)| s <= t) {
        summary.push_str(&format!(" returned matches {shown}/{total}"));
    }
    if event.upstream_truncated {
        summary.push_str(" — tool result truncated");
    }
    let approved = ready && visibility == Visibility::ApprovedContent;
    let show_content = approved
        && matches!(
            event.operation,
            Operation::Write | Operation::Read | Operation::FileRead
        );
    let (body, clipped) = if show_content {
        bounded_lines(event.content.unwrap_or(""))
    } else {
        (Vec::new(), false)
    };
    let (diff, diff_clipped) = if approved {
        bounded_lines(event.diff.unwrap_or(""))
    } else {
        (Vec::new(), false)
    };
    let mut budget = 512;
    let mut preview = Vec::new();
    let mut clipped_preview = false;
    for line in body.iter().take(3) {
        if budget < 3 {
            break;
        }
        let (text, clipped) = clip_line(line, 120, budget);
        budget = budget.saturating_sub(text.len());
        preview.push(text);
        clipped_preview |= clipped;
    }
    let hidden_lines = if show_content {
        Some(
            event
                .content
                .unwrap_or("")
                .lines()
                .count()
                .saturating_sub(preview.len()),
        )
    } else {
        None
    };
    ToolView {
        summary,
        preview,
        hidden_lines,
        clipped: clipped || diff_clipped || clipped_preview,
        body,
        diff,
        binding: event.binding,
        ready,
    }
}

impl Viewer {
    /// Begin collapsed with no authority to alter project or workspace data.
    /// Bắt đầu thu gọn, không có quyền đổi dữ liệu project hoặc workspace.
    pub fn new(view: ToolView) -> Self {
        Self {
            view,
            mode: Mode::Collapsed,
            offset: 0,
        }
    }

    /// Erase retained content when either workspace identity or generation changes.
    /// Xóa nội dung giữ lại khi workspace identity hoặc generation thay đổi.
    pub fn invalidate(&mut self, binding: (u64, u64)) {
        if self.view.binding != binding {
            self.view.body.clear();
            self.view.diff.clear();
            self.view.preview.clear();
            self.view.hidden_lines = None;
            self.mode = Mode::Stale;
            self.offset = 0;
        }
    }

    /// Handle presentation keys; return only a confirmation intent, never invoke mutation.
    /// Xử lý phím hiển thị; chỉ trả ý định xác nhận, không gọi mutation.
    pub fn handle(&mut self, action: Action) -> bool {
        if matches!(action, Action::Close) {
            self.mode = Mode::Closed;
            return false;
        }
        if !self.view.ready || matches!(self.mode, Mode::Stale | Mode::Closed) {
            return false;
        }
        match action {
            Action::Toggle => {
                self.mode = if self.mode == Mode::Collapsed {
                    Mode::Expanded
                } else {
                    Mode::Collapsed
                };
                self.offset = 0;
            }
            Action::Diff => {
                self.mode = if self.mode == Mode::Diff {
                    Mode::Collapsed
                } else {
                    Mode::Diff
                };
                self.offset = 0;
            }
            Action::Collapse => {
                self.mode = Mode::Collapsed;
                self.offset = 0;
            }
            Action::Up => self.offset = self.offset.saturating_sub(1),
            Action::Down => self.offset = self.offset.saturating_add(1),
            Action::PageUp => self.offset = self.offset.saturating_sub(10),
            Action::PageDown => self.offset = self.offset.saturating_add(10),
            Action::Confirm => return true,
            Action::Close => {}
        }
        false
    }

    /// Render text without ANSI; machine-readable channels receive no display bytes.
    /// Render text không ANSI; kênh machine-readable không nhận byte hiển thị.
    pub fn render(
        &mut self,
        width: usize,
        height: usize,
        machine: bool,
        interactive: bool,
    ) -> String {
        if machine || self.mode == Mode::Closed {
            return String::new();
        }
        let width = width.clamp(8, 240);
        let mut out = clip_line(&self.view.summary, width, 2048).0;
        if self.mode == Mode::Stale {
            out.push_str("\nstale — cần tải lại");
            return out;
        }
        let lines = if !interactive || self.mode == Mode::Collapsed {
            &self.view.preview
        } else if self.mode == Mode::Diff {
            &self.view.diff
        } else {
            &self.view.body
        };
        let reflow: Vec<String> = lines.iter().flat_map(|line| wrap(line, width)).collect();
        let limit = if interactive { height.clamp(1, 200) } else { 3 };
        self.offset = self.offset.min(reflow.len().saturating_sub(limit));
        let offset = if interactive { self.offset } else { 0 };
        for line in reflow.iter().skip(offset).take(limit) {
            out.push('\n');
            out.push_str(line);
        }
        if let Some(hidden) = self.view.hidden_lines.filter(|v| *v > 0)
            && (!interactive || self.mode == Mode::Collapsed)
        {
            out.push_str(&format!(
                "\n… còn {hidden} dòng trong kết quả này chưa hiển thị"
            ));
        }
        if self.view.clipped {
            out.push_str("\n… nội dung hiển thị bị giới hạn");
        }
        if interactive {
            out.push_str("\n[v] mở rộng [↑↓] cuộn [Esc] thu gọn [d] diff [c] xác nhận [q] đóng");
        }
        out
    }
}

/// Reflow only retained safe text after resize; payload remains immutable.
/// Reflow chỉ text an toàn đã giữ sau resize; payload vẫn bất biến.
fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut cols = 0;
    for c in line.chars() {
        let w = c.width().unwrap_or(0);
        if cols + w > width {
            lines.push(std::mem::take(&mut current));
            cols = 0;
        }
        current.push(c);
        cols += w;
    }
    lines.push(current);
    lines
}
