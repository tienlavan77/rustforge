//! Offline runner to signed child artifact to real MCP coverage; loopback transport exists only in cfg(test).
//! Test offline runner qua child artifact đã ký tới MCP thật; transport loopback chỉ có trong cfg(test).

use super::n5::calls;
use super::*;
use crate::{
    config::Settings,
    modules::{
        agent::{
            acceptance::live_runner::{AcceptanceRunner, Approval, RunnerConfig},
            bridge::tests::Fixture,
        },
        auth::token::generate_access_token,
        files::{checksum, service::FileService},
    },
};

/// Exercise all four scenarios through the same runner/issuer/IPC/child/collector paths with a test-only provider.
/// Kiểm tra bốn scenario qua cùng đường runner/issuer/IPC/child/collector bằng provider chỉ test.
#[tokio::test]
async fn native_r12_runner_child_offline_scenarios() {
    let mut seed = Fixture::new().await;
    let project = seed.project(b"owned host fixture\n").await;
    let result=std::panic::AssertUnwindSafe(async {
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address=listener.local_addr().unwrap();
        let endpoint=format!("https://{address}/v1/messages");
        let text=|answer:&str|{
            let mut frames=text_frames();
            frames[3]=json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":answer}});
            frames
        };
        let sha=checksum::calculate(b"//! Synthetic sum.\n//! Cong tong hop.\n/// Sum values.\n/// Cong gia tri.\npub fn synthetic_sum(a:i32,b:i32)->i32 { a+b }\n");
        let scripted=vec![
            calls(vec![("search","code_search",json!({"query":"synthetic_sum","limit":2}))]),
            calls(vec![("code","code_read",json!({"path":"src/lib.rs","symbol":"synthetic_sum","expected_sha256":sha}))]),
            calls(vec![("range","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
            text("synthetic_sum returns the sum of its two input values."),
            calls(vec![("edit","edit_file",json!({"path":"sample.md","old_string":"ORIGINAL","new_string":"STAGED"}))]),
            calls(vec![("overlay","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
            text("Staged content is visible only in overlay."),
            text("A real test delta then wait for cancellation.").into_iter().take(4).collect(),
            calls(vec![("cancel-read","file_read",json!({"path":"sample.md","start_line":2,"end_line":2}))]),
        ];
        let server=tokio::spawn(async move{
            let mut count=0u32;
            for (round,frames) in scripted.into_iter().enumerate(){
                let (mut peer,_)=timeout(Duration::from_secs(30),listener.accept()).await.unwrap().unwrap();
                let raw=capture(&mut peer).await;
                super::n6r4::check_headers(&raw);
                count+=1;
                peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                for value in frames{peer.write_all(&frame(value,false)).await.unwrap();}
                if round==7 {
                    let mut byte=[0];
                    assert_eq!(timeout(Duration::from_secs(10),peer.read(&mut byte)).await.unwrap().unwrap(),0);
                }
            }
            count
        });
        seed.files.write_file(project,"provider.env",format!("ANTHROPIC_API_KEY=KEY_SENTINEL\nFORGERUST_CLAUDE_MODEL=synthetic\nFORGERUST_NATIVE_ALLOWED_MODELS=synthetic\nFORGERUST_NATIVE_PROTOCOL=anthropic-messages\nFORGERUST_CLAUDE_BASE_URL={endpoint}\n").as_bytes(),None).await.unwrap();
        let root=seed.files.resolve_search_scope(project,None).await.unwrap().project_root;
        let settings=Settings::from_env().unwrap();
        let token=generate_access_token(seed.actor,&settings.auth).unwrap().access_token;
        let binary=std::env::current_exe().unwrap();
        let config=RunnerConfig{binary_sha256:FileService::native_artifact_sha(&binary).unwrap(),binary,
            source_manifest:std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-acceptance-inventory.json"),source_manifest_sha256:checksum::calculate(include_bytes!("../../../../../tests/fixtures/native-acceptance-inventory.json")),provider_file:root.join("provider.env"),
            max_cost_microusd:1,provider_budget_reference:"test-transport-no-billing".into()};
        let mut runner=AcceptanceRunner::default();
        let report=runner.run(seed.pool.clone(),settings.auth,token,config,|m|async move{
            // Consent covers only this cfg(test) loopback artifact; this is never live provider evidence.
            // Consent chỉ cho artifact loopback cfg(test) này; không phải evidence provider live.
            Some(Approval::from_input(&m, &m.approval_prompt().unwrap()).unwrap())
        }).await.unwrap();
        runner.shutdown().await.unwrap();
        assert!(report.cleanup&&report.preflight);
        for case in &report.cases {assert_eq!(case.status,"PASS live","offline simulation failed at {}",case.case);}
        assert_eq!(report.cases.iter().map(|c|c.requests.unwrap()).collect::<Vec<_>>(),[4,3,1,1]);
        assert_eq!(server.await.unwrap(),9);
        let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name=?")
            .bind(&report.manifest.schema).fetch_one(&seed.pool).await.unwrap();
        assert_eq!(exists,0);
    }).catch_unwind().await;
    seed.cleanup().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
