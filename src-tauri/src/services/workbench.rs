use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    QuickNoteCategorizeRequest, QuickNoteDto, QuickNoteListRequest, QuickNoteUpsertRequest,
    ScheduleAdjustmentDto, ScheduleAdjustmentHistoryDto, ScheduleAdjustmentListRequest,
    ScheduleAdjustmentRequest, ScheduleBulkResultDto, ScheduleOccurrenceDto,
    ScheduleOccurrenceListRequest, ScheduleSeriesCreateRequest, ScheduleSeriesUpdateRequest,
    ScheduleUpsertRequest, TodayOverviewDto, WorkflowDto, WorkflowHistoryDto, WorkflowUpsertRequest,
};
use crate::services::error::{CoreError, Result};
use std::sync::Arc;

/// 今日工作台服务：课程表、调课、随手记、单节课工作流、今日概览。
pub struct WorkbenchService {
    repository: Arc<LocalRepository>,
}

const WEEKDAY_LABELS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

impl WorkbenchService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    pub fn schedule(
        &self,
        request: ScheduleOccurrenceListRequest,
    ) -> Result<Vec<ScheduleOccurrenceDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_occurrences(&teacher_id, &request)
    }

    pub fn upsert_schedule(&self, request: ScheduleUpsertRequest) -> Result<ScheduleOccurrenceDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.upsert_occurrence(&teacher_id, &request)
    }

    pub fn apply_adjustment(&self, request: ScheduleAdjustmentRequest) -> Result<ScheduleAdjustmentDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.apply_adjustment(&teacher_id, &request)
    }

    pub fn notes(&self, request: QuickNoteListRequest) -> Result<Vec<QuickNoteDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_quick_notes(&teacher_id, &request)
    }

    pub fn save_note(&self, request: QuickNoteUpsertRequest) -> Result<QuickNoteDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.upsert_quick_note(&teacher_id, &request)
    }

    pub fn categorize_note(&self, request: QuickNoteCategorizeRequest) -> Result<QuickNoteDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.categorize_quick_note(
            &teacher_id,
            &request.id,
            &request.category,
            request.lesson_id.as_deref(),
            request.task_id.as_deref(),
        )
    }

    pub fn workflows(&self, occurrence_id: &str) -> Result<Vec<WorkflowDto>> {
        if occurrence_id.trim().is_empty() {
            return Err(CoreError::validation("课程 ID 不能为空"));
        }
        self.repository.list_workflows(occurrence_id.trim())
    }

    /// 教学连续性：上次课程留下的课后整理记录。
    pub fn previous_workflow(&self, occurrence_id: &str) -> Result<Option<WorkflowDto>> {
        if occurrence_id.trim().is_empty() {
            return Err(CoreError::validation("课程 ID 不能为空"));
        }
        self.repository.previous_workflow(occurrence_id.trim())
    }

    pub fn save_workflow(&self, request: WorkflowUpsertRequest) -> Result<WorkflowDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.save_workflow(&teacher_id, &request)
    }

    pub fn today_overview(&self, today: &str) -> Result<TodayOverviewDto> {
        let teacher_id = self.current_teacher_id()?;
        if today.len() != 10 || !today.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            return Err(CoreError::validation("今日日期必须是 YYYY-MM-DD"));
        }
        let overview = self.repository.today_overview(&teacher_id, today)?;
        let weekday_index = ((overview.weekday - 1) as usize).min(6);
        Ok(TodayOverviewDto {
            today: overview.today,
            weekday: overview.weekday,
            weekday_label: WEEKDAY_LABELS[weekday_index].to_owned(),
            course_count: overview.course_count,
            unscheduled_preps: overview.unscheduled_preps,
            overdue_tasks: overview.overdue_tasks,
            todo_today: overview.todo_today,
        })
    }

    // ---- 第二阶段：固定课程 / 删除 / 调整历史 / 同教案授课记录 ----

    pub fn create_series(&self, request: ScheduleSeriesCreateRequest) -> Result<ScheduleBulkResultDto> {
        let teacher_id = self.current_teacher_id()?;
        let result = self.repository.create_schedule_series(&teacher_id, &request)?;
        if result.affected == 0 {
            return Err(CoreError::conflict(
                "所选范围内没有可排的上课日：日期内没有该星期，或这些时段都已有课程",
            ));
        }
        Ok(result)
    }

    pub fn update_series(&self, request: ScheduleSeriesUpdateRequest) -> Result<ScheduleBulkResultDto> {
        let teacher_id = self.current_teacher_id()?;
        let result = self.repository.update_schedule_series(&teacher_id, &request)?;
        if result.affected == 0 {
            return Err(CoreError::not_found(
                "没有找到可修改的固定课程：请确认星期、节次，以及从哪一天开始改",
            ));
        }
        Ok(result)
    }

    pub fn delete_occurrence(&self, id: &str, force: bool) -> Result<usize> {
        let teacher_id = self.current_teacher_id()?;
        if id.trim().is_empty() {
            return Err(CoreError::validation("课程 ID 不能为空"));
        }
        self.repository
            .delete_occurrence(&teacher_id, id.trim(), force)
    }

    pub fn adjustments(&self, request: ScheduleAdjustmentListRequest) -> Result<Vec<ScheduleAdjustmentHistoryDto>> {
        self.current_teacher_id()?;
        self.repository.list_schedule_adjustments(&request)
    }

    pub fn lesson_workflow_history(&self, lesson_id: &str, limit: Option<i64>) -> Result<Vec<WorkflowHistoryDto>> {
        self.current_teacher_id()?;
        if lesson_id.trim().is_empty() {
            return Err(CoreError::validation("教案 ID 不能为空"));
        }
        self.repository
            .lesson_workflow_history(lesson_id.trim(), limit.unwrap_or(60))
    }
}
