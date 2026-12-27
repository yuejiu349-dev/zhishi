use crate::commands::dto::*;
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn textbook_list(
    state: State<'_, CoreState>,
    request: TextbookListRequest,
) -> CommandResult<Vec<TextbookDto>> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.textbooks(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_upsert(
    state: State<'_, CoreState>,
    request: TextbookUpsertRequest,
) -> CommandResult<TextbookDto> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.textbook_upsert(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_delete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.textbook_delete(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_list(
    state: State<'_, CoreState>,
    request: ChapterListRequest,
) -> CommandResult<Vec<ChapterDto>> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.chapters(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_upsert(
    state: State<'_, CoreState>,
    request: ChapterUpsertRequest,
) -> CommandResult<ChapterDto> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.chapter_upsert(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_delete(
    state: State<'_, CoreState>,
    request: ChapterDeleteRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.chapter_delete(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_move(
    state: State<'_, CoreState>,
    request: ChapterMoveRequest,
) -> CommandResult<ChapterDto> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.chapter_move(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_import_preview(
    state: State<'_, CoreState>,
    request: TextbookImportPreviewRequest,
) -> CommandResult<TextbookImportPreviewDto> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.import_preview(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_import_apply(
    state: State<'_, CoreState>,
    request: TextbookImportApplyRequest,
) -> CommandResult<Vec<ChapterDto>> {
    let policy = state.policy.clone();
    let service = state.library.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.import_apply(request)
    })
    .await
}
