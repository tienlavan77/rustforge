//! Ordered transcript state with a single mutable tail and immutable scrollback publication.
//! State hội thoại có thứ tự, tail thay đổi và xuất scrollback bất biến.
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
struct Entry {
    text: String,
    emitted: usize,
    sealed: bool,
}

/// Keep logical text for the pager while publishing each prefix exactly once.
/// Giữ text logical cho pager và chỉ xuất mỗi prefix một lần.
#[derive(Default)]
pub(super) struct DisplayModel {
    entries: Vec<Entry>,
    tools: HashMap<String, usize>,
    frontier: usize,
}
impl DisplayModel {
    /// Seal the previous segment before starting a new ordered block.
    /// Khép segment trước khi bắt đầu block có thứ tự mới.
    pub(super) fn push(&mut self, text: String) {
        self.seal();
        self.entries.push(Entry {
            text,
            ..Entry::default()
        });
    }
    /// Append streaming text to its current segment, preserving already published bytes.
    /// Nối text stream vào segment hiện tại, giữ byte đã xuất.
    pub(super) fn append(&mut self, text: &str) {
        if let Some(entry) = self.entries.last_mut() {
            entry.text.push_str(text);
            entry.sealed = false;
            self.frontier = self.frontier.min(self.entries.len() - 1);
        } else {
            self.push(text.to_owned());
        }
    }
    /// Freeze the active segment when a turn or block is complete.
    /// Khép segment active khi turn hoặc block hoàn tất.
    pub(super) fn seal(&mut self) {
        if let Some(entry) = self.entries.last_mut() {
            entry.sealed = true;
        }
    }
    /// Replace an unprinted call or append a correlated result after immutable output.
    /// Thay call chưa in hoặc nối result có correlation sau output bất biến.
    pub(super) fn tool(&mut self, id: &str, text: String) {
        let text = text
            .lines()
            .map(|line| format!("    {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(&index) = self.tools.get(id) {
            if self.entries[index].emitted == 0 {
                self.entries[index].text = text;
                self.entries[index].sealed = true;
                return;
            }
            let summary = text
                .lines()
                .find(|line| line.trim_start().starts_with('└'))
                .unwrap_or(text.trim());
            self.push(format!("\n    {summary} · tool {id}\n"));
            self.seal();
        } else {
            self.push(text);
            self.tools.insert(id.to_owned(), self.entries.len() - 1);
        }
    }
    /// Return the full logical transcript for the optional pager.
    /// Trả transcript logical đầy đủ cho pager tùy chọn.
    pub(super) fn transcript(&self) -> String {
        self.entries
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// Publish sealed blocks and overflow lines, keeping a bounded editable tail.
    /// Xuất block đã khép và dòng dư, giữ tail chỉnh sửa có giới hạn.
    pub(super) fn publish(&mut self, width: usize, tail_rows: usize) -> (Vec<String>, Vec<String>) {
        let mut published = Vec::new();
        while self.frontier < self.entries.len() {
            let entry = &mut self.entries[self.frontier];
            let rows = wrap_rows(&entry.text[entry.emitted..], width.max(1));
            let count = if entry.sealed {
                rows.len()
            } else {
                rows.len().saturating_sub(tail_rows)
            };
            for (row, _) in rows.iter().take(count) {
                published.push(row.clone());
            }
            if let Some((_, bytes)) = rows.get(count.wrapping_sub(1)) {
                entry.emitted += bytes;
            }
            if entry.sealed {
                self.frontier += 1;
            } else {
                break;
            }
        }
        let tail = self.entries[self.frontier..]
            .iter()
            .flat_map(|entry| {
                wrap_rows(&entry.text[entry.emitted..], width.max(1))
                    .into_iter()
                    .map(|(row, _)| row)
            })
            .collect();
        (published, tail)
    }
}

/// Wrap at word boundaries while tracking exact UTF-8 offsets, including consumed newlines.
/// Ngắt ở ranh giới từ, giữ offset UTF-8 chính xác gồm newline đã dùng.
pub(super) fn wrap_rows(text: &str, width: usize) -> Vec<(String, usize)> {
    let mut rows = Vec::new();
    let mut base = 0;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let mut start = 0;
        while start < content.len() {
            let mut used = 0;
            let mut end = start;
            let mut space = None;
            for (offset, grapheme) in content[start..].grapheme_indices(true) {
                if used + grapheme.width() > width {
                    break;
                }
                if grapheme.chars().all(char::is_whitespace) && end > start {
                    space = Some(start + offset + grapheme.len());
                }
                used += grapheme.width();
                end = start + offset + grapheme.len();
            }
            if end == start {
                end += content[start..]
                    .graphemes(true)
                    .next()
                    .map(str::len)
                    .unwrap_or(0);
            } else if end < content.len() {
                end = space.unwrap_or(end);
            }
            let row = &content[start..end];
            let consumed = if end == content.len() {
                line.len()
            } else {
                end
            };
            rows.push((
                if row.width() > width {
                    "�".into()
                } else {
                    row.to_owned()
                },
                base + consumed,
            ));
            start = end;
        }
        if content.is_empty() {
            rows.push((String::new(), base + line.len()));
        }
        base += line.len();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Keep deltas visible without replaying the already published prefix.
    /// Giữ delta hiển thị mà không in lặp prefix đã xuất.
    #[test]
    fn streaming_and_publication() {
        let mut model = DisplayModel::default();
        model.push("first".into());
        assert_eq!(model.publish(40, 3), (vec![], vec!["first".into()]));
        model.append(" second");
        assert_eq!(model.publish(40, 3).1, ["first second"]);
        model.seal();
        assert_eq!(model.publish(40, 3).0, ["first second"]);
        assert!(model.publish(40, 3).0.is_empty());
        model.append("\nfooter");
        model.seal();
        assert_eq!(model.publish(40, 3).0, ["", "footer"]);
    }
    /// Preserve tool and intervening text order when an older call completes.
    /// Giữ thứ tự tool và text xen giữa khi call trước hoàn tất.
    #[test]
    fn interleaved_tool_result() {
        let mut model = DisplayModel::default();
        model.tool("a", "read README".into());
        model.push("thinking".into());
        assert!(
            model
                .publish(40, 3)
                .0
                .iter()
                .any(|line| line.contains("read README"))
        );
        model.tool("a", "✓ read README\n  └ done".into());
        let (stable, tail) = model.publish(40, 3);
        assert!(stable.iter().any(|line| line.contains("thinking")));
        assert!(stable.iter().any(|line| line.contains("done")));
        assert!(tail.is_empty());
        assert!(model.transcript().contains("read README"));
    }
    /// Bound long active output and consume Unicode offsets without losing any characters.
    /// Giới hạn output active dài, dùng offset Unicode không làm mất ký tự.
    #[test]
    fn overflow_unicode() {
        let text = "chào bạn 👩‍💻\n".repeat(40);
        let mut model = DisplayModel::default();
        model.push(text.clone());
        let (published, tail) = model.publish(12, 3);
        assert!(tail.len() <= 3);
        assert!(!published.is_empty());
        model.seal();
        let (last, _) = model.publish(12, 3);
        let reconstructed = published
            .into_iter()
            .chain(last)
            .collect::<Vec<_>>()
            .join("");
        assert_eq!(reconstructed, text.replace('\n', ""));
    }
}
