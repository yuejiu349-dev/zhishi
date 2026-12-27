use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    AiChatMessage, AiChatPreviewDto, AiChatPreviewRequest, AiChatResultDto, AiChatSendRequest,
    AiProviderDto, AiProviderSaveRequest, AiProviderTestDto, DataGrantCreateRequest, DataGrantDto,
    IdRequest,
};
use crate::services::error::{CoreError, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// AI 服务层：服务商配置（密钥只经 KeyStore 落 DPAPI 文件，数据库只存 key_ref）、
/// 连通性测试、OpenAI 兼容适配、发送前 payload 预览与数据授权校验、ai_requests 留痕。
/// 网络访问收敛在 AiTransport trait 后，测试可用 mock 替换，业务代码不感知 HTTP 细节。
pub struct AiService {
    repository: Arc<LocalRepository>,
    keystore: Arc<KeyStore>,
    transport: Arc<dyn AiTransport>,
}

pub struct HttpReply {
    pub status: u16,
    pub body: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
}

pub trait AiTransport: Send + Sync {
    /// GET 探活（OpenAI 兼容 /models）。Err 表示网络不可达。
    fn probe(&self, base_url: &str, api_key: &str) -> std::result::Result<u16, String>;
    /// POST /chat/completions。
    fn chat_completion(
        &self,
        base_url: &str,
        api_key: &str,
        payload: &Value,
    ) -> std::result::Result<HttpReply, String>;
}

pub struct UreqTransport;

impl AiTransport for UreqTransport {
    fn probe(&self, base_url: &str, api_key: &str) -> std::result::Result<u16, String> {
        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(15))
            .build();
        match agent
            .get(&url)
            .set("Authorization", &format!("Bearer {api_key}"))
            .call()
        {
            Ok(response) => Ok(response.status()),
            Err(ureq::Error::Status(code, _)) => Ok(code),
            Err(error) => Err(error.to_string()),
        }
    }

    fn chat_completion(
        &self,
        base_url: &str,
        api_key: &str,
        payload: &Value,
    ) -> std::result::Result<HttpReply, String> {
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(120))
            .build();
        let response = agent
            .post(&url)
            .set("Authorization", &format!("Bearer {api_key}"))
            .set("Content-Type", "application/json")
            .send_json(payload.clone());
        match response {
            Ok(response) => {
                let status = response.status();
                let body = response
                    .into_string()
                    .map_err(|e| format!("读取 AI 响应失败：{e}"))?;
                let (tokens_in, tokens_out) = parse_usage(&body);
                Ok(HttpReply {
                    status,
                    body,
                    tokens_in,
                    tokens_out,
                })
            }
            Err(ureq::Error::Status(code, response)) => {
                let body = response.into_string().unwrap_or_default();
                let (tokens_in, tokens_out) = parse_usage(&body);
                Ok(HttpReply {
                    status: code,
                    body,
                    tokens_in,
                    tokens_out,
                })
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

fn parse_usage(body: &str) -> (Option<i64>, Option<i64>) {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return (None, None);
    };
    (
        value
            .get("usage")
            .and_then(|u| u.get("prompt_tokens"))
            .and_then(Value::as_i64),
        value
            .get("usage")
            .and_then(|u| u.get("completion_tokens"))
            .and_then(Value::as_i64),
    )
}

pub fn sha256_hex(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl AiService {
    pub fn new(repository: Arc<LocalRepository>, keystore: Arc<KeyStore>) -> Self {
        Self {
            repository,
            keystore,
            transport: Arc::new(UreqTransport),
        }
    }

    pub fn with_transport(
        repository: Arc<LocalRepository>,
        keystore: Arc<KeyStore>,
        transport: Arc<dyn AiTransport>,
    ) -> Self {
        Self {
            repository,
            keystore,
            transport,
        }
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    fn with_has_key(&self, mut dto: AiProviderDto, key_ref: &Option<String>) -> AiProviderDto {
        dto.has_key = key_ref
            .as_deref()
            .and_then(|reference| reference.strip_prefix("dpapi:ai."))
            .map(|provider_key| self.keystore.has_ai_key(provider_key))
            .unwrap_or(false);
        dto
    }

    // ---------- 服务商 ----------

    pub fn providers(&self) -> Result<Vec<AiProviderDto>> {
        let rows = self.repository.list_ai_providers()?;
        Ok(rows
            .into_iter()
            .map(|(dto, key_ref)| self.with_has_key(dto, &key_ref))
            .collect())
    }

    pub fn provider_save(&self, request: AiProviderSaveRequest) -> Result<AiProviderDto> {
        if request.name.trim().is_empty() {
            return Err(CoreError::validation("服务商名称不能为空"));
        }
        if request.base_url.trim().is_empty() || request.default_model.trim().is_empty() {
            return Err(CoreError::validation("服务地址与默认模型不能为空"));
        }
        if !request.base_url.starts_with("https://") && !request.base_url.starts_with("http://") {
            return Err(CoreError::validation("服务地址必须以 http(s):// 开头"));
        }
        let kind = match request.kind.as_deref() {
            Some("deepseek") => "deepseek",
            Some("openai_compatible") | None => "openai_compatible",
            Some(other) => {
                return Err(CoreError::validation(format!(
                    "服务商类型不合法：{other}（只允许 deepseek / openai_compatible）"
                )))
            }
        };
        let id = request
            .id
            .clone()
            .unwrap_or_else(|| crate::services::random_id("aiprovider"));
        // 密钥先写入 KeyStore（DPAPI 文件），数据库只保存 key_ref。
        let (key_ref, set_key_ref) = match request.api_key.as_deref() {
            Some(key) if !key.trim().is_empty() => {
                self.keystore.set_ai_key(&id, key.trim())?;
                (Some(format!("dpapi:ai.{id}")), true)
            }
            _ => (None, false),
        };
        let (dto, stored_ref) =
            self.repository
                .save_ai_provider(&id, &request, kind, key_ref.as_deref(), set_key_ref)?;
        Ok(self.with_has_key(dto, &stored_ref))
    }

    pub fn provider_delete(&self, request: IdRequest) -> Result<()> {
        let _ = self.repository.get_ai_provider(&request.id)?;
        self.repository.delete_ai_provider(&request.id)?;
        // 数据库行删除后同步删除密钥文件，避免孤儿密钥残留。
        let _ = self.keystore.remove_ai_key(&request.id);
        Ok(())
    }

    pub fn provider_test(&self, request: IdRequest) -> Result<AiProviderTestDto> {
        let (dto, key_ref) = self.repository.get_ai_provider(&request.id)?;
        let api_key = self.resolve_key(&dto, &key_ref)?;
        let started = std::time::Instant::now();
        let result = self.transport.probe(&dto.base_url, &api_key);
        let latency_ms = started.elapsed().as_millis() as i64;
        match result {
            Ok(status) if (200..300).contains(&status) => {
                self.repository
                    .update_ai_provider_test_result(&dto.id, true)?;
                Ok(AiProviderTestDto {
                    ok: true,
                    message: format!("连接成功（HTTP {status}）"),
                    latency_ms: Some(latency_ms),
                    model: Some(dto.default_model.clone()),
                })
            }
            Ok(status) => {
                self.repository
                    .update_ai_provider_test_result(&dto.id, false)?;
                Ok(AiProviderTestDto {
                    ok: false,
                    message: format!(
                        "服务返回 HTTP {status}，请检查服务地址与密钥是否正确"
                    ),
                    latency_ms: Some(latency_ms),
                    model: None,
                })
            }
            Err(detail) => {
                self.repository
                    .update_ai_provider_test_result(&dto.id, false)?;
                Ok(AiProviderTestDto {
                    ok: false,
                    message: format!("无法连接到 AI 服务，请检查网络与服务地址（{detail}）"),
                    latency_ms: Some(latency_ms),
                    model: None,
                })
            }
        }
    }

    fn resolve_key(&self, dto: &AiProviderDto, key_ref: &Option<String>) -> Result<String> {
        let provider_key = key_ref
            .as_deref()
            .and_then(|reference| reference.strip_prefix("dpapi:ai."))
            .ok_or_else(|| {
                CoreError::new(
                    crate::services::error::ErrorCode::AiUnavailable,
                    "尚未配置 AI 服务，请先在系统设置中保存服务商与密钥",
                )
            })?;
        self.keystore.ai_key(provider_key).map_err(|_| {
            CoreError::new(
                crate::services::error::ErrorCode::AiUnavailable,
                format!("服务商「{}」尚未保存密钥，请先在系统设置中填写", dto.name),
            )
        })
    }

    fn resolve_provider(
        &self,
        provider_id: Option<&str>,
    ) -> Result<(AiProviderDto, Option<String>)> {
        match provider_id {
            Some(id) => self.repository.get_ai_provider(id),
            None => self.repository.default_ai_provider().map_err(|_| {
                CoreError::new(
                    crate::services::error::ErrorCode::AiUnavailable,
                    "尚未配置 AI 服务，请先在系统设置中保存服务商与密钥",
                )
            }),
        }
    }

    // ---------- 对话：预览 / 发送 ----------

    fn build_payload(dto: &AiProviderDto, messages: &[AiChatMessage], model: Option<&str>) -> Value {
        json!({
            "model": model.unwrap_or(&dto.default_model),
            "messages": messages.iter().map(|message| json!({
                "role": message.role,
                "content": message.content,
            })).collect::<Vec<_>>(),
            "stream": false,
        })
    }

    pub fn chat_preview(&self, request: AiChatPreviewRequest) -> Result<AiChatPreviewDto> {
        let (dto, _key_ref) = self.resolve_provider(request.provider_id.as_deref())?;
        validate_messages(&request.messages)?;
        let payload = Self::build_payload(&dto, &request.messages, request.model.as_deref());
        let payload_json = serde_json::to_string_pretty(&payload)
            .map_err(|e| CoreError::corrupt(format!("构造发送内容失败：{e}")))?;
        // 哈希按发送时的紧凑序列化计算，保证预览确认的哈希与实际发送一致。
        let compact = serde_json::to_string(&payload)
            .map_err(|e| CoreError::corrupt(format!("构造发送内容失败：{e}")))?;
        let payload_hash = sha256_hex(&compact);
        Ok(AiChatPreviewDto {
            provider_id: dto.id.clone(),
            provider_name: dto.name.clone(),
            model: payload["model"].as_str().unwrap_or_default().to_string(),
            payload_json,
            payload_hash,
            contains_student_data: request.contains_student_data,
        })
    }

    pub fn chat_send(&self, request: AiChatSendRequest) -> Result<AiChatResultDto> {
        let teacher_id = self.current_teacher_id()?;
        let (dto, key_ref) = self.resolve_provider(request.provider_id.as_deref())?;
        validate_messages(&request.messages)?;
        let payload = Self::build_payload(&dto, &request.messages, request.model.as_deref());
        let payload_json = serde_json::to_string(&payload)
            .map_err(|e| CoreError::corrupt(format!("构造发送内容失败：{e}")))?;
        let prompt_hash = sha256_hex(&payload_json);
        let purpose = if request.purpose.trim().is_empty() {
            "general".to_string()
        } else {
            request.purpose.clone()
        };

        // 涉及学生数据时必须持有有效的一次性数据授权，且授权绑定的 payload 哈希必须一致。
        let mut grant_id: Option<String> = None;
        if request.contains_student_data {
            let grant = self.verify_grant(&teacher_id, &request, &prompt_hash)?;
            grant_id = Some(grant.id.clone());
        }

        let api_key = match self.resolve_key(&dto, &key_ref) {
            Ok(key) => key,
            Err(error) => {
                let _ = self.repository.log_ai_request(
                    &teacher_id,
                    Some(&dto.id),
                    payload["model"].as_str().unwrap_or_default(),
                    &purpose,
                    grant_id.as_deref(),
                    &prompt_hash,
                    None,
                    None,
                    "error",
                    Some("E_AI_UNAVAILABLE"),
                );
                return Err(error);
            }
        };

        let reply = self
            .transport
            .chat_completion(&dto.base_url, &api_key, &payload);
        match reply {
            Err(detail) => {
                let _ = self.repository.log_ai_request(
                    &teacher_id,
                    Some(&dto.id),
                    payload["model"].as_str().unwrap_or_default(),
                    &purpose,
                    grant_id.as_deref(),
                    &prompt_hash,
                    None,
                    None,
                    "error",
                    Some("E_AI_UNAVAILABLE"),
                );
                Err(CoreError::new(
                    crate::services::error::ErrorCode::AiUnavailable,
                    "无法连接到 AI 服务，请检查网络后重试",
                )
                .with_detail(detail))
            }
            Ok(reply) if !(200..300).contains(&reply.status) => {
                let _ = self.repository.log_ai_request(
                    &teacher_id,
                    Some(&dto.id),
                    payload["model"].as_str().unwrap_or_default(),
                    &purpose,
                    grant_id.as_deref(),
                    &prompt_hash,
                    reply.tokens_in,
                    reply.tokens_out,
                    "error",
                    Some("E_AI_UNAVAILABLE"),
                );
                Err(CoreError::new(
                    crate::services::error::ErrorCode::AiUnavailable,
                    format!("AI 服务返回 HTTP {}，本次未发送成功", reply.status),
                ))
            }
            Ok(reply) => {
                let content = serde_json::from_str::<Value>(&reply.body)
                    .ok()
                    .and_then(|value| {
                        value
                            .get("choices")
                            .and_then(|choices| choices.get(0))
                            .and_then(|choice| choice.get("message"))
                            .and_then(|message| message.get("content"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                let request_id = self.repository.log_ai_request(
                    &teacher_id,
                    Some(&dto.id),
                    payload["model"].as_str().unwrap_or_default(),
                    &purpose,
                    grant_id.as_deref(),
                    &prompt_hash,
                    reply.tokens_in,
                    reply.tokens_out,
                    "ok",
                    None,
                )?;
                Ok(AiChatResultDto {
                    request_id,
                    provider_id: dto.id.clone(),
                    model: payload["model"].as_str().unwrap_or_default().to_string(),
                    content,
                    tokens_in: reply.tokens_in,
                    tokens_out: reply.tokens_out,
                })
            }
        }
    }

    fn verify_grant(
        &self,
        teacher_id: &str,
        request: &AiChatSendRequest,
        prompt_hash: &str,
    ) -> Result<DataGrantDto> {
        let grant_id = request.grant_id.as_deref().ok_or_else(|| {
            CoreError::new(
                crate::services::error::ErrorCode::AiGrant,
                "本次内容涉及学生数据，需要先创建数据授权后才能发送",
            )
        })?;
        let grant = self.repository.get_data_grant(teacher_id, grant_id)?;
        if grant.revoked_at.is_some() {
            return Err(CoreError::new(
                crate::services::error::ErrorCode::AiGrant,
                "该数据授权已被撤销，请重新创建授权",
            ));
        }
        if grant.used_at.is_some() {
            return Err(CoreError::new(
                crate::services::error::ErrorCode::AiGrant,
                "该数据授权已使用（一次性），请重新创建授权",
            ));
        }
        let now = crate::services::iso8601_now();
        if grant.expires_at <= now {
            return Err(CoreError::new(
                crate::services::error::ErrorCode::AiGrant,
                "该数据授权已过期，请重新创建授权",
            ));
        }
        if let Some(expected) = &grant.payload_hash {
            if expected != prompt_hash {
                return Err(CoreError::new(
                    crate::services::error::ErrorCode::AiGrant,
                    "发送内容与授权时确认的内容不一致，请重新预览并授权",
                ));
            }
        }
        Ok(grant)
    }

    // ---------- 数据授权 ----------

    pub fn grant_create(&self, request: DataGrantCreateRequest) -> Result<DataGrantDto> {
        let teacher_id = self.current_teacher_id()?;
        if request.purpose.trim().is_empty() {
            return Err(CoreError::validation("授权用途不能为空"));
        }
        let level = request.level.as_deref().unwrap_or("L1");
        if !["L0", "L1", "L2"].contains(&level) {
            return Err(CoreError::validation("授权级别只允许 L0/L1/L2"));
        }
        let scope_json = request
            .scope_json
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "{}".to_string());
        // 授权短时效：默认 30 分钟，允许 5–120 分钟（一次性使用，见 V1.2.1 安全设计）。
        let ttl = request.ttl_minutes.unwrap_or(30).clamp(5, 120);
        let expires_at = crate::services::iso8601_after_minutes(ttl);
        self.repository.create_data_grant(
            &teacher_id,
            request.purpose.trim(),
            level,
            &scope_json,
            request.payload_hash.as_deref(),
            request.include_names.unwrap_or(false),
            &expires_at,
        )
    }

    pub fn grant_revoke(&self, request: IdRequest) -> Result<()> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.revoke_data_grant(&teacher_id, &request.id)
    }
}

fn validate_messages(messages: &[AiChatMessage]) -> Result<()> {
    if messages.is_empty() {
        return Err(CoreError::validation("对话内容不能为空"));
    }
    for message in messages {
        if !["system", "user", "assistant"].contains(&message.role.as_str()) {
            return Err(CoreError::validation("消息角色只允许 system/user/assistant"));
        }
        if message.content.trim().is_empty() {
            return Err(CoreError::validation("消息内容不能为空"));
        }
    }
    Ok(())
}
