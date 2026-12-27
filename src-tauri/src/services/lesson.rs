use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    LessonCreateRequest, LessonDeleteDto, LessonDeleteRequest, LessonDto, LessonListRequest,
    LessonSaveVersionRequest,
    LessonSetCurrentVersionRequest, LessonTemplateDto, LessonVersionDto, LessonVersionSavedDto,
};
use crate::services::error::{CoreError, Result};
use std::sync::Arc;

/// T6 教案与版本管理。R1 空间准入与动作校验都先于仓库调用；
/// 归属空间是硬边界，作者身份是软授权，顺序与契约 §2 一致。
pub struct LessonService {
    repository: Arc<LocalRepository>,
}

const TITLE_MAX: usize = 100;
const NOTE_MAX: usize = 200;

impl LessonService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    pub fn list(&self, request: LessonListRequest) -> Result<Vec<LessonDto>> {
        let teacher_id = self.current_teacher_id()?;
        if request
            .keyword
            .as_deref()
            .is_some_and(|value| value.trim().chars().count() > 60)
        {
            return Err(CoreError::validation("教案搜索关键词不能超过 60 个字符"));
        }
        self.repository.list_lessons(&teacher_id, &request)
    }

    pub fn create(&self, request: LessonCreateRequest) -> Result<LessonDto> {
        let teacher_id = self.current_teacher_id()?;
        let title = request.title.trim();
        if title.is_empty() {
            return Err(CoreError::validation("教案标题不能为空"));
        }
        if title.chars().count() > TITLE_MAX {
            return Err(CoreError::validation(format!(
                "教案标题不能超过 {TITLE_MAX} 个字符"
            )));
        }
        if request
            .grade
            .as_deref()
            .is_some_and(|value| value.trim().chars().count() > 20)
        {
            return Err(CoreError::validation("年级不能超过 20 个字符"));
        }
        if request
            .lesson_date
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty() && !valid_ymd(value.trim()))
        {
            return Err(CoreError::validation("上课日期必须是合法的 YYYY-MM-DD 日期"));
        }
        self.repository.create_lesson(&teacher_id, &request)
    }

    pub fn save_version(&self, request: LessonSaveVersionRequest) -> Result<LessonVersionSavedDto> {
        let teacher_id = self.current_teacher_id()?;
        if let Some(title) = request.title.as_deref().map(str::trim) {
            if title.chars().count() > TITLE_MAX {
                return Err(CoreError::validation(format!(
                    "版本标题不能超过 {TITLE_MAX} 个字符"
                )));
            }
        }
        if let Some(note) = request.note.as_deref().map(str::trim) {
            if note.chars().count() > NOTE_MAX {
                return Err(CoreError::validation(format!(
                    "版本备注不能超过 {NOTE_MAX} 个字符"
                )));
            }
        }
        if !request.content.is_object() {
            return Err(CoreError::validation("教案内容必须是 JSON 对象"));
        }
        self.repository.save_lesson_version(&teacher_id, &request)
    }

    pub fn versions(&self, lesson_id: &str) -> Result<Vec<LessonVersionDto>> {
        let teacher_id = self.current_teacher_id()?;
        if lesson_id.trim().is_empty() {
            return Err(CoreError::validation("教案 ID 不能为空"));
        }
        self.repository.list_lesson_versions(&teacher_id, lesson_id.trim())
    }

    pub fn version(&self, lesson_id: &str, version_id: &str) -> Result<LessonVersionDto> {
        let teacher_id = self.current_teacher_id()?;
        if lesson_id.trim().is_empty() || version_id.trim().is_empty() {
            return Err(CoreError::validation("教案与版本 ID 不能为空"));
        }
        self.repository
            .get_lesson_version(&teacher_id, lesson_id.trim(), version_id.trim())
    }

    pub fn set_current_version(&self, request: LessonSetCurrentVersionRequest) -> Result<()> {
        let teacher_id = self.current_teacher_id()?;
        self.repository.set_current_lesson_version(
            &teacher_id,
            request.lesson_id.trim(),
            request.version_id.trim(),
        )
    }

    /// T3-4：模板列表；首次调用幂等种入两套内置模板。
    pub fn templates(&self) -> Result<Vec<LessonTemplateDto>> {
        self.repository.list_lesson_templates()
    }

    /// 第二阶段：删除教案（软删除）。仍被未上课节引用时由仓库拒绝。
    pub fn delete(&self, request: LessonDeleteRequest) -> Result<LessonDeleteDto> {
        let teacher_id = self.current_teacher_id()?;
        let id = request.id.trim();
        if id.is_empty() {
            return Err(CoreError::validation("教案 ID 不能为空"));
        }
        let deleted = self
            .repository
            .delete_lesson(&teacher_id, id, request.force.unwrap_or(false))?;
        Ok(LessonDeleteDto { deleted })
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }
}

fn valid_ymd(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Ok(year) = value[0..4].parse::<i32>() else {
        return false;
    };
    let Ok(month) = value[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = value[8..10].parse::<u32>() else {
        return false;
    };
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    (1..=days_in_month).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_validation_rejects_impossible_dates() {
        assert!(valid_ymd("2026-02-28"));
        assert!(valid_ymd("2028-02-29"));
        assert!(!valid_ymd("2026-02-29"));
        assert!(!valid_ymd("2026-13-01"));
        assert!(!valid_ymd("2026-00-10"));
        assert!(!valid_ymd("2026-1-01"));
        assert!(!valid_ymd("20260101"));
    }
}
