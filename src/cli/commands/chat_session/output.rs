//! Padded word-wrapped conversation output, independent from the input composer.
//! Output hội thoại có đệm và ngắt theo từ, độc lập với khung nhập.
use super::*;
use unicode_width::UnicodeWidthStr;

/// Wrap display lines at whitespace; oversized tokens alone may span multiple lines.
/// Ngắt dòng hiển thị tại khoảng trắng; chỉ token quá dài mới phải tách dòng.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut result = Vec::new();
    for line in text.split('\n') {
        let indent: String = line.chars().take_while(|c| *c == ' ').collect();
        let indent = " ".repeat(indent.len().min(width / 2));
        let mut row = indent.clone();
        for word in line.split_whitespace() {
            let occupied = UnicodeWidthStr::width(row.as_str());
            let word_width = UnicodeWidthStr::width(word);
            if occupied > indent.len() && occupied + 1 + word_width > width {
                result.push(row);
                row = indent.clone();
            }
            if row.len() > indent.len() {
                row.push(' ');
            }
            for ch in word.chars() {
                if UnicodeWidthStr::width(row.as_str()) + ch.width().unwrap_or(0) > width {
                    result.push(row);
                    row = indent.clone();
                }
                row.push(ch);
            }
        }
        result.push(row);
    }
    result
}

/// Print padded conversation rows with CRLF in raw and cooked terminals.
/// In dòng hội thoại có đệm bằng CRLF trên terminal raw và cooked.
pub(super) fn print(text: &str) {
    let text = super::safe_chat_text(text);
    if io::stdout().is_terminal() {
        let width = size().map(|(w, _)| w as usize).unwrap_or(80);
        let pad = if width >= 10 { 2 } else { 0 };
        let rows = wrap(&text, width.saturating_sub(pad * 2 + 1));
        let mut out = io::stdout().lock();
        for row in rows {
            let _ = write!(out, "\r{}{}\r\n", " ".repeat(pad), row);
        }
        let _ = out.flush();
    } else {
        println!("{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Keep words, indentation, Unicode width and blank lines within output margins.
    /// Giữ từ, thụt dòng, độ rộng Unicode và dòng trống trong lề output.
    #[test]
    fn conversation_wrap() {
        assert_eq!(wrap("hello world", 8), vec!["hello", "world"]);
        assert_eq!(wrap("  hello world", 9), vec!["  hello", "  world"]);
        assert_eq!(wrap("chào bạn nhé", 8), vec!["chào bạn", "nhé"]);
        assert_eq!(wrap("界界 abc", 6), vec!["界界", "abc"]);
        assert_eq!(wrap("a\n\nb", 8), vec!["a", "", "b"]);
        assert!(wrap("abcdefghijklmnop", 6).iter().all(|s| s.width() <= 6));
    }
}
