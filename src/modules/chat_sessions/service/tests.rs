//! Offline ID, JSONL and context projection acceptance.
//! Nghiệm thu offline ID, JSONL và projection context.

use super::*;

#[path = "database_tests.rs"]
mod database_tests;

#[path = "history_tests.rs"]
mod history_tests;

#[path = "context_tests.rs"]
mod context_tests;

/// Build deterministic test exchange with escaped multiline text.
/// Tạo lượt test xác định với text nhiều dòng được escape.
fn turn(sequence: u64) -> ChatTurn {
    ChatTurn {
        usage: None,
        schema_version: 1,
        sequence,
        request_id: format!("{sequence:012x}"),
        owner: ChatTurnOwner {
            content: "xin chào\nline two".into(),
            created_at: "now".into(),
        },
        agent: Some(ChatTurnAgent {
            content: "hello".into(),
            profile_id: 1,
            provider: "openai".into(),
            model: "fixture".into(),
            created_at: "now".into(),
            usage: None,
        }),
        status: "completed".into(),
        error_code: None,
    }
}

/// Verify short cryptographic IDs and reject path injection or uppercase IDs.
/// Kiểm tra ID cryptographic ngắn và từ chối path injection hoặc chữ hoa.
#[test]
fn session_ids_and_paths() {
    let ids = (0..256)
        .map(|_| new_id().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), 256);
    for id in ids {
        assert_eq!(id.len(), 12);
        assert!(store::path(&id).unwrap().ends_with(".jsonl"));
    }
    for id in [
        "",
        "../secretsxx",
        "ABCDEF123456",
        "0123456789ab/",
        "gggggggggggg",
    ] {
        assert!(store::validate_id(id).is_err());
    }
}

/// Verify JSONL round trips as one physical line per exchange and detects corruption.
/// Kiểm tra JSONL round trip một dòng vật lý mỗi lượt và phát hiện hỏng.
#[test]
fn session_jsonl_contract() {
    let bytes = store::encode(&[turn(1), turn(2)]).unwrap();
    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 2);
    let restored = store::decode(&bytes, 2).unwrap();
    assert_eq!(restored[0].owner.content, "xin chào\nline two");
    assert!(store::decode(&bytes, 1).is_err());
    assert!(store::decode(&bytes[..bytes.len() - 1], 2).is_err());
    assert!(store::encode(&[turn(2)]).is_err());
    let mut invalid = turn(1);
    invalid.agent = None;
    assert!(store::encode(&[invalid]).is_err());
}

/// Failed turns remain in the transcript but never create invalid provider role ordering.
/// Lượt lỗi giữ trong transcript nhưng không làm sai thứ tự role provider.
#[test]
fn session_history_projection() {
    let mut failed = turn(2);
    failed.agent = None;
    failed.status = "failed".into();
    failed.error_code = Some("UPSTREAM_FAILED".into());
    let history = provider_history(&[turn(1), failed], "continue", None).unwrap();
    assert_eq!(history.messages.len(), 3);
    assert_eq!(history.messages[2].content, "continue");
    assert!(provider_history(&[], " ", None).is_err());
}

/// Hold normal admission until startup recovery explicitly publishes readiness.
/// Giữ admission thường tới khi recovery startup công bố trạng thái sẵn sàng.
#[tokio::test]
async fn startup_recovery_gate_blocks_until_finished() {
    let gate = StartupRecovery::default();
    gate.begin();
    let waiter = gate.clone();
    let task = tokio::spawn(async move { waiter.wait().await });
    tokio::task::yield_now().await;
    assert!(!task.is_finished());
    gate.finish();
    tokio::time::timeout(std::time::Duration::from_secs(1), task)
        .await
        .expect("startup recovery gate did not open")
        .expect("startup recovery waiter panicked");
}
