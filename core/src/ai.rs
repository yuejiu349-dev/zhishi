//! AI Provider 基础设施：统一适配（OpenAI 兼容，DeepSeek 默认）、密钥只存后端、
//! 发送前预览确切 payload、涉及学生数据必须逐次授权（data_grants）、全程 ai_requests 留痕。
use crate::{new_id, now_ts, sha256_hex, Core, CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProvider {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub default_model: String,
    pub is_default: bool,
    pub status: String,
    pub last_tested_at: Option<i64>,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPreview {
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub payload_json: String,
    pub payload_hash: String,
    pub contains_student_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    pub content: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataGrant {
    pub id: String,
    pub purpose: String,
    pub payload_hash: String,
    pub expires_at: i64,
}

/// AI 传输层抽象：生产用 HTTP，测试用 mock。业务代码不绑定具体模型服务。
pub trait AiTransport: Send + Sync {
    fn chat(&self, base_url: &str, api_key: &str, model: &str, messages: &[ChatMessage]) -> Result<ChatReply>;
}

pub struct HttpTransport;

impl AiTransport for HttpTransport {
    fn chat(&self, base_url: &str, api_key: &str, model: &str, messages: &[ChatMessage]) -> Result<ChatReply> {
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let body = build_payload(model, messages);
        let resp = ureq::post(&url)
            .set("Authorization", &format!("Bearer {api_key}"))
            .set("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(60))
            .send_string(&body);
        match resp {
            Ok(r) => {
                let text = r.into_string().map_err(|e| CoreError::new("E_AI", format!("读取 AI 响应失败：{e}")))?;
                let v: serde_json::Value = serde_json::from_str(&text)?;
                let content = v["choices"][0]["message"]["content"]
                    .as_str()
                    .ok_or_else(|| CoreError::new("E_AI", "AI 响应格式不对（缺少 choices[0].message.content）"))?
                    .to_string();
                Ok(ChatReply {
                    content,
                    tokens_in: v["usage"]["prompt_tokens"].as_i64(),
                    tokens_out: v["usage"]["completion_tokens"].as_i64(),
                    request_id: String::new(),
                })
            }
            Err(ureq::Error::Status(code, r)) => {
                let detail = r.into_string().unwrap_or_default();
                let brief: String = detail.chars().take(200).collect();
                Err(CoreError::new("E_AI", format!("AI 服务返回 HTTP {code}：{brief}")))
            }
            Err(e) => Err(CoreError::new("E_AI", format!("AI 服务连接失败（网络不可用或地址不对）：{e}"))),
        }
    }
}

/// 构造实际发送的 payload（preview 与 send 共用同一函数，保证哈希口径一致）
pub fn build_payload(model: &str, messages: &[ChatMessage]) -> String {
    let msgs: Vec<serde_json::Value> = messages
        .iter()
        .map(|m| serde_json::json!({ "role": m.role, "content": m.content }))
        .collect();
    serde_json::json!({ "model": model, "messages": msgs }).to_string()
}

pub fn payload_hash(model: &str, messages: &[ChatMessage]) -> String {
    sha256_hex(build_payload(model, messages).as_bytes())
}

impl Core {
    fn provider_row(&self, id: &str) -> Result<(AiProvider, Option<String>)> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT id, name, kind, base_url, default_model, is_default, status, last_tested_at, key_ref FROM ai_providers WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| {
                    Ok((
                        AiProvider {
                            id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, base_url: r.get(3)?,
                            default_model: r.get(4)?, is_default: r.get::<_, i64>(5)? != 0,
                            status: r.get(6)?, last_tested_at: r.get(7)?, has_key: false,
                        },
                        r.get::<_, Option<String>>(8)?,
                    ))
                },
            )
            .optional()?;
        let (mut p, key_ref) = row.ok_or_else(|| CoreError::not_found("AI 服务商不存在"))?;
        let key = match &key_ref {
            Some(kr) => conn
                .query_row("SELECT value FROM secrets WHERE ref = ?1", [kr], |r| r.get::<_, String>(0))
                .optional()?,
            None => None,
        };
        p.has_key = key.is_some();
        Ok((p, key))
    }

    pub fn save_provider(&self, id: Option<&str>, name: &str, kind: &str, base_url: &str, default_model: &str, api_key: Option<&str>, is_default: bool) -> Result<AiProvider> {
        if name.trim().is_empty() || base_url.trim().is_empty() || default_model.trim().is_empty() {
            return Err(CoreError::validation("服务商名称、API 地址、模型不能为空"));
        }
        let pid = id.map(str::to_string).unwrap_or_else(|| new_id("aip"));
        let key_ref = format!("ai_key_{pid}");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        if is_default {
            conn.execute("UPDATE ai_providers SET is_default = 0", [])?;
        }
        conn.execute(
            "INSERT INTO ai_providers (id, name, kind, base_url, default_model, key_ref, is_default, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, kind = excluded.kind, base_url = excluded.base_url,
               default_model = excluded.default_model, is_default = excluded.is_default, updated_at = excluded.updated_at, deleted_at = NULL",
            params![pid, name.trim(), kind, base_url.trim(), default_model.trim(), key_ref, is_default as i64, now],
        )?;
        if let Some(k) = api_key {
            if !k.trim().is_empty() {
                conn.execute(
                    "INSERT INTO secrets (ref, value) VALUES (?1,?2) ON CONFLICT(ref) DO UPDATE SET value = excluded.value",
                    params![key_ref, k.trim()],
                )?;
            }
        }
        drop(conn);
        Ok(self.provider_row(&pid)?.0)
    }

    pub fn list_providers(&self) -> Result<Vec<AiProvider>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM ai_providers WHERE deleted_at IS NULL ORDER BY is_default DESC, created_at")?;
        let ids = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);
        ids.iter().map(|id| Ok(self.provider_row(id)?.0)).collect()
    }

    pub fn delete_provider(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE ai_providers SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        conn.execute("DELETE FROM secrets WHERE ref = ?1", [format!("ai_key_{id}")])?;
        Ok(())
    }

    pub fn default_provider(&self) -> Result<Option<AiProvider>> {
        Ok(self.list_providers()?.into_iter().find(|p| p.is_default).or_else(|| self.list_providers().ok().and_then(|v| v.into_iter().next())))
    }

    /// 连通性测试：发一条最小请求；失败只影响 AI 本身，错误信息不带密钥
    pub fn test_provider(&self, provider_id: &str, transport: &dyn AiTransport) -> Result<bool> {
        let (p, key) = self.provider_row(provider_id)?;
        let key = key.ok_or_else(|| CoreError::new("E_AI_NOT_CONFIGURED", "尚未配置 API 密钥"))?;
        let msgs = vec![ChatMessage { role: "user".into(), content: "ping".into() }];
        let result = transport.chat(&p.base_url, &key, &p.default_model, &msgs);
        let conn = self.conn.lock().unwrap();
        match &result {
            Ok(_) => {
                conn.execute("UPDATE ai_providers SET status = 'ok', last_tested_at = ?1 WHERE id = ?2", params![now_ts(), provider_id])?;
                Ok(true)
            }
            Err(e) => {
                conn.execute("UPDATE ai_providers SET status = 'failed', last_tested_at = ?1 WHERE id = ?2", params![now_ts(), provider_id])?;
                Err(CoreError::new("E_AI", format!("连通性测试失败：{}", e.message)))
            }
        }
    }

    pub fn create_grant(&self, teacher_id: Option<&str>, purpose: &str, payload_hash_value: &str, include_names: bool, ttl_minutes: i64) -> Result<DataGrant> {
        let id = new_id("grt");
        let now = now_ts();
        let expires = now + ttl_minutes.max(1) * 60;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO data_grants (id, teacher_id, purpose, payload_hash, include_names, created_at, expires_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![id, teacher_id, purpose, payload_hash_value, include_names as i64, now, expires],
        )?;
        Ok(DataGrant { id, purpose: purpose.into(), payload_hash: payload_hash_value.into(), expires_at: expires })
    }

    /// 发送前预览：返回将要发送的确切内容，教师据此决定是否授权
    pub fn chat_preview(&self, provider_id: &str, _purpose: &str, messages: &[ChatMessage], contains_student_data: bool) -> Result<ChatPreview> {
        let (p, _) = self.provider_row(provider_id)?;
        let payload = build_payload(&p.default_model, messages);
        Ok(ChatPreview {
            provider_id: p.id.clone(),
            provider_name: p.name.clone(),
            model: p.default_model.clone(),
            payload_hash: sha256_hex(payload.as_bytes()),
            payload_json: payload,
            contains_student_data,
        })
    }

    /// 正式发送：涉及学生数据时必须持有与 payload 哈希一致的一次性授权；全程留痕
    pub fn chat_send(&self, provider_id: &str, teacher_id: Option<&str>, purpose: &str, messages: &[ChatMessage], contains_student_data: bool, grant_id: Option<&str>, transport: &dyn AiTransport) -> Result<ChatReply> {
        let (p, key) = self.provider_row(provider_id)?;
        let hash = payload_hash(&p.default_model, messages);
        let log = |core: &Core, status: &str, err: Option<&str>, grant: Option<&str>, tin: Option<i64>, tout: Option<i64>| {
            let conn = core.conn.lock().unwrap();
            let _ = conn.execute(
                "INSERT INTO ai_requests (id, teacher_id, provider_id, model, purpose, grant_id, prompt_hash, tokens_in, tokens_out, status, error_code, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![new_id("air"), teacher_id, provider_id, p.default_model, purpose, grant, hash, tin, tout, status, err, now_ts()],
            );
        };
        if contains_student_data {
            let gid = grant_id.ok_or_else(|| {
                log(self, "denied", Some("E_GRANT_REQUIRED"), None, None, None);
                CoreError::new("E_GRANT_REQUIRED", "本次内容涉及学生数据，必须先由教师逐次授权")
            })?;
            let conn = self.conn.lock().unwrap();
            let grant: Option<(String, i64, Option<i64>, Option<i64>)> = conn
                .query_row("SELECT payload_hash, expires_at, used_at, revoked_at FROM data_grants WHERE id = ?1", [gid], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .optional()?;
            drop(conn);
            let (g_hash, expires, used, revoked) = grant.ok_or_else(|| {
                log(self, "denied", Some("E_GRANT_INVALID"), Some(gid), None, None);
                CoreError::new("E_GRANT_INVALID", "授权记录不存在")
            })?;
            if g_hash != hash || expires < now_ts() || used.is_some() || revoked.is_some() {
                log(self, "denied", Some("E_GRANT_INVALID"), Some(gid), None, None);
                return Err(CoreError::new("E_GRANT_INVALID", "授权已失效、已使用或与本次发送内容不一致"));
            }
        }
        let key = key.ok_or_else(|| {
            log(self, "failed", Some("E_AI_NOT_CONFIGURED"), grant_id, None, None);
            CoreError::new("E_AI_NOT_CONFIGURED", "尚未配置 API 密钥，AI 暂不可用（其他功能不受影响）")
        })?;
        match transport.chat(&p.base_url, &key, &p.default_model, messages) {
            Ok(mut reply) => {
                if let Some(gid) = grant_id {
                    let conn = self.conn.lock().unwrap();
                    let _ = conn.execute("UPDATE data_grants SET used_at = ?1 WHERE id = ?2", params![now_ts(), gid]);
                }
                let req_id = new_id("air");
                let conn = self.conn.lock().unwrap();
                conn.execute(
                    "INSERT INTO ai_requests (id, teacher_id, provider_id, model, purpose, grant_id, prompt_hash, tokens_in, tokens_out, status, created_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'ok',?10)",
                    params![req_id, teacher_id, provider_id, p.default_model, purpose, grant_id, hash, reply.tokens_in, reply.tokens_out, now_ts()],
                )?;
                reply.request_id = req_id;
                Ok(reply)
            }
            Err(e) => {
                log(self, "failed", Some("E_AI"), grant_id, None, None);
                Err(e)
            }
        }
    }
}
