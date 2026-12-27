use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::repositories::ai as repo;
use crate::services::contracts::{
    AiChatMessage, AiChatReplyDto, AiProviderDto, AiProviderUpsertRequest, AiTestResultDto,
    DeepSeekCompatRequest,
};
use crate::services::error::{CoreError, ErrorCode, Result};
use crate::services::random_id;

fn map_repo<T>(result: crate::db::DbResult<T>) -> Result<T> {
    result.map_err(|error| CoreError::internal(error.to_string()))
}
use std::sync::Arc;
use std::time::Duration;

/// AI Provider 适配层。业务代码只面对 chat 接口，不绑定具体厂商。
/// 密钥永不出现在 DTO/日志/前端：set 时写入 DPAPI，调用时在后端读取。
pub struct AiProviderService {
    repository: Arc<LocalRepository>,
    keystore: Arc<KeyStore>,
}

const DEFAULT_DEEPSEEK_BASE: &str = "https://api.deepseek.com";
const HTTP_TIMEOUT: Duration = Duration::from_secs(60);

impl AiProviderService {
    pub fn new(repository: Arc<LocalRepository>, keystore: Arc<KeyStore>) -> Self {
        Self { repository, keystore }
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    pub fn providers(&self) -> Result<Vec<AiProviderDto>> {
        map_repo(
            self.repository
                .with_read(|connection| repo::list_providers(connection)),
        )
    }

    pub fn upsert_provider(&self, request: AiProviderUpsertRequest) -> Result<AiProviderDto> {
        if !matches!(
            request.kind.as_str(),
            "openai_compatible" | "deepseek" | "ollama"
        ) {
            return Err(CoreError::validation("AI 服务商类型不合法"));
        }
        if request.name.trim().is_empty() {
            return Err(CoreError::validation("服务商名称不能为空"));
        }
        let base_url = match request.base_url.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            Some(url) => url.to_owned(),
            None => match request.kind.as_str() {
                "deepseek" => DEFAULT_DEEPSEEK_BASE.to_owned(),
                other => {
                    return Err(CoreError::validation(format!(
                        "自定义服务商必须填写 API 地址（kind={other}）"
                    )))
                }
            },
        };
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err(CoreError::validation("API 地址必须以 http:// 或 https:// 开头"));
        }
        if request.default_model.trim().is_empty() {
            return Err(CoreError::validation("默认模型不能为空"));
        }
        let is_default = request.is_default.unwrap_or(false);
        let now = crate::services::iso8601_now();
        let id = match request.id.as_deref().filter(|v| !v.trim().is_empty()) {
            Some(existing) => {
                let changed = map_repo(self.repository.with_write(|tx| {
                    repo::update_provider(
                        tx,
                        existing,
                        request.name.trim(),
                        &request.kind,
                        &base_url,
                        request.default_model.trim(),
                        request.params_json.as_deref().filter(|v| !v.trim().is_empty()),
                        is_default,
                        &now,
                    )
                }))?;
                if changed != 1 {
                    return Err(CoreError::not_found("AI 服务商不存在"));
                }
                existing.to_owned()
            }
            None => {
                let new_id = random_id("ai-provider");
                map_repo(self.repository.with_write(|tx| {
                    repo::insert_provider(
                        tx,
                        &new_id,
                        request.name.trim(),
                        &request.kind,
                        &base_url,
                        request.default_model.trim(),
                        request.params_json.as_deref().filter(|v| !v.trim().is_empty()),
                        is_default,
                        &now,
                    )
                }))?;
                new_id
            }
        };
        if is_default {
            map_repo(
                self.repository
                    .with_write(|tx| repo::clear_default(tx, &id)),
            )?;
        }
        self.providers()?
            .into_iter()
            .find(|provider| provider.id == id)
            .ok_or_else(|| CoreError::internal("服务商保存后读取失败"))
    }

    /// 密钥写入 DPAPI + key_ref 落库。密钥本身不进数据库。
    pub fn set_api_key(&self, provider_id: &str, api_key: &str) -> Result<()> {
        let key_ref = format!("dpapi:ai.{provider_id}");
        self.keystore.set_ai_key(provider_id, api_key)?;
        let now = crate::services::iso8601_now();
        let changed = map_repo(self.repository.with_write(|tx| {
            repo::set_key_ref(tx, provider_id, Some(&key_ref), "unconfigured", &now)
        }))?;
        if changed != 1 {
            return Err(CoreError::not_found("AI 服务商不存在"));
        }
        Ok(())
    }

    pub fn remove_api_key(&self, provider_id: &str) -> Result<()> {
        self.keystore.remove_ai_key(provider_id)?;
        let now = crate::services::iso8601_now();
        map_repo(self.repository.with_write(|tx| {
            repo::set_key_ref(tx, provider_id, None, "unconfigured", &now)
        }))?;
        Ok(())
    }

    /// 删除服务商：先清掉本机保存的密钥，再删配置行；历史调用记录保留（provider_id 置空）。
    pub fn delete_provider(&self, provider_id: &str) -> Result<()> {
        let removed_key = self.keystore.remove_ai_key(provider_id).is_ok();
        let changed = map_repo(
            self.repository
                .with_write(|tx| repo::delete_provider(tx, provider_id)),
        )?;
        if changed != 1 {
            return Err(CoreError::not_found("AI 服务商不存在"));
        }
        let _ = removed_key;
        Ok(())
    }

    fn endpoint(&self, provider_id: &str) -> Result<(String, String, String, Option<String>)> {
        map_repo(
            self.repository
                .with_read(|connection| repo::get_provider_endpoint(connection, provider_id)),
        )
        .and_then(|row| row.ok_or_else(|| CoreError::not_found("AI 服务商不存在")))
    }

    /// 连通性测试：真实调用 /chat/completions（max_tokens=8，消息无业务数据）。
    pub fn test_connection(&self, provider_id: &str) -> Result<AiTestResultDto> {
        let now = crate::services::iso8601_now();
        let (base_url, model, kind, key_ref) = self.endpoint(provider_id)?;
        let api_key = if key_ref.is_some() {
            self.keystore.ai_key(provider_id).ok()
        } else {
            None
        };
        if api_key.is_none() && kind != "ollama" {
            return Ok(AiTestResultDto {
                ok: false,
                latency_ms: 0,
                error_code: "E_AI_UNAVAILABLE".into(),
                message: "尚未配置 API 密钥".into(),
                tested_at: now,
            });
        }

        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": model,
            "messages": [{"role": "user", "content": "ping"}],
            "max_tokens": 8,
            "stream": false
        });
        let started = std::time::Instant::now();
        let result = chat_completion_http(&url, api_key.as_deref(), &body);
        let latency_ms = started.elapsed().as_millis() as u64;
        let (ok, error_code, message) = match result {
            Ok(_) => (true, String::new(), "连接正常".into()),
            Err(error) => (false, error.code_string(), error.message),
        };
        let status = if ok { "ok" } else { "error" };
        let _ = map_repo(self.repository.with_write(|tx| {
            repo::set_key_ref(tx, provider_id, key_ref.as_deref(), status, &now)
        }))?;
        Ok(AiTestResultDto {
            ok,
            latency_ms,
            error_code,
            message,
            tested_at: now,
        })
    }

    /// 统一 chat 入口。purpose 写入 ai_requests 留痕；密钥不出本模块。
    pub fn chat(&self, request: DeepSeekCompatRequest) -> Result<AiChatReplyDto> {
        let teacher_id = self.current_teacher_id()?;
        let providers = self.providers()?;
        let provider = providers
            .iter()
            .find(|provider| provider.id == request.provider_id)
            .ok_or_else(|| CoreError::not_found("AI 服务商不存在"))?;
        if provider.status == "disabled" {
            return Err(CoreError::new(
                ErrorCode::AiUnavailable,
                "该 AI 服务商已停用",
            ));
        }
        let api_key = self.keystore.ai_key(&provider.id).ok();
        if api_key.is_none() && provider.kind != "ollama" {
            return Err(CoreError::new(
                ErrorCode::AiUnavailable,
                "尚未配置 API 密钥，请先在 AI 设置中配置",
            ));
        }
        let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
        let model_used_input = request
            .model
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(&provider.default_model)
            .to_owned();
        let body = serde_json::json!({
            "model": model_used_input,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.7),
            "max_tokens": request.max_tokens.unwrap_or(2048),
            "stream": false
        });
        let started = std::time::Instant::now();
        let (content, tokens_in, tokens_out, model_used) =
            chat_completion_http(&url, api_key.as_deref(), &body)?;
        let latency_ms = started.elapsed().as_millis() as u64;
        let now = crate::services::iso8601_now();
        let prompt_hash = crate::crypto::sha256_hex(
            serde_json::to_string(&request.messages).unwrap_or_default().as_bytes(),
        );
        let _ = map_repo(self.repository.with_write(|tx| {
            repo::record_request(
                tx,
                &random_id("ai-req"),
                &teacher_id,
                &provider.id,
                &model_used,
                &request.purpose,
                &prompt_hash,
                tokens_in,
                tokens_out,
                "ok",
                &now,
            )
        }))?;
        Ok(AiChatReplyDto {
            content,
            model: model_used,
            latency_ms,
            tokens_in,
            tokens_out,
        })
    }
}

trait CodeString {
    fn code_string(&self) -> String;
}

impl CodeString for CoreError {
    fn code_string(&self) -> String {
        match self.code {
            ErrorCode::AiUnavailable => "E_AI_UNAVAILABLE",
            ErrorCode::AiGrant => "E_AI_GRANT",
            ErrorCode::Io => "E_IO",
            ErrorCode::Validation => "E_VALIDATION",
            _ => "E_INTERNAL",
        }
        .to_owned()
    }
}

type ChatResult = std::result::Result<(String, Option<i64>, Option<i64>, String), CoreError>;

fn chat_completion_http(url: &str, api_key: Option<&str>, body: &serde_json::Value) -> ChatResult {
    use reqwest::blocking::Client;
    let client = Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| CoreError::io("HTTP 客户端初始化失败").with_detail(e.to_string()))?;
    let mut request = client.post(url).header("Content-Type", "application/json");
    if let Some(key) = api_key {
        request = request.bearer_auth(key);
    }
    let response = request.json(body).send().map_err(|error| {
        if error.is_connect() || error.is_timeout() {
            CoreError::new(
                ErrorCode::AiUnavailable,
                "无法连接 AI 服务：网络不可用或超时",
            )
            .with_detail(error.to_string())
        } else {
            CoreError::io("AI 请求发送失败").with_detail(error.to_string())
        }
    })?;
    let status = response.status();
    let text = response
        .text()
        .map_err(|e| CoreError::io("AI 响应读取失败").with_detail(e.to_string()))?;
    if !status.is_success() {
        let snippet: String = text.chars().take(300).collect();
        return Err(CoreError::new(
            ErrorCode::AiUnavailable,
            format!("AI 服务返回错误（HTTP {status}）"),
        )
        .with_detail(snippet));
    }
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| CoreError::corrupt(format!("AI 响应不是合法 JSON: {e}")))?;
    let content = parsed["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| CoreError::corrupt("AI 响应缺少 choices[0].message.content"))?
        .to_owned();
    let tokens_in = parsed["usage"]["prompt_tokens"].as_i64();
    let tokens_out = parsed["usage"]["completion_tokens"].as_i64();
    let model_used = parsed["model"].as_str().unwrap_or_default().to_owned();
    Ok((content, tokens_in, tokens_out, model_used))
}

// 让编译器确认 AiChatMessage 被使用（类型出现在 DeepSeekCompatRequest 中）。
const _: Option<AiChatMessage> = None;
