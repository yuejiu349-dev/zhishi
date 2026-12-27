use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    #[serde(rename = "E_VALIDATION")]
    Validation,
    #[serde(rename = "E_NOT_FOUND")]
    NotFound,
    #[serde(rename = "E_CONFLICT")]
    Conflict,
    #[serde(rename = "E_FORBIDDEN")]
    Forbidden,
    #[serde(rename = "E_SCOPE_DENIED")]
    ScopeDenied,
    #[serde(rename = "E_CAP_DENIED")]
    CapabilityDenied,
    #[serde(rename = "E_DB_BUSY")]
    DbBusy,
    #[serde(rename = "E_DB_CORRUPT")]
    DbCorrupt,
    #[serde(rename = "E_VERSION_GATE")]
    VersionGate,
    #[serde(rename = "E_PASSPHRASE")]
    Passphrase,
    #[serde(rename = "E_AI_UNAVAILABLE")]
    AiUnavailable,
    #[serde(rename = "E_AI_GRANT")]
    AiGrant,
    #[serde(rename = "E_ARCHIVED_READONLY")]
    ArchivedReadonly,
    #[serde(rename = "E_PACK_FORMAT")]
    PackFormat,
    #[serde(rename = "E_IO")]
    Io,
    #[serde(rename = "E_INTERNAL")]
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CoreError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// 风险提示：前端据此弹出“说明影响 → 教师确认 → 带 force 重试”的二次确认。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<RiskNotice>,
}

/// 给教师看的风险说明：做什么、影响哪些数据、能不能撤销、推荐怎么做。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RiskNotice {
    pub summary: String,
    pub impact: Vec<String>,
    pub reversible: bool,
    pub advice: String,
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            hint: None,
            risk: None,
        }
    }

    pub fn with_risk(mut self, risk: RiskNotice) -> Self {
        self.risk = Some(risk);
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Validation, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Forbidden, message)
    }

    pub fn corrupt(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::DbCorrupt, message)
    }

    pub fn version_gate(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::VersionGate, message)
    }

    pub fn passphrase() -> Self {
        Self::new(
            ErrorCode::Passphrase,
            "恢复口令错误，或备份包已被篡改。口令无法找回，请确认后重试",
        )
    }

    pub fn pack_format(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PackFormat, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Io, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl From<std::io::Error> for CoreError {
    fn from(value: std::io::Error) -> Self {
        Self::io("文件操作失败").with_detail(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_serializes_stable_contract_without_empty_optional_fields() {
        let value = serde_json::to_value(CoreError::passphrase()).expect("serialize");
        assert_eq!(value["code"], "E_PASSPHRASE");
        assert!(value.get("detail").is_none());
        assert!(value.get("hint").is_none());
        assert!(!value.to_string().contains("wrong-password"));
    }
}
