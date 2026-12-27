use crate::commands::dto::*;
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn attachment_import(
    state: State<'_, CoreState>,
    request: AttachmentImportRequest,
) -> CommandResult<AttachmentDto> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentWrite)?;
        service.import(request)
    })
    .await
}

#[tauri::command]
pub async fn attachment_export(
    state: State<'_, CoreState>,
    request: AttachmentExportRequest,
) -> CommandResult<AttachmentExportDto> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentRead)?;
        service.export(request)
    })
    .await
}

#[tauri::command]
pub async fn attachment_link(
    state: State<'_, CoreState>,
    request: AttachmentLinkRequest,
) -> CommandResult<AttachmentLinkDto> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentWrite)?;
        service.link(request)
    })
    .await
}

#[tauri::command]
pub async fn attachment_unlink(
    state: State<'_, CoreState>,
    request: AttachmentUnlinkRequest,
) -> CommandResult<AttachmentUnlinkDto> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentWrite)?;
        service.unlink(request)
    })
    .await
}

#[tauri::command]
pub async fn attachment_list(
    state: State<'_, CoreState>,
) -> CommandResult<Vec<AttachmentListDto>> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentRead)?;
        service.list()
    })
    .await
}

#[tauri::command]
pub async fn attachment_linked_list(
    state: State<'_, CoreState>,
    request: AttachmentLinkedRequest,
) -> CommandResult<Vec<AttachmentDto>> {
    let policy = state.policy.clone();
    let service = state.attachments.clone();
    run_command(move || {
        policy.ensure(Action::AttachmentRead)?;
        service.linked(request)
    })
    .await
}
