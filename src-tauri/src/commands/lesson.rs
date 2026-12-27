use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    LessonCreateRequest, LessonDeleteDto, LessonDeleteRequest, LessonDto, LessonListRequest,
    LessonSaveVersionRequest,
    LessonSetCurrentVersionRequest, LessonTemplateDto, LessonVersionDto, LessonVersionGetRequest,
    LessonVersionListRequest, LessonVersionSavedDto,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn lesson_list(
    state: State<'_, CoreState>,
    request: LessonListRequest,
) -> CommandResult<Vec<LessonDto>> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.list(request)
    })
    .await
}

#[tauri::command]
pub async fn lesson_create(
    state: State<'_, CoreState>,
    request: LessonCreateRequest,
) -> CommandResult<LessonDto> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create(request)
    })
    .await
}

#[tauri::command]
pub async fn lesson_save_version(
    state: State<'_, CoreState>,
    request: LessonSaveVersionRequest,
) -> CommandResult<LessonVersionSavedDto> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.save_version(request)
    })
    .await
}

#[tauri::command]
pub async fn lesson_version_list(
    state: State<'_, CoreState>,
    request: LessonVersionListRequest,
) -> CommandResult<Vec<LessonVersionDto>> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.versions(&request.lesson_id)
    })
    .await
}

#[tauri::command]
pub async fn lesson_version_get(
    state: State<'_, CoreState>,
    request: LessonVersionGetRequest,
) -> CommandResult<LessonVersionDto> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.version(&request.lesson_id, &request.version_id)
    })
    .await
}

#[tauri::command]
pub async fn lesson_set_current_version(
    state: State<'_, CoreState>,
    request: LessonSetCurrentVersionRequest,
) -> CommandResult<()> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.set_current_version(request)
    })
    .await
}

#[tauri::command]
pub async fn lesson_delete(
    state: State<'_, CoreState>,
    request: LessonDeleteRequest,
) -> CommandResult<LessonDeleteDto> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete(request)
    })
    .await
}

#[tauri::command]
pub async fn lesson_template_list(
    state: State<'_, CoreState>,
) -> CommandResult<Vec<LessonTemplateDto>> {
    let service = state.lessons.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.templates()
    })
    .await
}
