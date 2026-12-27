use crate::commands::dto::*;
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn schedule_rule_list(
    state: State<'_, CoreState>,
    request: ScheduleRuleListRequest,
) -> CommandResult<Vec<ScheduleRuleDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.list_rules(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_rule_upsert(
    state: State<'_, CoreState>,
    request: ScheduleRuleUpsertRequest,
) -> CommandResult<ScheduleRuleDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_rule(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_rule_delete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete_rule(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_override_list(
    state: State<'_, CoreState>,
    request: ScheduleOverrideListRequest,
) -> CommandResult<Vec<ScheduleOverrideDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.list_overrides(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_override_create(
    state: State<'_, CoreState>,
    request: ScheduleOverrideCreateRequest,
) -> CommandResult<ScheduleOverrideDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create_override(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_override_delete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.delete_override(request)
    })
    .await
}

#[tauri::command]
pub async fn session_list_day(
    state: State<'_, CoreState>,
    request: SessionDayRequest,
) -> CommandResult<Vec<SessionDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.sessions_day(&request.date)
    })
    .await
}

#[tauri::command]
pub async fn session_list_range(
    state: State<'_, CoreState>,
    request: SessionRangeRequest,
) -> CommandResult<Vec<SessionDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.sessions_range(request)
    })
    .await
}

#[tauri::command]
pub async fn session_get(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<SessionDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.session_get(request)
    })
    .await
}

#[tauri::command]
pub async fn session_link_lesson(
    state: State<'_, CoreState>,
    request: SessionLinkLessonRequest,
) -> CommandResult<SessionDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_link_lesson(request)
    })
    .await
}

#[tauri::command]
pub async fn session_update_prep(
    state: State<'_, CoreState>,
    request: SessionUpdatePrepRequest,
) -> CommandResult<SessionDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_update_prep(request)
    })
    .await
}

#[tauri::command]
pub async fn session_update_record(
    state: State<'_, CoreState>,
    request: SessionUpdateRecordRequest,
) -> CommandResult<SessionDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_update_record(request)
    })
    .await
}

#[tauri::command]
pub async fn session_complete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<SessionDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_complete(request)
    })
    .await
}

#[tauri::command]
pub async fn session_leftovers(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<SessionLeftoversDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.session_leftovers(request)
    })
    .await
}

#[tauri::command]
pub async fn session_material_list(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<Vec<MaterialDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.session_materials(&request.id)
    })
    .await
}

#[tauri::command]
pub async fn session_material_link(
    state: State<'_, CoreState>,
    request: SessionMaterialLinkRequest,
) -> CommandResult<Vec<MaterialDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_material_link(&request.session_id, &request.material_id)
    })
    .await
}

#[tauri::command]
pub async fn session_material_unlink(
    state: State<'_, CoreState>,
    request: SessionMaterialLinkRequest,
) -> CommandResult<Vec<MaterialDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.session_material_unlink(&request.session_id, &request.material_id)
    })
    .await
}

#[tauri::command]
pub async fn material_list(
    state: State<'_, CoreState>,
    request: MaterialListRequest,
) -> CommandResult<Vec<MaterialDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.materials(request)
    })
    .await
}

#[tauri::command]
pub async fn material_create(
    state: State<'_, CoreState>,
    request: MaterialCreateRequest,
) -> CommandResult<MaterialDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.material_create(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_list(
    state: State<'_, CoreState>,
    request: WorkTaskListRequest,
) -> CommandResult<Vec<WorkTaskDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.tasks(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_today(
    state: State<'_, CoreState>,
    request: SessionDayRequest,
) -> CommandResult<Vec<WorkTaskDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.tasks_today(&request.date)
    })
    .await
}

#[tauri::command]
pub async fn work_task_create(
    state: State<'_, CoreState>,
    request: WorkTaskCreateRequest,
) -> CommandResult<WorkTaskDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.task_create(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_update(
    state: State<'_, CoreState>,
    request: WorkTaskUpdateRequest,
) -> CommandResult<WorkTaskDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.task_update(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_complete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<WorkTaskDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.task_complete(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_postpone(
    state: State<'_, CoreState>,
    request: WorkTaskPostponeRequest,
) -> CommandResult<WorkTaskDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.task_postpone(request)
    })
    .await
}

#[tauri::command]
pub async fn work_task_sync_prep(
    state: State<'_, CoreState>,
    request: SessionRangeRequest,
) -> CommandResult<WorkTaskSyncDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.task_sync_prep(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_list(
    state: State<'_, CoreState>,
    request: QuickNoteListRequest,
) -> CommandResult<Vec<QuickNoteDto>> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.notes(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_create(
    state: State<'_, CoreState>,
    request: QuickNoteCreateRequest,
) -> CommandResult<QuickNoteDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.note_create(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_file(
    state: State<'_, CoreState>,
    request: QuickNoteFileRequest,
) -> CommandResult<QuickNoteDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.note_file(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_delete(
    state: State<'_, CoreState>,
    request: IdRequest,
) -> CommandResult<()> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.note_delete(request)
    })
    .await
}

#[tauri::command]
pub async fn today_counts(
    state: State<'_, CoreState>,
    request: SessionDayRequest,
) -> CommandResult<TodayCountsDto> {
    let policy = state.policy.clone();
    let service = state.schedule.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.today_counts(&request.date)
    })
    .await
}
