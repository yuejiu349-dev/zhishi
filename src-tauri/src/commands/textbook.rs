use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    ChapterDeleteDto, ChapterDeleteRequest, ChapterNodeDto, ChapterTreeRequest,
    ChapterUpsertRequest, TextbookArchiveRequest, TextbookDeleteDto, TextbookDeleteRequest,
    TextbookDto, TextbookListRequest, TextbookUpsertRequest,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn textbook_list(
    state: State<'_, CoreState>,
    request: TextbookListRequest,
) -> CommandResult<Vec<TextbookDto>> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.list(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_upsert(
    state: State<'_, CoreState>,
    request: TextbookUpsertRequest,
) -> CommandResult<TextbookDto> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_archive(
    state: State<'_, CoreState>,
    request: TextbookArchiveRequest,
) -> CommandResult<TextbookDto> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.archive(request)
    })
    .await
}

#[tauri::command]
pub async fn textbook_delete(
    state: State<'_, CoreState>,
    request: TextbookDeleteRequest,
) -> CommandResult<TextbookDeleteDto> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete_textbook(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_tree(
    state: State<'_, CoreState>,
    request: ChapterTreeRequest,
) -> CommandResult<Vec<ChapterNodeDto>> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.chapter_tree(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_upsert(
    state: State<'_, CoreState>,
    request: ChapterUpsertRequest,
) -> CommandResult<ChapterNodeDto> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_chapter(request)
    })
    .await
}

#[tauri::command]
pub async fn chapter_delete(
    state: State<'_, CoreState>,
    request: ChapterDeleteRequest,
) -> CommandResult<ChapterDeleteDto> {
    let service = state.textbooks.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete_chapter(request)
    })
    .await
}
