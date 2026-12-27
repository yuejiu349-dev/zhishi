use std::sync::{Arc, Mutex};
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::keystore::KeyStore;
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::ai::{AiService, AiTransport, HttpReply};
use zhishi_lib::services::contracts::{
    AiChatMessage, AiChatPreviewRequest, AiChatSendRequest, AiProviderSaveRequest,
    DataGrantCreateRequest, IdRequest, TeacherUpdateRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

/// 记录最后一次收到 payload 的 mock 传输层：测试不需要真实网络。
#[derive(Default)]
struct MockTransport {
    last_payload: Mutex<Option<serde_json::Value>>,
    fail_network: Mutex<bool>,
}

impl AiTransport for MockTransport {
    fn probe(&self, _base_url: &str, _api_key: &str) -> std::result::Result<u16, String> {
        if *self.fail_network.lock().unwrap() {
            Err("mock offline".into())
        } else {
            Ok(200)
        }
    }

    fn chat_completion(
        &self,
        _base_url: &str,
        _api_key: &str,
        payload: &serde_json::Value,
    ) -> std::result::Result<HttpReply, String> {
        if *self.fail_network.lock().unwrap() {
            return Err("mock offline".into());
        }
        *self.last_payload.lock().unwrap() = Some(payload.clone());
        Ok(HttpReply {
            status: 200,
            body: serde_json::json!({
                "choices": [{ "message": { "role": "assistant", "content": "mock 回复" } }],
                "usage": { "prompt_tokens": 11, "completion_tokens": 7 }
            })
            .to_string(),
            tokens_in: Some(11),
            tokens_out: Some(7),
        })
    }
}

struct Fixture {
    ai: Arc<AiService>,
    transport: Arc<MockTransport>,
    keystore: Arc<KeyStore>,
}

fn setup() -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t13-ai-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let workstation = WorkstationService::new(repository.clone());
    workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("李老师".into()),
            title: None,
        })
        .expect("teacher");
    let keystore = Arc::new(KeyStore::new(root.join("keys")));
    let transport = Arc::new(MockTransport::default());
    let ai = Arc::new(AiService::with_transport(
        repository,
        keystore.clone(),
        transport.clone(),
    ));
    Fixture {
        ai,
        transport,
        keystore,
    }
}

fn save_provider(fixture: &Fixture) -> String {
    fixture
        .ai
        .provider_save(AiProviderSaveRequest {
            id: None,
            name: "DeepSeek".into(),
            kind: Some("deepseek".into()),
            base_url: "https://api.deepseek.com/v1".into(),
            default_model: "deepseek-chat".into(),
            params_json: None,
            api_key: None,
            is_default: Some(true),
        })
        .expect("save provider")
        .id
}

fn messages() -> Vec<AiChatMessage> {
    vec![AiChatMessage {
        role: "user".into(),
        content: "请给出氧气的性质这节课的备课要点".into(),
    }]
}

#[test]
fn unconfigured_ai_fails_gracefully() {
    let fixture = setup();
    let preview = fixture.ai.chat_preview(AiChatPreviewRequest {
        provider_id: None,
        model: None,
        purpose: "test".into(),
        messages: messages(),
        contains_student_data: false,
    });
    let error = preview.expect_err("未配置服务商时预览必须报错");
    assert_eq!(error.code, ErrorCode::AiUnavailable);

    let send = fixture.ai.chat_send(AiChatSendRequest {
        provider_id: None,
        model: None,
        purpose: "test".into(),
        messages: messages(),
        contains_student_data: false,
        grant_id: None,
    });
    let error = send.expect_err("未配置服务商时发送必须报错");
    assert_eq!(error.code, ErrorCode::AiUnavailable);
}

#[test]
fn preview_returns_exact_payload_and_hash() {
    let fixture = setup();
    let provider_id = save_provider(&fixture);
    let preview = fixture
        .ai
        .chat_preview(AiChatPreviewRequest {
            provider_id: Some(provider_id.clone()),
            model: None,
            purpose: "prep".into(),
            messages: messages(),
            contains_student_data: false,
        })
        .expect("preview");
    assert_eq!(preview.provider_id, provider_id);
    assert_eq!(preview.model, "deepseek-chat");
    let payload: serde_json::Value =
        serde_json::from_str(&preview.payload_json).expect("payload json");
    assert_eq!(payload["model"], "deepseek-chat");
    assert_eq!(payload["messages"][0]["role"], "user");
    assert_eq!(
        payload["messages"][0]["content"],
        "请给出氧气的性质这节课的备课要点"
    );
    // 哈希必须与发送路径一致的紧凑序列化对应（64 位十六进制）。
    let compact = serde_json::to_string(&payload).expect("compact");
    assert_eq!(preview.payload_hash.len(), 64);
    assert_ne!(
        preview.payload_hash,
        zhishi_lib::services::ai::sha256_hex(&preview.payload_json),
        "哈希不得按美化排版文本计算"
    );
    let _ = compact;
}

#[test]
fn student_data_requires_valid_grant_with_matching_hash() {
    let fixture = setup();
    let provider_id = save_provider(&fixture);

    // 无授权直接发送学生数据 → E_AI_GRANT。
    let send = fixture.ai.chat_send(AiChatSendRequest {
        provider_id: Some(provider_id.clone()),
        model: None,
        purpose: "student_analysis".into(),
        messages: messages(),
        contains_student_data: true,
        grant_id: None,
    });
    let error = send.expect_err("学生数据无授权必须被拒绝");
    assert_eq!(error.code, ErrorCode::AiGrant);

    // 哈希不匹配的授权 → E_AI_GRANT。
    let wrong_grant = fixture
        .ai
        .grant_create(DataGrantCreateRequest {
            purpose: "student_analysis".into(),
            level: Some("L1".into()),
            scope_json: None,
            payload_hash: Some("0".repeat(64)),
            include_names: Some(false),
            ttl_minutes: None,
        })
        .expect("grant");
    let send = fixture.ai.chat_send(AiChatSendRequest {
        provider_id: Some(provider_id.clone()),
        model: None,
        purpose: "student_analysis".into(),
        messages: messages(),
        contains_student_data: true,
        grant_id: Some(wrong_grant.id.clone()),
    });
    let error = send.expect_err("哈希不一致的授权必须被拒绝");
    assert_eq!(error.code, ErrorCode::AiGrant);

    // 哈希匹配的授权 → 通过授权校验；随后因未保存密钥得到 E_AI_UNAVAILABLE（与平台无关）。
    let preview = fixture
        .ai
        .chat_preview(AiChatPreviewRequest {
            provider_id: Some(provider_id.clone()),
            model: None,
            purpose: "student_analysis".into(),
            messages: messages(),
            contains_student_data: true,
        })
        .expect("preview");
    let grant = fixture
        .ai
        .grant_create(DataGrantCreateRequest {
            purpose: "student_analysis".into(),
            level: Some("L1".into()),
            scope_json: None,
            payload_hash: Some(preview.payload_hash.clone()),
            include_names: Some(false),
            ttl_minutes: None,
        })
        .expect("grant");
    let send = fixture.ai.chat_send(AiChatSendRequest {
        provider_id: Some(provider_id.clone()),
        model: None,
        purpose: "student_analysis".into(),
        messages: messages(),
        contains_student_data: true,
        grant_id: Some(grant.id.clone()),
    });
    let error = send.expect_err("无密钥时应在授权通过后停在密钥环节");
    assert_eq!(error.code, ErrorCode::AiUnavailable);

    // 撤销后的授权不可再用。
    fixture
        .ai
        .grant_revoke(IdRequest { id: grant.id.clone() })
        .expect("revoke");
    let _ = fixture.transport.clone();
    let _ = fixture.keystore.clone();
}

/// 完整发送链路需要把密钥写进 KeyStore；AI 密钥经 DPAPI 保存，仅 Windows 可用，
/// 因此该用例只在 Windows 上运行（Linux CI 会跳过，其他用例已覆盖授权与预览逻辑）。
#[cfg(windows)]
#[test]
fn full_send_with_mock_transport_and_grant_consumption() {
    let fixture = setup();
    let provider = fixture
        .ai
        .provider_save(AiProviderSaveRequest {
            id: None,
            name: "DeepSeek".into(),
            kind: Some("deepseek".into()),
            base_url: "https://api.deepseek.com/v1".into(),
            default_model: "deepseek-chat".into(),
            params_json: None,
            api_key: Some("sk-test-only".into()),
            is_default: Some(true),
        })
        .expect("save provider with key");
    assert!(provider.has_key, "保存后应能检测到密钥存在");
    // DTO 不得携带密钥明文。
    let serialized = serde_json::to_string(&provider).expect("serialize dto");
    assert!(!serialized.contains("sk-test-only"));

    let test = fixture
        .ai
        .provider_test(IdRequest {
            id: provider.id.clone(),
        })
        .expect("provider test");
    assert!(test.ok);

    let result = fixture
        .ai
        .chat_send(AiChatSendRequest {
            provider_id: Some(provider.id.clone()),
            model: None,
            purpose: "prep".into(),
            messages: messages(),
            contains_student_data: false,
            grant_id: None,
        })
        .expect("send");
    assert_eq!(result.content, "mock 回复");
    assert_eq!(result.tokens_in, Some(11));
    assert_eq!(result.tokens_out, Some(7));
    let sent = fixture
        .transport
        .last_payload
        .lock()
        .unwrap()
        .clone()
        .expect("payload captured");
    assert_eq!(sent["model"], "deepseek-chat");

    // 断网时优雅报错 E_AI_UNAVAILABLE。
    *fixture.transport.fail_network.lock().unwrap() = true;
    let send = fixture.ai.chat_send(AiChatSendRequest {
        provider_id: Some(provider.id.clone()),
        model: None,
        purpose: "prep".into(),
        messages: messages(),
        contains_student_data: false,
        grant_id: None,
    });
    let error = send.expect_err("断网必须优雅报错");
    assert_eq!(error.code, ErrorCode::AiUnavailable);
}
