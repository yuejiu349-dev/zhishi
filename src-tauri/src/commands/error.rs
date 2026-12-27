use crate::services::error::{CoreError, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum ApiResponse<T> {
    Ok { ok: bool, data: T },
    Err { ok: bool, error: CoreError },
}

#[derive(Debug, Serialize)]
pub struct CommandTransportError;

pub type CommandResult<T> = std::result::Result<ApiResponse<T>, CommandTransportError>;

pub fn envelope<T>(result: Result<T>) -> ApiResponse<T> {
    match result {
        Ok(data) => ApiResponse::Ok { ok: true, data },
        Err(error) => ApiResponse::Err { ok: false, error },
    }
}

pub async fn run_command<T, F>(operation: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(operation).await {
        Ok(result) => Ok(envelope(result)),
        Err(_) => Ok(envelope(Err(CoreError::internal(
            "核心服务任务已中止，请重试",
        )))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::error::ErrorCode;

    #[test]
    fn success_and_failure_have_exact_envelope_shape() {
        let ok = serde_json::to_value(envelope(Ok::<_, CoreError>(42))).expect("serialize ok");
        assert_eq!(ok, serde_json::json!({"ok": true, "data": 42}));
        let err = serde_json::to_value(envelope::<()>(Err(CoreError::forbidden("拒绝"))))
            .expect("serialize err");
        assert_eq!(err["ok"], false);
        assert_eq!(err["error"]["code"], "E_FORBIDDEN");
        assert!(err.get("data").is_none());
        assert_eq!(ErrorCode::Forbidden, ErrorCode::Forbidden);
    }

    #[test]
    fn denied_command_action_uses_error_envelope() {
        use crate::services::policy::{AccessPolicy, Action, DenyAllPolicy};
        let response = tauri::async_runtime::block_on(run_command(|| -> Result<()> {
            DenyAllPolicy.ensure(Action::Restore)?;
            Ok(())
        }))
        .expect("command transport");
        let value = serde_json::to_value(response).expect("serialize response");
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "E_FORBIDDEN");
    }
}
