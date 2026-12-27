use crate::commands::dto::*;
use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn backup_create(
    state: State<'_, CoreState>,
    request: BackupCreateRequest,
) -> CommandResult<BackupCreateDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::BackupWrite)?;
        service.create(request)
    })
    .await
}

#[tauri::command]
pub async fn backup_list(state: State<'_, CoreState>) -> CommandResult<Vec<BackupDto>> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::BackupRead)?;
        service.list()
    })
    .await
}

#[tauri::command]
pub async fn backup_restore_plan(
    state: State<'_, CoreState>,
    request: RestorePlanRequest,
) -> CommandResult<RestorePlanDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::Restore)?;
        service.restore_plan(request)
    })
    .await
}

#[tauri::command]
pub async fn backup_restore_run(
    state: State<'_, CoreState>,
    request: RestoreRunRequest,
) -> CommandResult<RestoreDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::Restore)?;
        service.restore(request)
    })
    .await
}

#[tauri::command]
pub async fn backup_verify(
    state: State<'_, CoreState>,
    request: BackupVerifyRequest,
) -> CommandResult<BackupVerifyDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::BackupRead)?;
        service.verify(request)
    })
    .await
}

#[tauri::command]
pub async fn backup_health(state: State<'_, CoreState>) -> CommandResult<BackupHealthDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::BackupRead)?;
        service.health()
    })
    .await
}

#[tauri::command]
pub async fn integrity_check(state: State<'_, CoreState>) -> CommandResult<IntegrityCheckDto> {
    let policy = state.policy.clone();
    let service = state.backups.clone();
    run_command(move || {
        policy.ensure(Action::BackupRead)?;
        let inspection = service.inspect_live()?;
        Ok(IntegrityCheckDto {
            integrity: inspection.integrity,
            foreign_key_violations: inspection.foreign_key_violations,
            scope_orphans: inspection.scope_orphans,
            counts: IntegrityCountsDto {
                teachers: inspection.counts.teachers,
                classes: inspection.counts.classes,
                students: inspection.counts.students,
                lessons: inspection.counts.lessons,
                attachments: inspection.counts.attachments,
            },
            schema_version: inspection.schema_version,
        })
    })
    .await
}
