use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    QuickNoteCategorizeRequest, QuickNoteDto, QuickNoteListRequest, QuickNoteUpsertRequest,
    ScheduleAdjustmentDto, ScheduleAdjustmentHistoryDto, ScheduleAdjustmentListRequest,
    ScheduleAdjustmentRequest, ScheduleBulkResultDto, ScheduleDeleteDto, ScheduleDeleteRequest,
    ScheduleOccurrenceDto, ScheduleOccurrenceListRequest, ScheduleSeriesCreateRequest,
    ScheduleSeriesUpdateRequest, ScheduleUpsertRequest, TodayOverviewDto, WorkflowDto,
    WorkflowHistoryDto, WorkflowLessonHistoryRequest, WorkflowStageRequest, WorkflowUpsertRequest,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn schedule_list(
    state: State<'_, CoreState>,
    request: ScheduleOccurrenceListRequest,
) -> CommandResult<Vec<ScheduleOccurrenceDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.schedule(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_upsert(
    state: State<'_, CoreState>,
    request: ScheduleUpsertRequest,
) -> CommandResult<ScheduleOccurrenceDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_schedule(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_adjust(
    state: State<'_, CoreState>,
    request: ScheduleAdjustmentRequest,
) -> CommandResult<ScheduleAdjustmentDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.apply_adjustment(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_list(
    state: State<'_, CoreState>,
    request: QuickNoteListRequest,
) -> CommandResult<Vec<QuickNoteDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.notes(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_save(
    state: State<'_, CoreState>,
    request: QuickNoteUpsertRequest,
) -> CommandResult<QuickNoteDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.save_note(request)
    })
    .await
}

#[tauri::command]
pub async fn quick_note_categorize(
    state: State<'_, CoreState>,
    request: QuickNoteCategorizeRequest,
) -> CommandResult<QuickNoteDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.categorize_note(request)
    })
    .await
}

#[tauri::command]
pub async fn workflow_list(
    state: State<'_, CoreState>,
    request: WorkflowStageRequest,
) -> CommandResult<Vec<WorkflowDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.workflows(&request.occurrence_id)
    })
    .await
}

#[tauri::command]
pub async fn workflow_previous(
    state: State<'_, CoreState>,
    request: WorkflowStageRequest,
) -> CommandResult<Option<WorkflowDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.previous_workflow(&request.occurrence_id)
    })
    .await
}

#[tauri::command]
pub async fn workflow_save(
    state: State<'_, CoreState>,
    request: WorkflowUpsertRequest,
) -> CommandResult<WorkflowDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.save_workflow(request)
    })
    .await
}

#[tauri::command]
pub async fn today_overview(state: State<'_, CoreState>) -> CommandResult<TodayOverviewDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        // 本地日期：前端传什么就是什么；命令里用本机时钟兜底。
        let today = local_today();
        service.today_overview(&today)
    })
    .await
}

#[tauri::command]
pub async fn schedule_series_create(
    state: State<'_, CoreState>,
    request: ScheduleSeriesCreateRequest,
) -> CommandResult<ScheduleBulkResultDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create_series(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_series_update(
    state: State<'_, CoreState>,
    request: ScheduleSeriesUpdateRequest,
) -> CommandResult<ScheduleBulkResultDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.update_series(request)
    })
    .await
}

#[tauri::command]
pub async fn schedule_delete(
    state: State<'_, CoreState>,
    request: ScheduleDeleteRequest,
) -> CommandResult<ScheduleDeleteDto> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        let deleted = service.delete_occurrence(&request.id, request.force.unwrap_or(false))?;
        Ok(ScheduleDeleteDto { deleted })
    })
    .await
}

#[tauri::command]
pub async fn schedule_adjustment_list(
    state: State<'_, CoreState>,
    request: ScheduleAdjustmentListRequest,
) -> CommandResult<Vec<ScheduleAdjustmentHistoryDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.adjustments(request)
    })
    .await
}

#[tauri::command]
pub async fn workflow_lesson_history(
    state: State<'_, CoreState>,
    request: WorkflowLessonHistoryRequest,
) -> CommandResult<Vec<WorkflowHistoryDto>> {
    let service = state.workbench.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.lesson_workflow_history(&request.lesson_id, request.limit)
    })
    .await
}

fn local_today() -> String {
    // 简单可靠的本地日期：交给前端会引入不一致，这里以本机时区计算。
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // 东八区直接换算不可取；用 chrono 不引入依赖，改由前端传日期的接口也保留。
    // 这里用 Windows 本地时间 API 最稳：GetLocalTime。
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
        }
        #[repr(C)]
        struct SYSTEMTIME {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        let mut st = SYSTEMTIME {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        let _ = now;
        format!("{:04}-{:02}-{:02}", st.year, st.month, st.day)
    }
    #[cfg(not(windows))]
    {
        // 非 Windows 开发环境兜底：UTC 日期（本地优先产品只在 Windows 交付）。
        let days = now / 86_400;
        let (y, m, d) = civil_from_days(days as i64);
        format!("{y:04}-{m:02}-{d:02}")
    }
}

#[cfg(not(windows))]
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
