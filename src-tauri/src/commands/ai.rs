use crate::commands::dto::*;
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn ai_provider_list(state: State<'_, CoreState>) -> CommandResult<Vec<AiProviderDto>> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.providers()
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_save(
    state: State<'_, CoreState>,
    request: AiProviderSaveRequest,
) -> CommandResult<AiProviderDto> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.provider_save(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_delete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.provider_delete(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_test(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<AiProviderTestDto> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.provider_test(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_chat_preview(
    state: State<'_, CoreState>,
    request: AiChatPreviewRequest,
) -> CommandResult<AiChatPreviewDto> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.chat_preview(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_chat_send(
    state: State<'_, CoreState>,
    request: AiChatSendRequest,
) -> CommandResult<AiChatResultDto> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.chat_send(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_grant_create(
    state: State<'_, CoreState>,
    request: DataGrantCreateRequest,
) -> CommandResult<DataGrantDto> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.grant_create(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_grant_revoke(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.ai.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.grant_revoke(request)
    })
    .await
}
