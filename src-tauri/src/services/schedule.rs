use crate::repositories::core::LocalRepository;
use crate::repositories::schedule::{format_date, parse_date};
use crate::services::contracts::{
    IdRequest, MaterialCreateRequest, MaterialDto, MaterialListRequest, QuickNoteCreateRequest,
    QuickNoteDto, QuickNoteFileRequest, QuickNoteListRequest, ScheduleOverrideCreateRequest,
    ScheduleOverrideDto, ScheduleOverrideListRequest, ScheduleRuleDto, ScheduleRuleListRequest,
    ScheduleRuleUpsertRequest, SessionDto, SessionLeftoversDto, SessionLinkLessonRequest,
    SessionRangeRequest, SessionUpdatePrepRequest, SessionUpdateRecordRequest, WorkTaskCreateRequest,
    WorkTaskDto, WorkTaskListRequest, WorkTaskPostponeRequest, WorkTaskSyncDto,
    WorkTaskUpdateRequest,
};
use crate::services::error::{CoreError, Result};
use std::sync::Arc;

/// 课程表 / 授课实例 / 工作任务 / 随手记录的服务层：只做校验与编排，SQL 全在仓库层。
pub struct ScheduleService {
    repository: Arc<LocalRepository>,
}

const OVERRIDE_TYPES: [&str; 7] = [
    "reschedule",
    "substitute",
    "cancelled",
    "makeup",
    "room_change",
    "exam",
    "activity",
];
const TASK_CATEGORIES: [&str; 4] = ["prep", "teaching", "classwork", "admin_research"];
const TASK_SOURCES: [&str; 3] = ["manual", "schedule", "admin"];
const PRIORITIES: [&str; 3] = ["low", "normal", "high"];
const PREP_STATUSES: [&str; 3] = ["todo", "doing", "done"];
const MATERIAL_KINDS: [&str; 7] = [
    "doc", "slide", "video", "image", "link", "experiment", "other",
];

impl ScheduleService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    // ---------- 课表规则 ----------

    pub fn list_rules(&self, request: ScheduleRuleListRequest) -> Result<Vec<ScheduleRuleDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_schedule_rules(&teacher_id, &request)
    }

    pub fn upsert_rule(&self, request: ScheduleRuleUpsertRequest) -> Result<ScheduleRuleDto> {
        let teacher_id = self.current_teacher_id()?;
        if !(1..=7).contains(&request.weekday) {
            return Err(CoreError::validation("星期必须在 1（周一）到 7（周日）之间"));
        }
        if request.period_no <= 0 {
            return Err(CoreError::validation("节次必须大于 0"));
        }
        validate_time(&request.start_time)?;
        validate_time(&request.end_time)?;
        if request.end_time <= request.start_time {
            return Err(CoreError::validation("结束时间必须晚于开始时间"));
        }
        self.repository.upsert_schedule_rule(&teacher_id, &request)
    }

    pub fn delete_rule(&self, request: IdRequest) -> Result<()> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.delete_schedule_rule(&teacher_id, &request.id)
    }

    // ---------- 特殊日期调整 ----------

    pub fn list_overrides(
        &self,
        request: ScheduleOverrideListRequest,
    ) -> Result<Vec<ScheduleOverrideDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_schedule_overrides(&teacher_id, &request)
    }

    pub fn create_override(
        &self,
        request: ScheduleOverrideCreateRequest,
    ) -> Result<ScheduleOverrideDto> {
        let teacher_id = self.current_teacher_id()?;
        if !OVERRIDE_TYPES.contains(&request.override_type.as_str()) {
            return Err(CoreError::validation(format!(
                "调整类型不合法，允许：{}",
                OVERRIDE_TYPES.join(", ")
            )));
        }
        validate_date(&request.session_date, "原上课日期")?;
        match request.override_type.as_str() {
            "reschedule" | "makeup" => {
                let new_date = request
                    .new_date
                    .as_deref()
                    .ok_or_else(|| CoreError::validation("调课/补课必须填写新上课日期"))?;
                validate_date(new_date, "新上课日期")?;
            }
            "substitute" => {
                if request.substitute_name.as_deref().is_none_or(|v| v.trim().is_empty())
                    && request.substitute_teacher_id.is_none()
                {
                    return Err(CoreError::validation("代课必须填写代课教师姓名或教师 ID"));
                }
            }
            _ => {}
        }
        if request.override_type == "makeup" && request.rule_id.is_some() {
            return Err(CoreError::validation("补课是独立新增课程，不能挂在已有规则上"));
        }
        if request.override_type != "makeup"
            && request.override_type != "exam"
            && request.override_type != "activity"
            && request.rule_id.is_none()
        {
            return Err(CoreError::validation("该类调整必须关联一条课表规则"));
        }
        if let Some(time) = &request.new_start_time {
            validate_time(time)?;
        }
        if let Some(time) = &request.new_end_time {
            validate_time(time)?;
        }
        self.repository.create_schedule_override(&teacher_id, &request)
    }

    pub fn delete_override(&self, request: IdRequest) -> Result<()> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.delete_schedule_override(&teacher_id, &request.id)
    }

    // ---------- 授课实例 ----------

    pub fn sessions_day(&self, date: &str) -> Result<Vec<SessionDto>> {
        let teacher_id = self.current_teacher_id()?;
        validate_date(date, "日期")?;
        self.repository.list_sessions(&teacher_id, date, date)
    }

    pub fn sessions_range(&self, request: SessionRangeRequest) -> Result<Vec<SessionDto>> {
        let teacher_id = self.current_teacher_id()?;
        validate_date(&request.from_date, "起始日期")?;
        validate_date(&request.to_date, "结束日期")?;
        if request.to_date < request.from_date {
            return Err(CoreError::validation("结束日期不能早于起始日期"));
        }
        self.repository
            .list_sessions(&teacher_id, &request.from_date, &request.to_date)
    }

    pub fn session_get(&self, request: IdRequest) -> Result<SessionDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.get_session(&teacher_id, &request.id)
    }

    pub fn session_link_lesson(
        &self,
        request: SessionLinkLessonRequest,
    ) -> Result<SessionDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.link_session_lesson(&teacher_id, &request)
    }

    pub fn session_update_prep(
        &self,
        request: SessionUpdatePrepRequest,
    ) -> Result<SessionDto> {
        let teacher_id = self.current_teacher_id()?;
        if let Some(status) = &request.prep_status {
            if !PREP_STATUSES.contains(&status.as_str()) {
                return Err(CoreError::validation("备课状态只允许 todo/doing/done"));
            }
        }
        self.repository.update_session_prep(&teacher_id, &request)
    }

    pub fn session_update_record(
        &self,
        request: SessionUpdateRecordRequest,
    ) -> Result<SessionDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.update_session_record(&teacher_id, &request)
    }

    pub fn session_complete(&self, request: IdRequest) -> Result<SessionDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.complete_session(&teacher_id, &request.id)
    }

    pub fn session_leftovers(&self, request: IdRequest) -> Result<SessionLeftoversDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.session_leftovers(&teacher_id, &request.id)
    }

    // ---------- 实例材料 / 教学材料 ----------

    pub fn session_materials(&self, session_id: &str) -> Result<Vec<MaterialDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_session_materials(&teacher_id, session_id)
    }

    pub fn session_material_link(
        &self,
        session_id: &str,
        material_id: &str,
    ) -> Result<Vec<MaterialDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .link_session_material(&teacher_id, session_id, material_id)?;
        self.repository.list_session_materials(&teacher_id, session_id)
    }

    pub fn session_material_unlink(
        &self,
        session_id: &str,
        material_id: &str,
    ) -> Result<Vec<MaterialDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .unlink_session_material(&teacher_id, session_id, material_id)?;
        self.repository.list_session_materials(&teacher_id, session_id)
    }

    pub fn materials(&self, request: MaterialListRequest) -> Result<Vec<MaterialDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_materials(&teacher_id, &request)
    }

    pub fn material_create(&self, request: MaterialCreateRequest) -> Result<MaterialDto> {
        let teacher_id = self.current_teacher_id()?;
        if request.title.trim().is_empty() {
            return Err(CoreError::validation("材料标题不能为空"));
        }
        if !MATERIAL_KINDS.contains(&request.kind.as_str()) {
            return Err(CoreError::validation(format!(
                "材料类型不合法，允许：{}",
                MATERIAL_KINDS.join(", ")
            )));
        }
        self.repository.create_material(&teacher_id, &request)
    }

    // ---------- 工作任务 ----------

    pub fn tasks(&self, request: WorkTaskListRequest) -> Result<Vec<WorkTaskDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_work_tasks(&teacher_id, &request)
    }

    pub fn tasks_today(&self, date: &str) -> Result<Vec<WorkTaskDto>> {
        let teacher_id = self.current_teacher_id()?;
        validate_date(date, "日期")?;
        self.repository.list_work_tasks(
            &teacher_id,
            &WorkTaskListRequest {
                status: None,
                category: None,
                date: Some(date.to_string()),
                include_done: Some(true),
            },
        )
    }

    pub fn task_create(&self, request: WorkTaskCreateRequest) -> Result<WorkTaskDto> {
        let teacher_id = self.current_teacher_id()?;
        if request.title.trim().is_empty() {
            return Err(CoreError::validation("任务标题不能为空"));
        }
        if !TASK_CATEGORIES.contains(&request.category.as_str()) {
            return Err(CoreError::validation(format!(
                "任务分类不合法，允许：{}",
                TASK_CATEGORIES.join(", ")
            )));
        }
        if let Some(source) = &request.source {
            if !TASK_SOURCES.contains(&source.as_str()) {
                return Err(CoreError::validation("任务来源只允许 manual/schedule/admin"));
            }
        }
        if let Some(priority) = &request.priority {
            if !PRIORITIES.contains(&priority.as_str()) {
                return Err(CoreError::validation("优先级只允许 low/normal/high"));
            }
        }
        self.repository.create_work_task(&teacher_id, &request)
    }

    pub fn task_update(&self, request: WorkTaskUpdateRequest) -> Result<WorkTaskDto> {
        let teacher_id = self.current_teacher_id()?;
        if let Some(category) = &request.category {
            if !TASK_CATEGORIES.contains(&category.as_str()) {
                return Err(CoreError::validation("任务分类不合法"));
            }
        }
        if let Some(priority) = &request.priority {
            if !PRIORITIES.contains(&priority.as_str()) {
                return Err(CoreError::validation("优先级只允许 low/normal/high"));
            }
        }
        self.repository.update_work_task(&teacher_id, &request)
    }

    pub fn task_complete(&self, request: IdRequest) -> Result<WorkTaskDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.complete_work_task(&teacher_id, &request.id)
    }

    pub fn task_postpone(&self, request: WorkTaskPostponeRequest) -> Result<WorkTaskDto> {
        let teacher_id = self.current_teacher_id()?;
        let date_part = request.due_at.get(..10).unwrap_or("");
        validate_date(date_part, "截止时间")?;
        self.repository
            .postpone_work_task(&teacher_id, &request.id, &request.due_at)
    }

    pub fn task_sync_prep(&self, request: SessionRangeRequest) -> Result<WorkTaskSyncDto> {
        let teacher_id = self.current_teacher_id()?;
        validate_date(&request.from_date, "起始日期")?;
        validate_date(&request.to_date, "结束日期")?;
        self.repository
            .sync_prep_tasks(&teacher_id, &request.from_date, &request.to_date)
    }

    // ---------- 随手记录 ----------

    pub fn notes(&self, request: QuickNoteListRequest) -> Result<Vec<QuickNoteDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_quick_notes(&teacher_id, &request)
    }

    pub fn note_create(&self, request: QuickNoteCreateRequest) -> Result<QuickNoteDto> {
        let teacher_id = self.current_teacher_id()?;
        if request.content.trim().is_empty() {
            return Err(CoreError::validation("随手记录内容不能为空"));
        }
        if request.content.chars().count() > 4000 {
            return Err(CoreError::validation("随手记录不能超过 4000 个字符"));
        }
        self.repository.create_quick_note(&teacher_id, &request)
    }

    pub fn note_file(&self, request: QuickNoteFileRequest) -> Result<QuickNoteDto> {
        let teacher_id = self.current_teacher_id()?;
        if let Some(category) = &request.category {
            if !TASK_CATEGORIES.contains(&category.as_str()) {
                return Err(CoreError::validation("任务分类不合法"));
            }
        }
        self.repository.file_quick_note(
            &teacher_id,
            &request.note_id,
            &request.target,
            request.category.as_deref(),
        )
    }

    pub fn note_delete(&self, request: IdRequest) -> Result<()> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.delete_quick_note(&teacher_id, &request.id)
    }

    /// 今日工作台计数：今日课程数 / 今日待办 / 待备课 / 超期任务数。
    pub fn today_counts(&self, date: &str) -> Result<TodayCountsDto> {
        let teacher_id = self.current_teacher_id()?;
        validate_date(date, "日期")?;
        let sessions = self.repository.list_sessions(&teacher_id, date, date)?;
        let tasks = self.tasks_today(date)?;
        let session_total = sessions
            .iter()
            .filter(|item| item.status != "cancelled")
            .count();
        let prep_pending = sessions
            .iter()
            .filter(|item| item.status == "planned" && item.prep_status != "done"
                && item.session_kind != "exam" && item.session_kind != "activity")
            .count();
        let todo = tasks.iter().filter(|item| item.status != "done").count();
        let overdue = tasks
            .iter()
            .filter(|item| {
                item.status != "done"
                    && item
                        .due_at
                        .as_deref()
                        .is_some_and(|due| due.get(..10).unwrap_or("") < date)
            })
            .count();
        Ok(TodayCountsDto {
            date: date.to_string(),
            weekday: {
                let days = parse_date(date).unwrap_or(0);
                crate::repositories::schedule::weekday_of(days)
            },
            session_total,
            prep_pending,
            task_todo: todo,
            task_overdue: overdue,
        })
    }
}

pub fn validate_time(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    let valid = bytes.len() == 5
        && bytes[2] == b':'
        && value[0..2].parse::<i64>().is_ok_and(|h| (0..24).contains(&h))
        && value[3..5].parse::<i64>().is_ok_and(|m| (0..60).contains(&m));
    if valid {
        Ok(())
    } else {
        Err(CoreError::validation(format!("时间必须是 HH:MM 格式：{value}")))
    }
}

pub fn validate_date(value: &str, label: &str) -> Result<()> {
    if parse_date(value).is_some() {
        Ok(())
    } else {
        Err(CoreError::validation(format!(
            "{label}必须是合法的 YYYY-MM-DD 日期：{value}"
        )))
    }
}

/// 供前端默认定位本周：给定日期返回所在周的周一/周日（YYYY-MM-DD）。
pub fn week_bounds(date: &str) -> Result<(String, String)> {
    let days = parse_date(date)
        .ok_or_else(|| CoreError::validation(format!("日期不合法：{date}")))?;
    let weekday = crate::repositories::schedule::weekday_of(days);
    let monday = days - (weekday - 1);
    Ok((format_date(monday), format_date(monday + 6)))
}
