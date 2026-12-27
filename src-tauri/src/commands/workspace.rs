use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    AdminArchiveDto, AdminArchiveRequest, AdminRestoreDto, AdminRestoreRequest, AdminTaskDto,
    AdminTaskListRequest, AdminTaskTypeDto, AdminTaskUpsertRequest, GrowthLogAddRequest,
    GrowthLogDto, GrowthLogListRequest, ObservationUpsertRequest, OpenLessonChildRequest,
    OpenLessonDto, OpenLessonListRequest, OpenLessonMaterialDto, OpenLessonMaterialUpsertRequest,
    OpenLessonObservationDto, OpenLessonReflectionDto, OpenLessonStatusRequest,
    OpenLessonUpsertRequest, ReflectionUpsertRequest,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

// ---------- 行政事务 ----------

#[tauri::command]
pub async fn admin_type_list(state: State<'_, CoreState>) -> CommandResult<Vec<AdminTaskTypeDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.admin_types()
    })
    .await
}

#[tauri::command]
pub async fn admin_task_list(
    state: State<'_, CoreState>,
    request: AdminTaskListRequest,
) -> CommandResult<Vec<AdminTaskDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.admin_tasks(request)
    })
    .await
}

#[tauri::command]
pub async fn admin_task_upsert(
    state: State<'_, CoreState>,
    request: AdminTaskUpsertRequest,
) -> CommandResult<AdminTaskDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_admin_task(request)
    })
    .await
}

#[tauri::command]
pub async fn admin_archive_run(
    state: State<'_, CoreState>,
    request: AdminArchiveRequest,
) -> CommandResult<AdminArchiveDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.archive_admin_tasks(request)
    })
    .await
}

#[tauri::command]
pub async fn admin_task_restore(
    state: State<'_, CoreState>,
    request: AdminRestoreRequest,
) -> CommandResult<AdminRestoreDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.restore_admin_task(request)
    })
    .await
}

// ---------- 公开课 ----------

#[tauri::command]
pub async fn openlesson_list(
    state: State<'_, CoreState>,
    request: OpenLessonListRequest,
) -> CommandResult<Vec<OpenLessonDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.open_lessons(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_upsert(
    state: State<'_, CoreState>,
    request: OpenLessonUpsertRequest,
) -> CommandResult<OpenLessonDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_open_lesson(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_update_status(
    state: State<'_, CoreState>,
    request: OpenLessonStatusRequest,
) -> CommandResult<OpenLessonDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.update_open_lesson_status(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_materials(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
) -> CommandResult<Vec<OpenLessonMaterialDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.open_lesson_materials(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_material_add(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
    material: OpenLessonMaterialUpsertRequest,
) -> CommandResult<OpenLessonMaterialDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.add_open_lesson_material(request, material)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_observations(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
) -> CommandResult<Vec<OpenLessonObservationDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.open_lesson_observations(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_observation_add(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
    observation: ObservationUpsertRequest,
) -> CommandResult<OpenLessonObservationDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.add_open_lesson_observation(request, observation)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_reflections(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
) -> CommandResult<Vec<OpenLessonReflectionDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.open_lesson_reflections(request)
    })
    .await
}

#[tauri::command]
pub async fn openlesson_reflection_save(
    state: State<'_, CoreState>,
    request: OpenLessonChildRequest,
    reflection: ReflectionUpsertRequest,
) -> CommandResult<OpenLessonReflectionDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.save_open_lesson_reflection(request, reflection)
    })
    .await
}

// ---------- 成长记录 ----------

#[tauri::command]
pub async fn growth_log_list(
    state: State<'_, CoreState>,
    request: GrowthLogListRequest,
) -> CommandResult<Vec<GrowthLogDto>> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.growth_log(request)
    })
    .await
}

#[tauri::command]
pub async fn growth_log_add(
    state: State<'_, CoreState>,
    request: GrowthLogAddRequest,
) -> CommandResult<GrowthLogDto> {
    let service = state.workspace.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.add_growth_log(request)
    })
    .await
}
