use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    AdminArchiveDto, AdminArchiveRequest, AdminRestoreDto, AdminRestoreRequest, AdminTaskDto,
    AdminTaskListRequest, AdminTaskTypeDto, AdminTaskUpsertRequest,
    GrowthLogAddRequest, GrowthLogDto, GrowthLogListRequest, ObservationUpsertRequest,
    OpenLessonChildRequest, OpenLessonDto, OpenLessonListRequest, OpenLessonMaterialDto,
    OpenLessonMaterialUpsertRequest, OpenLessonStatusRequest, OpenLessonUpsertRequest,
    ReflectionUpsertRequest,
};
use crate::services::error::{CoreError, Result};
use std::sync::Arc;

/// 行政事务 / 公开课 / 成长记录的统一服务。空间准入在仓库层复用 T5 的关系检查。
pub struct WorkspaceService {
    repository: Arc<LocalRepository>,
}

const TITLE_MAX: usize = 120;

impl WorkspaceService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    // ---- 行政事务 ----

    pub fn admin_types(&self) -> Result<Vec<AdminTaskTypeDto>> {
        self.repository.list_admin_types()
    }

    pub fn admin_tasks(&self, request: AdminTaskListRequest) -> Result<Vec<AdminTaskDto>> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.list_admin_tasks(&teacher_id, &request)
    }

    pub fn upsert_admin_task(&self, request: AdminTaskUpsertRequest) -> Result<AdminTaskDto> {
        let teacher_id = self.current_teacher_id()?;
        validate_title(&request.title)?;
        if let Some(description) = request.description.as_deref() {
            if description.chars().count() > 2000 {
                return Err(CoreError::validation("任务描述不能超过 2000 个字符"));
            }
        }
        self.repository.upsert_admin_task(&teacher_id, &request)
    }

    pub fn archive_admin_tasks(&self, request: AdminArchiveRequest) -> Result<AdminArchiveDto> {
        let teacher_id = self.current_teacher_id()?;
        if request.ids.is_empty() {
            return Err(CoreError::validation("请选择要归档的任务"));
        }
        if request.ids.len() > 200 {
            return Err(CoreError::validation("单次最多归档 200 条任务"));
        }
        let archived = self.repository.archive_admin_tasks(&teacher_id, &request.ids)?;
        Ok(AdminArchiveDto { archived })
    }

    pub fn restore_admin_task(&self, request: AdminRestoreRequest) -> Result<AdminRestoreDto> {
        let teacher_id = self.current_teacher_id()?;
        let restored = self.repository.restore_admin_task(&teacher_id, &request.id)?;
        Ok(AdminRestoreDto { restored })
    }

    // ---- 公开课 ----

    pub fn open_lessons(&self, request: OpenLessonListRequest) -> Result<Vec<OpenLessonDto>> {
        let teacher_id = self.current_teacher_id()?;
        if request
            .keyword
            .as_deref()
            .is_some_and(|value| value.trim().chars().count() > 60)
        {
            return Err(CoreError::validation("搜索关键词不能超过 60 个字符"));
        }
        self.repository.list_open_lessons(&teacher_id, &request)
    }

    pub fn upsert_open_lesson(&self, request: OpenLessonUpsertRequest) -> Result<OpenLessonDto> {
        let teacher_id = self.current_teacher_id()?;
        validate_title(&request.title)?;
        if let Some(summary) = request.summary.as_deref() {
            if summary.chars().count() > 2000 {
                return Err(CoreError::validation("课例摘要不能超过 2000 个字符"));
            }
        }
        self.repository.upsert_open_lesson(&teacher_id, &request)
    }

    pub fn update_open_lesson_status(&self, request: OpenLessonStatusRequest) -> Result<OpenLessonDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .update_open_lesson_status(&teacher_id, &request.id, &request.status)
    }

    pub fn open_lesson_materials(
        &self,
        request: OpenLessonChildRequest,
    ) -> Result<Vec<OpenLessonMaterialDto>> {
        self.repository.list_materials(&request.open_lesson_id)
    }

    pub fn add_open_lesson_material(
        &self,
        request: OpenLessonChildRequest,
        material: OpenLessonMaterialUpsertRequest,
    ) -> Result<OpenLessonMaterialDto> {
        self.repository
            .add_material(&request.open_lesson_id, &material)
    }

    pub fn open_lesson_observations(
        &self,
        request: OpenLessonChildRequest,
    ) -> Result<Vec<crate::services::contracts::OpenLessonObservationDto>> {
        self.repository.list_observations(&request.open_lesson_id)
    }

    pub fn add_open_lesson_observation(
        &self,
        request: OpenLessonChildRequest,
        observation: ObservationUpsertRequest,
    ) -> Result<crate::services::contracts::OpenLessonObservationDto> {
        if let Some(comments) = Some(&observation.comments) {
            if comments.chars().count() > 5000 {
                return Err(CoreError::validation("评课内容不能超过 5000 个字符"));
            }
        }
        self.repository
            .add_observation(&request.open_lesson_id, &observation)
    }

    pub fn open_lesson_reflections(
        &self,
        request: OpenLessonChildRequest,
    ) -> Result<Vec<crate::services::contracts::OpenLessonReflectionDto>> {
        self.repository.list_reflections(&request.open_lesson_id)
    }

    pub fn save_open_lesson_reflection(
        &self,
        request: OpenLessonChildRequest,
        reflection: ReflectionUpsertRequest,
    ) -> Result<crate::services::contracts::OpenLessonReflectionDto> {
        if reflection.content.chars().count() > 20000 {
            return Err(CoreError::validation("反思内容不能超过 20000 个字符"));
        }
        self.repository
            .save_reflection(&request.open_lesson_id, &reflection)
    }

    // ---- 成长记录 ----

    pub fn growth_log(&self, request: GrowthLogListRequest) -> Result<Vec<GrowthLogDto>> {
        let teacher_id = self.current_teacher_id()?;
        let limit = request.limit.unwrap_or(100).clamp(1, 500);
        self.repository.list_growth_log(&teacher_id, limit)
    }

    pub fn add_growth_log(&self, request: GrowthLogAddRequest) -> Result<GrowthLogDto> {
        let teacher_id = self.current_teacher_id()?;
        validate_title(&request.title)?;
        if !matches!(request.kind.as_str(), "manual_note" | "milestone" | "reflection") {
            return Err(CoreError::validation(
                "成长记录类型只能是 manual_note / milestone / reflection",
            ));
        }
        self.repository.add_growth_log(
            &teacher_id,
            &request.kind,
            &request.title,
            request.detail.as_ref().unwrap_or(&serde_json::Value::Null),
        )
    }
}

fn validate_title(title: &str) -> Result<()> {
    let title = title.trim();
    if title.is_empty() {
        return Err(CoreError::validation("标题不能为空"));
    }
    if title.chars().count() > TITLE_MAX {
        return Err(CoreError::validation(format!(
            "标题不能超过 {TITLE_MAX} 个字符"
        )));
    }
    Ok(())
}
