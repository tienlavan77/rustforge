//! Parser boundary tests for SKILL.md metadata and references.
//! Kiểm thử parser cho metadata và references SKILL.md.

use forgerust::modules::skills::{
    error::SkillError,
    parser::{parse_reference, parse_skill},
};

/// Parse current and extended frontmatter plus headings deterministically.
/// Parse frontmatter hiện tại/mở rộng và headings deterministic.
#[test]
fn parses_frontmatter_headings_and_checksum() {
    let parsed = parse_skill("coder", "SKILL.md", b"---\nname: Coder\ndescription: Rules\nversion: \"2\"\nlanguages:\n  - rust\ntasks:\n  - code\npriority: 10\nprecedence: global\n---\n# Title\n## Detail\n").unwrap();
    assert_eq!(parsed.version, "2");
    assert_eq!(parsed.languages, vec!["rust"]);
    assert_eq!(parsed.headings[0].title, "Title");
    assert_eq!(parsed.headings[1].level, 2);
    assert!(!parsed.content_checksum.is_empty());
}

/// Reject missing metadata, duplicate keys, and malformed delimiters.
/// Từ chối metadata thiếu, key trùng và delimiter sai.
#[test]
fn rejects_invalid_frontmatter_without_panic() {
    assert!(matches!(
        parse_skill("x", "SKILL.md", b"# no frontmatter"),
        Err(SkillError::InvalidMetadata(_))
    ));
    assert!(
        parse_skill(
            "x",
            "SKILL.md",
            b"---\nname: x\nname: y\ndescription: z\n---\n"
        )
        .is_err()
    );
    assert!(parse_skill("x", "SKILL.md", b"---\nname: x\n").is_err());
    assert!(
        parse_skill(
            "x",
            "SKILL.md",
            b"---\nname: x\ndescription: y\nprecedence: local\n---\n"
        )
        .is_err()
    );
}

/// Reject references escaping the allowed skill root.
/// Từ chối reference thoát khỏi skill root.
#[test]
fn rejects_reference_escape() {
    assert!(parse_reference("coder/references/../outside.md", b"secret").is_err());
    assert!(parse_reference("/outside.md", b"secret").is_err());
}
