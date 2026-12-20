//! Strict bounded host-harness checks for synthetic explanation facts; never a production authority.
//! Kiểm tra facts explanation tổng hợp bounded tại host harness; không là quyền production.

/// Bounded verdicts contain no transcript, source, identifiers or provider diagnostics.
/// Verdict bounded không chứa transcript, source, identifier hoặc diagnostic provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticVerdict {
    Pass,
    MissingFact,
    Invalid,
    Overflow,
    MissingTerminal,
    Unconfirmed,
}

/// Metadata for one host-selected read, not a raw MCP result or project source.
/// Metadata của một read do host chọn, không là result MCP thô hoặc source project.
#[derive(Clone, PartialEq, Eq)]
pub struct ReadFact<'a> {
    pub project: u64,
    pub invocation: u64,
    pub symbol: &'a str,
    pub checksum: &'a str,
    pub start: u32,
    pub end: u32,
}

/// Private bounded facts; checked construction must compare the expected and observed invocation.
/// Facts bounded private; tạo checked phải so sánh invocation dự kiến và quan sát được.
#[derive(Clone)]
pub struct FactBundle {
    symbol: String,
    checksum_prefix: String,
    start: u32,
    end: u32,
    correlation: String,
    valid: bool,
    checked: bool,
}
impl FactBundle {
    /// Construct semantic-only fixture facts; this constructor grants no acceptance provenance.
    /// Tạo facts fixture chỉ semantic; constructor này không cấp provenance nghiệm thu.
    pub fn new(symbol: &str, checksum: &str, start: u32, end: u32, correlation: &str) -> Self {
        let digest = checksum.strip_prefix("sha256:").unwrap_or(checksum);
        let valid = !symbol.is_empty()
            && symbol.len() <= 128
            && symbol
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && (12..=64).contains(&digest.len())
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && start > 0
            && end >= start
            && correlation.len() <= 20
            && correlation
                .parse::<u64>()
                .is_ok_and(|n| n > 0 && n.to_string() == correlation);
        Self {
            symbol: if valid {
                symbol.to_ascii_lowercase()
            } else {
                String::new()
            },
            checksum_prefix: if valid {
                digest[..12].to_ascii_lowercase()
            } else {
                String::new()
            },
            start,
            end,
            correlation: if valid {
                correlation.into()
            } else {
                String::new()
            },
            valid,
            checked: false,
        }
    }

    /// Accept only identical, current full-checksum facts after the host validates tool correlation.
    /// Chỉ nhận facts giống hệt có checksum đầy đủ hiện hành sau khi host kiểm tra correlation tool.
    /// The caller owns tool-chain validation; equality alone cannot attest a production tool execution.
    /// Caller chịu trách nhiệm kiểm tra tool chain; equality không tự chứng nhận tool production đã chạy.
    pub fn checked(
        expected: &ReadFact<'_>,
        observed: &ReadFact<'_>,
        correlated: bool,
    ) -> Result<Self, SemanticVerdict> {
        if !correlated
            || expected != observed
            || expected.project == 0
            || expected.invocation == 0
            || expected
                .checksum
                .strip_prefix("sha256:")
                .unwrap_or(expected.checksum)
                .len()
                != 64
        {
            return Err(SemanticVerdict::Invalid);
        }
        let mut facts = Self::new(
            expected.symbol,
            expected.checksum,
            expected.start,
            expected.end,
            &expected.invocation.to_string(),
        );
        if !facts.valid {
            return Err(SemanticVerdict::Invalid);
        }
        facts.checked = true;
        Ok(facts)
    }
}

/// A fixed grammar stores only one bounded token and matching position, never an explanation window.
/// Grammar cố định chỉ giữ một token bounded và vị trí khớp, không giữ cửa sổ explanation.
pub struct SemanticVerifier {
    facts: FactBundle,
    token: Vec<u8>,
    position: usize,
    bytes: usize,
    failure: Option<SemanticVerdict>,
}
impl SemanticVerifier {
    /// Start a verifier with at most 128 bytes of transient token state.
    /// Khởi tạo verifier với tối đa 128 byte trạng thái token tạm.
    pub fn new(facts: FactBundle) -> Self {
        let failure = (!facts.valid).then_some(SemanticVerdict::Invalid);
        Self {
            facts,
            token: Vec::new(),
            position: 0,
            bytes: 0,
            failure,
        }
    }

    /// Consume ASCII facts; preserve token boundaries across arbitrary stream chunks.
    /// Nhận facts ASCII; giữ boundary token qua các chunk stream tùy ý.
    pub fn feed(&mut self, chunk: &str) {
        self.feed_bytes(chunk.as_bytes());
    }

    /// Normalize ASCII case, whitespace and .,:;= punctuation only; reject all other bytes.
    /// Chỉ chuẩn hóa hoa thường ASCII, whitespace và dấu .,:;=; từ chối mọi byte khác.
    /// Non-ASCII, malformed UTF-8 and incomplete UTF-8 are rejected without retaining raw bytes.
    /// Non-ASCII, UTF-8 lỗi hoặc thiếu đều bị từ chối mà không giữ byte thô.
    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        if self.failure.is_some() {
            return;
        }
        if bytes.len() > 4096usize.saturating_sub(self.bytes) {
            self.fail(SemanticVerdict::Overflow);
            return;
        }
        self.bytes += bytes.len();
        for &byte in bytes {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                if self.token.len() == 128 {
                    self.fail(SemanticVerdict::Overflow);
                    return;
                }
                self.token.push(byte.to_ascii_lowercase());
            } else if byte.is_ascii_whitespace() || b".,:;=".contains(&byte) {
                self.consume();
            } else {
                self.fail(SemanticVerdict::Invalid);
            }
            if self.failure.is_some() {
                return;
            }
        }
    }

    /// Return the semantic-only verdict; terminal is separate and is never inferred from text.
    /// Trả verdict chỉ semantic; terminal riêng biệt và không bao giờ suy từ text.
    pub fn finish(&self, terminal: bool) -> SemanticVerdict {
        let mut tail = Self {
            facts: self.facts.clone(),
            token: self.token.clone(),
            position: self.position,
            bytes: self.bytes,
            failure: self.failure,
        };
        tail.consume();
        if let Some(failure) = tail.failure {
            return failure;
        }
        if !terminal {
            return SemanticVerdict::MissingTerminal;
        }
        if tail.position != 9 {
            SemanticVerdict::MissingFact
        } else {
            SemanticVerdict::Pass
        }
    }

    /// Require trusted facts, terminal, completed cleanup and successful child exit independently.
    /// Yêu cầu facts tin cậy, terminal, cleanup hoàn tất và child exit thành công độc lập.
    pub fn finish_acceptance(&self, terminal: bool, cleanup: bool, exit: bool) -> SemanticVerdict {
        let semantic = self.finish(terminal);
        if semantic != SemanticVerdict::Pass {
            return semantic;
        }
        if !self.facts.checked || !cleanup || !exit {
            SemanticVerdict::Unconfirmed
        } else {
            SemanticVerdict::Pass
        }
    }

    /// Erase partial token on failure and preserve the first bounded failure reason.
    /// Xóa token dở khi lỗi và giữ lý do lỗi bounded đầu tiên.
    fn fail(&mut self, verdict: SemanticVerdict) {
        self.token.clear();
        self.failure.get_or_insert(verdict);
    }

    /// Consume exactly one fact token; duplicates and contradictory suffixes cannot be ignored.
    /// Tiêu thụ đúng một token fact; không bỏ qua duplicate hoặc suffix mâu thuẫn.
    fn consume(&mut self) {
        if self.token.is_empty() || self.failure.is_some() {
            return;
        }
        let expected = match self.position {
            0 => "symbol".to_owned(),
            1 => self.facts.symbol.clone(),
            2 => "checksum".to_owned(),
            3 => self.facts.checksum_prefix.clone(),
            4 => "range".to_owned(),
            5 => self.facts.start.to_string(),
            6 => self.facts.end.to_string(),
            7 => "correlation".to_owned(),
            8 => self.facts.correlation.clone(),
            _ => {
                self.fail(SemanticVerdict::Invalid);
                return;
            }
        };
        if self.token != expected.as_bytes() {
            self.fail(SemanticVerdict::MissingFact);
            return;
        }
        self.token.clear();
        self.position += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHA: &str = "abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890";
    const TEXT: &str = "symbol synthetic_sum checksum abcdef123456 range 2 2 correlation 3";

    /// Supply deterministic metadata only; never imply these unit facts came from a real tool.
    /// Cấp riêng metadata xác định; không ngụ ý facts unit này đến từ tool thật.
    fn read_fact() -> ReadFact<'static> {
        ReadFact {
            project: 1,
            invocation: 3,
            symbol: "synthetic_sum",
            checksum: SHA,
            start: 2,
            end: 2,
        }
    }

    /// Create a host-check fixture verifier for parser and acceptance-gate tests.
    /// Tạo verifier fixture host-check cho test parser và gate nghiệm thu.
    fn verifier() -> SemanticVerifier {
        let fact = read_fact();
        SemanticVerifier::new(FactBundle::checked(&fact, &fact, true).unwrap())
    }

    /// Reject oversized, noncanonical or invalid metadata instead of truncating it into valid facts.
    /// Chặn metadata quá dài, không canonical hoặc lỗi thay vì cắt thành facts hợp lệ.
    #[test]
    fn semantic_constructor_bounds() {
        for (symbol, sha, correlation) in [
            ("x".repeat(129), SHA.to_owned(), "3".to_owned()),
            ("synthetic_sum".to_owned(), "x".repeat(64), "3".to_owned()),
            (
                "synthetic_sum".to_owned(),
                SHA.to_owned(),
                "0".repeat(10000) + "3",
            ),
            ("synthetic_sum".to_owned(), SHA.to_owned(), "03".to_owned()),
        ] {
            let mut verifier =
                SemanticVerifier::new(FactBundle::new(&symbol, &sha, 2, 2, &correlation));
            verifier.feed(TEXT);
            assert_eq!(verifier.finish(true), SemanticVerdict::Invalid);
        }
    }

    /// Every split point preserves exactly the same fact verdict without retaining a transcript.
    /// Mọi điểm chia chunk giữ cùng verdict fact mà không giữ transcript.
    #[test]
    fn semantic_stream_split_and_normalization() {
        for split in 0..=TEXT.len() {
            let mut v = verifier();
            v.feed(&TEXT[..split]);
            v.feed(&TEXT[split..]);
            assert_eq!(v.finish_acceptance(true, true, true), SemanticVerdict::Pass);
            assert!(v.token.len() <= 128);
        }
        let mut v = verifier();
        v.feed("SYMBOL: synthetic_sum; CHECKSUM=abcdef123456, RANGE 2 2. CORRELATION 3.");
        assert_eq!(v.finish(true), SemanticVerdict::Pass);
    }

    /// Missing, foreign, ambiguous and duplicate facts fail regardless of earlier matching phrases.
    /// Facts thiếu, khác invocation, mơ hồ và trùng đều fail dù phrase trước đó đã khớp.
    #[test]
    fn semantic_negative_fact_matrix() {
        for text in [
            "checksum abcdef123456 range 2 2 correlation 3",
            "symbol synthetic_sum range 2 2 correlation 3",
            "symbol synthetic_sum checksum abcdef123456 correlation 3",
            "symbol other checksum abcdef123456 range 2 2 correlation 3",
            "symbol synthetic_sum checksum 000000000000 range 2 2 correlation 3",
            "symbol synthetic_sum checksum abcdef123456 range 2 3 correlation 3",
            "symbol synthetic_sum checksum abcdef123456 range 2 2 correlation 4",
            "not symbol synthetic_sum checksum abcdef123456 range 2 2 correlation 3",
        ] {
            let mut v = verifier();
            v.feed(text);
            assert_ne!(v.finish_acceptance(true, true, true), SemanticVerdict::Pass);
        }
        for suffix in [" symbol synthetic_sum", " correlation 4", " or maybe", " 3"] {
            let mut v = verifier();
            v.feed(TEXT);
            v.feed(suffix);
            assert_ne!(v.finish(true), SemanticVerdict::Pass);
        }
    }

    /// Reject invalid/truncated encoding, unfinished facts and both total-byte and token overflow.
    /// Chặn encoding lỗi/thiếu, facts dở và overflow tổng byte lẫn token.
    #[test]
    fn semantic_encoding_truncation_bounds() {
        for bytes in [&[0xff][..], &[0xe2, 0x82][..], &[0xc0, 0xaf][..]] {
            let mut v = verifier();
            v.feed(TEXT);
            v.feed_bytes(bytes);
            assert_eq!(v.finish(true), SemanticVerdict::Invalid);
        }
        for end in 0..TEXT.len() {
            let mut v = verifier();
            v.feed(&TEXT[..end]);
            assert_ne!(v.finish(true), SemanticVerdict::Pass);
        }
        for bytes in [vec![b'x'; 129], vec![b' '; 4097]] {
            let mut v = verifier();
            v.feed_bytes(&bytes);
            assert_eq!(v.finish(true), SemanticVerdict::Overflow);
            assert!(v.token.is_empty());
        }
    }

    /// Tool metadata from another project/invocation or an uncorrelated result never creates facts.
    /// Metadata tool khác project/invocation hoặc result chưa correlation không tạo được facts.
    #[test]
    fn semantic_tool_binding_guards() {
        let expected = read_fact();
        for observed in [
            ReadFact {
                project: 2,
                ..read_fact()
            },
            ReadFact {
                invocation: 4,
                ..read_fact()
            },
            ReadFact {
                symbol: "other",
                ..read_fact()
            },
            ReadFact {
                checksum: "0000000000000000000000000000000000000000000000000000000000000000",
                ..read_fact()
            },
            ReadFact {
                end: 3,
                ..read_fact()
            },
        ] {
            assert!(FactBundle::checked(&expected, &observed, true).is_err());
        }
        assert!(FactBundle::checked(&expected, &expected, false).is_err());
        for fact in [
            ReadFact {
                project: 0,
                ..read_fact()
            },
            ReadFact {
                invocation: 0,
                ..read_fact()
            },
            ReadFact {
                checksum: "abc",
                ..read_fact()
            },
            ReadFact {
                start: 0,
                ..read_fact()
            },
            ReadFact {
                symbol: "",
                ..read_fact()
            },
        ] {
            assert!(FactBundle::checked(&fact, &fact, true).is_err());
        }
    }

    /// Semantic-only success cannot bypass terminal, trusted provenance, cleanup or exit gates.
    /// Success chỉ semantic không vượt gate terminal, provenance tin cậy, cleanup hoặc exit.
    #[test]
    fn semantic_completion_gates() {
        let mut v = verifier();
        v.feed(TEXT);
        assert_eq!(
            v.finish_acceptance(false, true, true),
            SemanticVerdict::MissingTerminal
        );
        assert_eq!(
            v.finish_acceptance(true, false, true),
            SemanticVerdict::Unconfirmed
        );
        assert_eq!(
            v.finish_acceptance(true, true, false),
            SemanticVerdict::Unconfirmed
        );
        let mut unchecked = SemanticVerifier::new(FactBundle::new("synthetic_sum", SHA, 2, 2, "3"));
        unchecked.feed(TEXT);
        assert_eq!(unchecked.finish(true), SemanticVerdict::Pass);
        assert_eq!(
            unchecked.finish_acceptance(true, true, true),
            SemanticVerdict::Unconfirmed
        );
    }
}
