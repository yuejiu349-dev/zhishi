use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    AuditLogDto, ClassCreateRequest, ClassDto, ClassRoleCreateRequest, ClassRoleDto,
    ClassRoleUpdateRequest, SchoolDto, SchoolUpsertRequest, SemesterDto, StudentDto,
    StudentImportCommitRequest, StudentImportPreviewDto, StudentImportResultDto, StudentImportRow,
    StudentMoveDto, StudentUpdateRequest, SubjectDto, TeacherDto, TeacherUpdateRequest,
    TeachingAssignmentCreateRequest, TeachingAssignmentDto, TeachingAssignmentUpdateRequest,
    WorkspaceDto, YearDto,
};use crate::services::error::{CoreError, Result};
use std::sync::Arc;

pub struct WorkstationService {
    repository: Arc<LocalRepository>,
}

impl WorkstationService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    pub fn teacher(&self) -> Result<Option<TeacherDto>> {
        self.repository.self_teacher()
    }

    pub fn update_teacher(&self, request: TeacherUpdateRequest) -> Result<TeacherDto> {
        let name = request.name.as_deref().map(str::trim);
        if name.is_some_and(|value| value.is_empty()) {
            return Err(CoreError::validation("教师姓名不能为空"));
        }
        if name.is_some_and(|value| value.chars().count() > 40) {
            return Err(CoreError::validation("教师姓名不能超过 40 个字符"));
        }
        let title = request.title.as_deref().map(str::trim);
        if title.is_some_and(|value| value.chars().count() > 40) {
            return Err(CoreError::validation("职称不能超过 40 个字符"));
        }
        self.repository.upsert_self_teacher(name, title)
    }

    pub fn years(&self) -> Result<Vec<YearDto>> {
        self.repository.list_years()
    }

    pub fn semesters(&self, year_id: Option<&str>) -> Result<Vec<SemesterDto>> {
        self.repository.list_semesters(year_id)
    }

    pub fn classes(&self, year_id: Option<&str>, include_archived: bool) -> Result<Vec<ClassDto>> {
        self.repository.list_classes(year_id, include_archived)
    }

    pub fn create_class(&self, request: ClassCreateRequest) -> Result<ClassDto> {
        let name = required_text(&request.name, "班级名称", 60)?;
        let grade = required_text(&request.grade, "年级", 20)?;
        if request.class_no.is_some_and(|number| number <= 0) {
            return Err(CoreError::validation("班号必须是正整数"));
        }
        self.repository
            .create_class(&request.academic_year_id, name, grade, request.class_no)
    }

    pub fn upsert_school(&self, request: SchoolUpsertRequest) -> Result<SchoolDto> {
        let name = required_text(&request.name, "学校名称", 100)?;
        let region = request
            .region
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if region.is_some_and(|value| value.chars().count() > 100) {
            return Err(CoreError::validation("地区不能超过 100 个字符"));
        }
        self.repository
            .upsert_school(request.id.as_deref(), name, region)
    }

    pub fn workspaces(&self) -> Result<Vec<WorkspaceDto>> {
        self.repository.list_workspaces()
    }

    pub fn subjects(&self) -> Result<Vec<SubjectDto>> {
        self.repository.list_subjects()
    }

    pub fn teaching_assignments(
        &self,
        class_id: Option<&str>,
        teacher_id: Option<&str>,
        semester_id: Option<&str>,
    ) -> Result<Vec<TeachingAssignmentDto>> {
        self.repository
            .list_teaching_assignments(class_id, teacher_id, semester_id)
    }

    pub fn create_teaching_assignment(
        &self,
        request: TeachingAssignmentCreateRequest,
    ) -> Result<TeachingAssignmentDto> {
        self.ensure_current_teacher(&request.teacher_id)?;
        if !matches!(
            request.assignment_kind.as_str(),
            "regular" | "temporary" | "long_term_substitute"
        ) {
            return Err(CoreError::validation("任教类型不合法"));
        }
        if request.assignment_kind == "temporary"
            && request
                .end_date
                .as_deref()
                .map_or(true, |value| value.trim().is_empty())
        {
            return Err(CoreError::validation("临时代课必须填写结束日期"));
        }
        if request
            .note
            .as_deref()
            .is_some_and(|value| value.chars().count() > 500)
        {
            return Err(CoreError::validation("任教备注不能超过 500 个字符"));
        }
        self.repository.create_teaching_assignment(&request)
    }

    pub fn update_teaching_assignment(
        &self,
        request: TeachingAssignmentUpdateRequest,
    ) -> Result<TeachingAssignmentDto> {
        if request
            .note
            .as_deref()
            .is_some_and(|value| value.chars().count() > 500)
        {
            return Err(CoreError::validation("任教备注不能超过 500 个字符"));
        }
        self.repository.update_teaching_assignment(&request)
    }

    pub fn end_teaching_assignment(
        &self,
        id: &str,
        end_date: &str,
    ) -> Result<TeachingAssignmentDto> {
        self.repository.end_teaching_assignment(id, end_date)
    }

    pub fn void_teaching_assignment(
        &self,
        id: &str,
        reason: &str,
    ) -> Result<TeachingAssignmentDto> {
        self.repository.void_teaching_assignment(id, reason.trim())
    }

    pub fn class_roles(
        &self,
        class_id: Option<&str>,
        semester_id: Option<&str>,
    ) -> Result<Vec<ClassRoleDto>> {
        self.repository.list_class_roles(class_id, semester_id)
    }

    pub fn create_class_role(&self, request: ClassRoleCreateRequest) -> Result<ClassRoleDto> {
        self.ensure_current_teacher(&request.teacher_id)?;
        if !matches!(
            request.role.as_str(),
            "homeroom" | "assistant_homeroom" | "grade_coordinator"
        ) {
            return Err(CoreError::validation("班级管理角色不合法"));
        }
        if request.is_acting
            && request
                .end_date
                .as_deref()
                .map_or(true, |value| value.trim().is_empty())
        {
            return Err(CoreError::validation("代理管理角色必须填写结束日期"));
        }
        self.repository.create_class_role(&request)
    }

    pub fn update_class_role(&self, request: ClassRoleUpdateRequest) -> Result<ClassRoleDto> {
        self.repository.update_class_role(&request)
    }

    pub fn end_class_role(&self, id: &str, end_date: &str) -> Result<ClassRoleDto> {
        self.repository.end_class_role(id, end_date)
    }

    pub fn void_class_role(&self, id: &str, reason: &str) -> Result<ClassRoleDto> {
        self.repository.void_class_role(id, reason.trim())
    }

    pub fn preview_student_import(
        &self,
        class_id: &str,
        semester_id: &str,
        raw_text: &str,
    ) -> Result<StudentImportPreviewDto> {
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .preview_student_import(&teacher_id, class_id, semester_id, raw_text)
    }

    pub fn commit_student_import(
        &self,
        request: StudentImportCommitRequest,
    ) -> Result<StudentImportResultDto> {
        validate_op_id(&request.op_id)?;
        if request.rows.len() > 2000 {
            return Err(CoreError::validation("单次最多导入 2000 名学生"));
        }
        for row in &request.rows {
            validate_import_row(row)?;
        }
        let teacher_id = self.current_teacher_id()?;
        self.repository.commit_student_import(&teacher_id, &request)
    }

    pub fn undo_student_import(&self, op_id: &str) -> Result<usize> {
        validate_op_id(op_id)?;
        let teacher_id = self.current_teacher_id()?;
        self.repository.undo_student_import(&teacher_id, op_id)
    }

    pub fn students(
        &self,
        class_id: Option<&str>,
        semester_id: Option<&str>,
        keyword: Option<&str>,
    ) -> Result<Vec<StudentDto>> {
        if keyword.is_some_and(|value| value.chars().count() > 100) {
            return Err(CoreError::validation("搜索关键词不能超过 100 个字符"));
        }
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .list_students(&teacher_id, class_id, semester_id, keyword)
    }

    pub fn update_student(&self, request: StudentUpdateRequest) -> Result<StudentDto> {
        if request
            .name
            .as_deref()
            .is_some_and(|value| value.trim().is_empty() || value.chars().count() > 60)
        {
            return Err(CoreError::validation(
                "学生姓名不能为空且不能超过 60 个字符",
            ));
        }
        for (value, label) in [
            (request.student_no.as_deref(), "学号"),
            (request.guardian_name.as_deref(), "家长姓名"),
            (request.guardian_phone.as_deref(), "家长电话"),
            (request.guardian_relation.as_deref(), "与家长关系"),
        ] {
            if value.is_some_and(|value| value.chars().count() > 60) {
                return Err(CoreError::validation(format!("{label}不能超过 60 个字符")));
            }
        }
        if request
            .note
            .as_deref()
            .is_some_and(|value| value.chars().count() > 500)
        {
            return Err(CoreError::validation("学生备注不能超过 500 个字符"));
        }
        let teacher_id = self.current_teacher_id()?;
        self.repository.update_student(&teacher_id, &request)
    }

    pub fn move_student(
        &self,
        student_id: &str,
        to_class_id: &str,
        semester_id: &str,
        reason: &str,
    ) -> Result<StudentMoveDto> {
        let reason = reason.trim();
        if reason.chars().count() < 4 || reason.chars().count() > 500 {
            return Err(CoreError::validation("转班原因须为 4 至 500 个字符"));
        }
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .move_student(&teacher_id, student_id, to_class_id, semester_id, reason)
    }

    pub fn graduate_students(&self, class_id: &str, semester_id: &str) -> Result<usize> {
        let teacher_id = self.current_teacher_id()?;
        self.repository
            .graduate_students(&teacher_id, class_id, semester_id)
    }

    /// 审计留痕读取（数据安全页展示）；上限 200 条防误拉全表。
    pub fn recent_audit(&self, limit: Option<i64>) -> Result<Vec<AuditLogDto>> {
        let limit = limit.unwrap_or(50).clamp(1, 200);
        self.repository.list_recent_audit(limit)
    }

    fn current_teacher_id(&self) -> Result<String> {
        self.repository
            .self_teacher_id()?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| CoreError::forbidden("教师身份尚未初始化"))
    }

    fn ensure_current_teacher(&self, teacher_id: &str) -> Result<()> {
        let current = self.repository.self_teacher_id()?;
        if current.as_deref() != Some(teacher_id) {
            return Err(CoreError::forbidden("MVP 0.1 只能为当前本地教师建立关系"));
        }
        Ok(())
    }
}

fn validate_op_id(value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 100 {
        return Err(CoreError::validation("opId 不能为空且不能超过 100 个字符"));
    }
    Ok(())
}

fn validate_import_row(row: &StudentImportRow) -> Result<()> {
    required_text(&row.name, "学生姓名", 60)?;
    if !matches!(row.gender.as_str(), "male" | "female" | "unknown") {
        return Err(CoreError::validation("学生性别不合法"));
    }
    if row
        .birth_year
        .is_some_and(|year| !(1990..=2035).contains(&year))
    {
        return Err(CoreError::validation(
            "学生出生年份必须在 1990 至 2035 之间",
        ));
    }
    for (value, label) in [
        (row.student_no.as_deref(), "学号"),
        (row.guardian_name.as_deref(), "家长姓名"),
        (row.guardian_phone.as_deref(), "家长电话"),
        (row.guardian_relation.as_deref(), "与家长关系"),
    ] {
        if value.is_some_and(|value| value.chars().count() > 60) {
            return Err(CoreError::validation(format!("{label}不能超过 60 个字符")));
        }
    }
    if row
        .note
        .as_deref()
        .is_some_and(|value| value.chars().count() > 500)
    {
        return Err(CoreError::validation("学生备注不能超过 500 个字符"));
    }
    Ok(())
}

fn required_text<'a>(value: &'a str, label: &str, max_chars: usize) -> Result<&'a str> {
    let value = value.trim();
    if value.is_empty() {
        return Err(CoreError::validation(format!("{label}不能为空")));
    }
    if value.chars().count() > max_chars {
        return Err(CoreError::validation(format!(
            "{label}不能超过 {max_chars} 个字符"
        )));
    }
    Ok(value)
}
