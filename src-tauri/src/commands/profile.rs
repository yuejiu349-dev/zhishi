//! 个人中心命令层：身份状态、档案 CRUD、切换、删除、密码、锁定。
//! 身份类命令只做 IdentityRead/IdentityWrite 门控（锁定态下仍可放行，否则无法解锁）；
//! 密码正确性由 service 层校验，是真正的门。
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::*;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn identity_status(state: State<'_, CoreState>) -> CommandResult<IdentityStatusDto> {
    let service = state.profile.clone();
    run_command(move || service.status()).await
}

#[tauri::command]
pub async fn session_unlock(
    state: State<'_, CoreState>,
    request: UnlockRequest,
) -> CommandResult<IdentityStatusDto> {
    let service = state.profile.clone();
    run_command(move || service.unlock(&request.password)).await
}

#[tauri::command]
pub async fn session_lock(state: State<'_, CoreState>) -> CommandResult<IdentityStatusDto> {
    let service = state.profile.clone();
    run_command(move || service.lock()).await
}

#[tauri::command]
pub async fn teacher_list(state: State<'_, CoreState>) -> CommandResult<Vec<TeacherListItemDto>> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityRead)?;
        service.list_teachers()
    })
    .await
}

#[tauri::command]
pub async fn teacher_create(
    state: State<'_, CoreState>,
    request: TeacherCreateRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.create_teacher(request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_switch(
    state: State<'_, CoreState>,
    request: TeacherSwitchRequest,
) -> CommandResult<IdentityStatusDto> {
    let service = state.profile.clone();
    run_command(move || service.switch_teacher(request)).await
}

#[tauri::command]
pub async fn teacher_scope_preview(
    state: State<'_, CoreState>,
    teacher_id: String,
) -> CommandResult<TeacherScopeDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityRead)?;
        service.scope_preview(&teacher_id)
    })
    .await
}

#[tauri::command]
pub async fn teacher_delete(
    state: State<'_, CoreState>,
    request: TeacherDeleteRequest,
) -> CommandResult<TeacherDeleteResultDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.delete_teacher(request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_profile_current(
    state: State<'_, CoreState>,
) -> CommandResult<Option<TeacherProfileDto>> {
    let service = state.profile.clone();
    run_command(move || service.current_profile()).await
}

#[tauri::command]
pub async fn teacher_profile_get(
    state: State<'_, CoreState>,
    teacher_id: String,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityRead)?;
        service.profile(&teacher_id)
    })
    .await
}

#[tauri::command]
pub async fn teacher_profile_update(
    state: State<'_, CoreState>,
    teacher_id: String,
    request: TeacherProfileUpdateRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.update_profile(&teacher_id, request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_password_set(
    state: State<'_, CoreState>,
    teacher_id: String,
    request: PasswordSetRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.set_password(&teacher_id, request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_password_change(
    state: State<'_, CoreState>,
    teacher_id: String,
    request: PasswordChangeRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.change_password(&teacher_id, request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_password_clear(
    state: State<'_, CoreState>,
    teacher_id: String,
    request: PasswordClearRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.clear_password(&teacher_id, request)
    })
    .await
}

#[tauri::command]
pub async fn teacher_startup_lock_set(
    state: State<'_, CoreState>,
    teacher_id: String,
    request: StartupLockRequest,
) -> CommandResult<TeacherProfileDto> {
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        service.set_startup_lock(&teacher_id, request.enabled)
    })
    .await
}
