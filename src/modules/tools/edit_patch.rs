//! Strict bounded unified patch parsing and deterministic whole-file unified hunks.
//! Parse unified patch bounded nghiêm ngặt và tạo unified hunk toàn file deterministic.

use super::edit_overlay::{EditWorkspaceError, validate_stage_path};

pub(super) struct Patch {
    pub path: String,
    create: bool,
    delete: bool,
    hunks: Vec<Hunk>,
}
struct Hunk {
    old_start: usize,
    old_count: usize,
    new_start: usize,
    new_count: usize,
    lines: Vec<(u8, String)>,
}

/// Parse a signed unified hunk range with explicit overflow and zero-position validation.
/// Parse range hunk unified có dấu, kiểm chứng overflow và vị trí zero.
fn range(value: &str, sign: char) -> Result<(usize, usize), EditWorkspaceError> {
    let value = value
        .strip_prefix(sign)
        .ok_or(EditWorkspaceError::Conflict)?;
    let (start, count) = value.split_once(',').unwrap_or((value, "1"));
    let start = start
        .parse::<usize>()
        .map_err(|_| EditWorkspaceError::Conflict)?;
    let count = count
        .parse::<usize>()
        .map_err(|_| EditWorkspaceError::Conflict)?;
    if count > 65536 || start > 1_000_000 || (start == 0 && count > 0) {
        return Err(EditWorkspaceError::Conflict);
    }
    Ok((start, count))
}

/// Accept standard same-path unified diffs and /dev/null creation/deletion, rejecting fuzzy grammar.
/// Chấp nhận unified diff cùng path và tạo/xóa /dev/null, từ chối grammar fuzzy.
pub(super) fn parse(text: &str) -> Result<Vec<Patch>, EditWorkspaceError> {
    if text.len() > 256 * 1024 {
        return Err(EditWorkspaceError::QuotaExceeded);
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.len() > 65536 {
        return Err(EditWorkspaceError::QuotaExceeded);
    }
    let mut patches = Vec::new();
    let mut cursor = 0;
    let mut hunk_count = 0;
    while cursor < lines.len() {
        let old = lines[cursor]
            .strip_prefix("--- ")
            .ok_or(EditWorkspaceError::Conflict)?
            .trim_end_matches('\n');
        cursor += 1;
        let new = lines
            .get(cursor)
            .and_then(|s| s.strip_prefix("+++ "))
            .ok_or(EditWorkspaceError::Conflict)?
            .trim_end_matches('\n');
        cursor += 1;
        let create = old == "/dev/null";
        let delete = new == "/dev/null";
        if create && delete {
            return Err(EditWorkspaceError::Conflict);
        }
        let old = old.strip_prefix("a/").unwrap_or(old);
        let new = new.strip_prefix("b/").unwrap_or(new);
        if !create && !delete && old != new {
            return Err(EditWorkspaceError::Conflict);
        }
        let path = validate_stage_path(if delete { old } else { new })?;
        if patches.iter().any(|p: &Patch| p.path == path) || patches.len() >= 256 {
            return Err(EditWorkspaceError::Conflict);
        }
        let mut hunks = Vec::new();
        while cursor < lines.len() && lines[cursor].starts_with("@@ ") {
            hunk_count += 1;
            if hunk_count > 1024 {
                return Err(EditWorkspaceError::QuotaExceeded);
            }
            let header = lines[cursor].trim_end_matches('\n');
            let mut parts = header.split_whitespace();
            if parts.next() != Some("@@") {
                return Err(EditWorkspaceError::Conflict);
            }
            let (old_start, old_count) =
                range(parts.next().ok_or(EditWorkspaceError::Conflict)?, '-')?;
            let (new_start, new_count) =
                range(parts.next().ok_or(EditWorkspaceError::Conflict)?, '+')?;
            if parts.next() != Some("@@") {
                return Err(EditWorkspaceError::Conflict);
            }
            cursor += 1;
            let mut body: Vec<(u8, String)> = Vec::new();
            let (mut old_seen, mut new_seen) = (0, 0);
            while old_seen < old_count || new_seen < new_count {
                let line = lines.get(cursor).ok_or(EditWorkspaceError::Conflict)?;
                let sign = *line
                    .as_bytes()
                    .first()
                    .ok_or(EditWorkspaceError::Conflict)?;
                match sign {
                    b' ' => {
                        old_seen += 1;
                        new_seen += 1;
                    }
                    b'-' => old_seen += 1,
                    b'+' => new_seen += 1,
                    _ => return Err(EditWorkspaceError::Conflict),
                }
                if old_seen > old_count || new_seen > new_count {
                    return Err(EditWorkspaceError::Conflict);
                }
                body.push((sign, line[1..].to_owned()));
                cursor += 1;
                if lines
                    .get(cursor)
                    .is_some_and(|s| s.trim_end_matches('\n') == "\\ No newline at end of file")
                {
                    if let Some((_, text)) = body.last_mut() {
                        if !text.ends_with('\n') {
                            return Err(EditWorkspaceError::Conflict);
                        }
                        text.pop();
                    }
                    cursor += 1;
                }
            }
            hunks.push(Hunk {
                old_start,
                old_count,
                new_start,
                new_count,
                lines: body,
            });
        }
        // Empty files have no hunk, but only create/delete has meaningful empty-file semantics.
        // File rỗng không có hunk, nhưng chỉ create/delete có semantics file rỗng rõ ràng.
        if hunks.is_empty() && !create && !delete {
            return Err(EditWorkspaceError::Conflict);
        }
        patches.push(Patch {
            path,
            create,
            delete,
            hunks,
        });
    }
    if patches.is_empty() {
        return Err(EditWorkspaceError::Conflict);
    }
    Ok(patches)
}

impl Patch {
    /// Apply exact context and offsets without modifying live workspace state or accepting overlap.
    /// Áp dụng context và offset chính xác, không đổi workspace live hoặc chấp nhận overlap.
    pub(super) fn apply(
        &self,
        current: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>, EditWorkspaceError> {
        if self.create != current.is_none() {
            return Err(EditWorkspaceError::Conflict);
        }
        let text = std::str::from_utf8(current.unwrap_or_default())
            .map_err(|_| EditWorkspaceError::Conflict)?;
        let source: Vec<&str> = text.split_inclusive('\n').collect();
        let mut output = String::new();
        let (mut consumed, mut output_lines) = (0usize, 0usize);
        for h in &self.hunks {
            let offset = if h.old_count == 0 {
                h.old_start
            } else {
                h.old_start - 1
            };
            let new_offset = if h.new_count == 0 {
                h.new_start
            } else {
                h.new_start - 1
            };
            if offset < consumed || offset > source.len() {
                return Err(EditWorkspaceError::Conflict);
            }
            for line in &source[consumed..offset] {
                output.push_str(line);
                output_lines += 1;
            }
            if output_lines != new_offset {
                return Err(EditWorkspaceError::Conflict);
            }
            consumed = offset;
            for (sign, text) in &h.lines {
                if *sign != b'+' {
                    if source.get(consumed) != Some(&text.as_str()) {
                        return Err(EditWorkspaceError::Conflict);
                    }
                    consumed += 1;
                }
                if *sign != b'-' {
                    output.push_str(text);
                    output_lines += 1;
                }
            }
        }
        for line in &source[consumed..] {
            output.push_str(line);
        }
        if self.delete {
            if !output.is_empty() {
                return Err(EditWorkspaceError::Conflict);
            }
            Ok(None)
        } else {
            Ok(Some(output.into_bytes()))
        }
    }
}

/// Emit deterministic valid unified whole-file hunks, preserving exact newline and empty-file state.
/// Tạo unified hunk toàn file hợp lệ deterministic, giữ chính xác newline và state file rỗng.
pub(super) fn diff(
    path: &str,
    old: Option<&[u8]>,
    new: Option<&[u8]>,
) -> Result<String, EditWorkspaceError> {
    if old == new {
        return Ok(String::new());
    }
    let old_text =
        std::str::from_utf8(old.unwrap_or_default()).map_err(|_| EditWorkspaceError::Conflict)?;
    let new_text =
        std::str::from_utf8(new.unwrap_or_default()).map_err(|_| EditWorkspaceError::Conflict)?;
    let old_lines: Vec<_> = old_text.split_inclusive('\n').collect();
    let new_lines: Vec<_> = new_text.split_inclusive('\n').collect();
    let old_path = if old.is_none() {
        "/dev/null".into()
    } else {
        format!("a/{path}")
    };
    let new_path = if new.is_none() {
        "/dev/null".into()
    } else {
        format!("b/{path}")
    };
    let mut result = format!("--- {old_path}\n+++ {new_path}\n");
    if old_lines.is_empty() && new_lines.is_empty() {
        return Ok(result);
    }
    result.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        usize::from(!old_lines.is_empty()),
        old_lines.len(),
        usize::from(!new_lines.is_empty()),
        new_lines.len()
    ));
    for (sign, lines) in [('-', old_lines), ('+', new_lines)] {
        for line in lines {
            result.push(sign);
            result.push_str(line);
            if !line.ends_with('\n') {
                result.push_str("\n\\ No newline at end of file\n");
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round-trip UTF-8, creation, deletion, empty files and missing final newlines.
    /// Round-trip UTF-8, tạo, xóa, file rỗng và không newline cuối.
    #[test]
    fn unified_diff_roundtrips_exact_bytes() {
        let cases: Vec<(Option<&[u8]>, Option<&[u8]>)> = vec![
            (Some(b"one\ntwo\n"), Some("một\nhai".as_bytes())),
            (None, Some(b"")),
            (Some(b""), None),
            (None, Some(b"new\n")),
            (Some(b"gone"), None),
        ];
        for (old, new) in cases {
            let d = diff("src/a.rs", old, new).unwrap();
            let patches = parse(&d).unwrap();
            assert_eq!(patches[0].apply(old).unwrap().as_deref(), new);
        }
    }

    /// Reject offset mismatch, invalid context, overlapping hunks and protected paths.
    /// Chặn sai offset, context không đúng, hunk chồng lấn và path được bảo vệ.
    #[test]
    fn patch_fails_closed_on_invalid_hunks() {
        for text in [
            "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-wrong\n+new\n",
            "--- a/a.rs\n+++ b/a.rs\n@@ -1 +2 @@\n-old\n+new\n",
            "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-old\n+new\n@@ -1 +2 @@\n-old\n+again\n",
        ] {
            assert!(parse(text).unwrap()[0].apply(Some(b"old\n")).is_err());
        }
        assert!(parse("--- /dev/null\n+++ b/.forgerust/edit-transactions/x\n").is_err());
        assert!(parse("--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1 @@\n-old\n+new\n").is_err());
    }
}
