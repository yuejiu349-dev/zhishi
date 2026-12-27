use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    ChapterDeleteDto, ChapterDeleteRequest, ChapterNodeDto, ChapterTreeRequest,
    ChapterUpsertRequest, TextbookArchiveRequest, TextbookDeleteDto, TextbookDeleteRequest,
    TextbookDto, TextbookListRequest,
    TextbookUpsertRequest,
};
use crate::services::error::{CoreError, Result};
use std::sync::Arc;

/// 教材与章节树（课时 = 叶子章节）。输入校验在此；存在性、同级重名、环检测在仓库事务内。
pub struct TextbookService {
    repository: Arc<LocalRepository>,
}

const NAME_MAX: usize = 100;
const EDITION_MAX: usize = 60;
const GRADE_MAX: usize = 20;
const SEQ_MIN: i64 = 0;
const SEQ_MAX: i64 = 99_999;

impl TextbookService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    pub fn list(&self, request: TextbookListRequest) -> Result<Vec<TextbookDto>> {
        self.current_teacher_id()?;
        self.repository.list_textbooks(&request)
    }

    pub fn upsert(&self, request: TextbookUpsertRequest) -> Result<TextbookDto> {
        self.current_teacher_id()?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(CoreError::validation("教材名称不能为空"));
        }
        if name.chars().count() > NAME_MAX {
            return Err(CoreError::validation(format!(
                "教材名称不能超过 {NAME_MAX} 个字符"
            )));
        }
        if request.subject_id.trim().is_empty() {
            return Err(CoreError::validation("请选择教材所属学科"));
        }
        check_length("版本", &request.edition, EDITION_MAX)?;
        check_length("年级", &request.grade, GRADE_MAX)?;
        self.repository.upsert_textbook(&request)
    }

    pub fn archive(&self, request: TextbookArchiveRequest) -> Result<TextbookDto> {
        self.current_teacher_id()?;
        if request.id.trim().is_empty() {
            return Err(CoreError::validation("教材 ID 不能为空"));
        }
        self.repository.set_textbook_archived(&request)
    }

    pub fn chapter_tree(&self, request: ChapterTreeRequest) -> Result<Vec<ChapterNodeDto>> {
        self.current_teacher_id()?;
        self.repository.chapter_tree(&request)
    }

    pub fn upsert_chapter(&self, request: ChapterUpsertRequest) -> Result<ChapterNodeDto> {
        self.current_teacher_id()?;
        let title = request.title.trim();
        if title.is_empty() {
            return Err(CoreError::validation("章节名称不能为空"));
        }
        if title.chars().count() > NAME_MAX {
            return Err(CoreError::validation(format!(
                "章节名称不能超过 {NAME_MAX} 个字符"
            )));
        }
        if let Some(seq) = request.seq {
            if !(SEQ_MIN..=SEQ_MAX).contains(&seq) {
                return Err(CoreError::validation(format!(
                    "章节序号必须是 {SEQ_MIN}-{SEQ_MAX} 的整数"
                )));
            }
        }
        if is_blank(request.id.as_deref()) && is_blank(request.textbook_id.as_deref()) {
            return Err(CoreError::validation("新建章节必须指定所属教材"));
        }
        self.repository.upsert_chapter(&request)
    }

    pub fn delete_chapter(&self, request: ChapterDeleteRequest) -> Result<ChapterDeleteDto> {
        self.current_teacher_id()?;
        if request.id.trim().is_empty() {
            return Err(CoreError::validation("章节 ID 不能为空"));
        }
        let deleted = self
            .repository
            .delete_chapter(&request.id, request.force.unwrap_or(false))?;
        Ok(ChapterDeleteDto { deleted })
    }

    pub fn delete_textbook(&self, request: TextbookDeleteRequest) -> Result<TextbookDeleteDto> {
        self.current_teacher_id()?;
        if request.id.trim().is_empty() {
            return Err(CoreError::validation("教材 ID 不能为空"));
        }
        let deleted = self
            .repository
            .delete_textbook(&request.id, request.force.unwrap_or(false))?;
        Ok(TextbookDeleteDto { deleted })
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }
}

fn is_blank(value: Option<&str>) -> bool {
    value.is_none_or(|text| text.trim().is_empty())
}

fn check_length(label: &str, value: &Option<String>, max: usize) -> Result<()> {
    if let Some(value) = value.as_deref() {
        if value.trim().chars().count() > max {
            return Err(CoreError::validation(format!(
                "{label}不能超过 {max} 个字符"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_checks_accept_empty_and_reject_overflow() {
        assert!(check_length("版本", &None, EDITION_MAX).is_ok());
        assert!(check_length("版本", &Some("  ".into()), EDITION_MAX).is_ok());
        let long = "版".repeat(EDITION_MAX + 1);
        assert!(check_length("版本", &Some(long), EDITION_MAX).is_err());
        assert!(is_blank(None) && is_blank(Some("  ")));
        assert!(!is_blank(Some("chapter-1")));
    }
}
