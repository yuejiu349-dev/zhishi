use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    AiChatReplyDto, AiProviderDeleteRequest, AiProviderDto, AiProviderUpsertRequest, AiSetKeyRequest,
    AiTestResultDto,
    DeepSeekCompatRequest,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn ai_provider_list(state: State<'_, CoreState>) -> CommandResult<Vec<AiProviderDto>> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.providers()
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_upsert(
    state: State<'_, CoreState>,
    request: AiProviderUpsertRequest,
) -> CommandResult<AiProviderDto> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_provider(request)
    })
    .await
}

#[tauri::command]
pub async fn ai_key_set(
    state: State<'_, CoreState>,
    request: AiSetKeyRequest,
) -> CommandResult<()> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.set_api_key(&request.provider_id, &request.api_key)
    })
    .await
}

#[tauri::command]
pub async fn ai_key_remove(
    state: State<'_, CoreState>,
    request: AiSetKeyRequest,
) -> CommandResult<()> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.remove_api_key(&request.provider_id)
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_delete(
    state: State<'_, CoreState>,
    request: AiProviderDeleteRequest,
) -> CommandResult<()> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete_provider(&request.provider_id)
    })
    .await
}

#[tauri::command]
pub async fn ai_provider_test(
    state: State<'_, CoreState>,
    provider_id: String,
) -> CommandResult<AiTestResultDto> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.test_connection(&provider_id)
    })
    .await
}

#[tauri::command]
pub async fn ai_chat(
    state: State<'_, CoreState>,
    request: DeepSeekCompatRequest,
) -> CommandResult<AiChatReplyDto> {
    let service = state.ai.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.chat(request)
    })
    .await
}
