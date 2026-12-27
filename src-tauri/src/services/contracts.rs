use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AppInfo {
    pub version: String,
    pub schema_version: u32,
    pub data_dir: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherDto {
    pub id: String,
    pub name: String,
    pub title: Option<String>,
    pub primary_subject_id: Option<String>,
    pub updated_at: String,
    pub startup_lock: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherUpdateRequest {
    pub name: Option<String>,
    pub title: Option<String>,
}

// ------------------------------------------------------------ 个人中心 / 多教师档案

/// 启动与锁定判断的唯一依据：needs_password=true 时前端必须先渲染锁屏。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IdentityStatusDto {
    pub teacher: Option<TeacherDto>,
    pub needs_password: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherProfileDto {
    pub id: String,
    pub name: String,
    pub title: Option<String>,
    pub primary_subject_id: Option<String>,
    pub primary_subject_name: Option<String>,
    pub avatar_attachment_id: Option<String>,
    pub teaching_years: Option<i64>,
    pub grade_scope: Option<String>,
    pub duty: Option<String>,
    pub bio: Option<String>,
    pub has_password: bool,
    pub password_updated_at: Option<String>,
    pub startup_lock: bool,
    /// 任教班级：由任教关系 + 班主任角色派生，不可直接编辑（保持单一事实来源）。
    pub teaching_classes: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherListItemDto {
    pub id: String,
    pub name: String,
    pub primary_subject_id: Option<String>,
    pub has_password: bool,
    pub startup_lock: bool,
    pub is_current: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherCreateRequest {
    pub name: String,
    pub primary_subject_id: Option<String>,
}

/// 所有字段 Option：None=不改，Some("")=清空。允许留空。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherProfileUpdateRequest {
    pub name: Option<String>,
    pub title: Option<String>,
    pub primary_subject_id: Option<String>,
    pub avatar_attachment_id: Option<String>,
    pub teaching_years: Option<Option<i64>>,
    pub grade_scope: Option<String>,
    pub duty: Option<String>,
    pub bio: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherSwitchRequest {
    pub teacher_id: String,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherScopeCountsDto {
    pub classes: i64,
    pub students: i64,
    pub textbooks: i64,
    pub lessons: i64,
    pub open_lessons: i64,
    pub schedule_occurrences: i64,
    pub admin_tasks: i64,
    pub quick_notes: i64,
    pub growth_log: i64,
    pub teaching_assignments: i64,
    pub class_management_roles: i64,
    pub ai_providers: i64,
    pub lesson_workflows: i64,
}

impl From<crate::repositories::profile::TeacherScopeCounts> for TeacherScopeCountsDto {
    fn from(value: crate::repositories::profile::TeacherScopeCounts) -> Self {
        Self {
            classes: value.classes,
            students: value.students,
            textbooks: value.textbooks,
            lessons: value.lessons,
            open_lessons: value.open_lessons,
            schedule_occurrences: value.schedule_occurrences,
            admin_tasks: value.admin_tasks,
            quick_notes: value.quick_notes,
            growth_log: value.growth_log,
            teaching_assignments: value.teaching_assignments,
            class_management_roles: value.class_management_roles,
            ai_providers: value.ai_providers,
            lesson_workflows: value.lesson_workflows,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherScopeDto {
    pub teacher: TeacherProfileDto,
    pub is_current: bool,
    pub counts: TeacherScopeCountsDto,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherDeleteRequest {
    pub teacher_id: String,
    /// keep = 软删档案保留数据（默认）；purge = 彻底删除（必须 confirm=true）。
    pub mode: Option<String>,
    pub confirm: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeacherDeleteResultDto {
    pub deleted_teacher_id: String,
    pub deleted_name: String,
    pub mode: String,
    pub affected: TeacherScopeCountsDto,
    pub switched_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordSetRequest {
    pub new_password: String,
    pub current_password: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordChangeRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordClearRequest {
    pub current_password: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockRequest {
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupLockRequest {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YearDto {
    pub id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SemesterDto {
    pub id: String,
    pub academic_year_id: String,
    pub name: String,
    pub seq: i64,
    pub start_date: String,
    pub end_date: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubjectTeacherDto {
    pub subject_id: String,
    pub subject_name: String,
    pub teacher_name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClassDto {
    pub id: String,
    pub name: String,
    pub grade: String,
    pub academic_year_id: String,
    pub class_no: Option<i64>,
    pub status: String,
    pub student_count: i64,
    pub head_teacher_name: Option<String>,
    pub subject_teachers: Vec<SubjectTeacherDto>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassCreateRequest {
    pub academic_year_id: String,
    pub name: String,
    pub grade: String,
    pub class_no: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassListRequest {
    pub year_id: Option<String>,
    pub include_archived: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SchoolDto {
    pub id: String,
    pub name: String,
    pub region: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolUpsertRequest {
    pub id: Option<String>,
    pub name: String,
    pub region: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDto {
    pub scope_type: String,
    pub scope_id: String,
    pub label: String,
    pub kind_label: String,
    pub anchor_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubjectDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub stage: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeachingAssignmentCreateRequest {
    pub teacher_id: String,
    pub class_id: String,
    pub subject_id: String,
    pub semester_id: String,
    pub assignment_kind: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub replaced_assignment_id: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeachingAssignmentUpdateRequest {
    pub id: String,
    pub end_date: Option<String>,
    pub status: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeachingAssignmentListRequest {
    pub class_id: Option<String>,
    pub teacher_id: Option<String>,
    pub semester_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeachingAssignmentDto {
    pub id: String,
    pub teacher_id: String,
    pub class_id: String,
    pub subject_id: String,
    pub semester_id: String,
    pub assignment_kind: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub status: String,
    pub replaced_assignment_id: Option<String>,
    pub note: Option<String>,
    pub voided_at: Option<String>,
    pub void_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRoleCreateRequest {
    pub teacher_id: String,
    pub class_id: String,
    pub semester_id: String,
    pub role: String,
    pub is_acting: bool,
    pub start_date: String,
    pub end_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRoleUpdateRequest {
    pub id: String,
    pub end_date: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRoleListRequest {
    pub class_id: Option<String>,
    pub semester_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClassRoleDto {
    pub id: String,
    pub teacher_id: String,
    pub class_id: String,
    pub semester_id: String,
    pub role: String,
    pub is_acting: bool,
    pub start_date: String,
    pub end_date: Option<String>,
    pub status: String,
    pub replaced_role_id: Option<String>,
    pub note: Option<String>,
    pub voided_at: Option<String>,
    pub void_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipEndRequest {
    pub id: String,
    pub end_date: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipVoidRequest {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EndedDto {
    pub ended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportRow {
    pub row_number: usize,
    pub student_no: Option<String>,
    pub name: String,
    pub gender: String,
    pub birth_year: Option<i64>,
    pub guardian_name: Option<String>,
    pub guardian_phone: Option<String>,
    pub guardian_relation: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportIssue {
    pub row_number: usize,
    pub student_no: Option<String>,
    pub name: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportDuplicate {
    pub row_number: usize,
    pub student_no: String,
    pub name: String,
    pub existing_student_id: Option<String>,
    pub disposition: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportPreviewDto {
    pub parsed: Vec<StudentImportRow>,
    pub duplicates: Vec<StudentImportDuplicate>,
    pub invalid: Vec<StudentImportIssue>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportPreviewRequest {
    pub class_id: String,
    pub semester_id: String,
    pub raw_text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportCommitRequest {
    pub class_id: String,
    pub semester_id: String,
    pub rows: Vec<StudentImportRow>,
    pub op_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportResultDto {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportUndoRequest {
    pub op_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentImportUndoDto {
    pub undone: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentListRequest {
    pub class_id: Option<String>,
    pub semester_id: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentClassHistoryDto {
    pub id: String,
    pub class_id: String,
    pub class_name: String,
    pub semester_id: String,
    pub semester_name: String,
    pub enrolled_on: String,
    pub left_on: Option<String>,
    pub reason: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentDto {
    pub id: String,
    pub student_no: Option<String>,
    pub name: String,
    pub gender: String,
    pub birth_year: Option<i64>,
    pub guardian_name: Option<String>,
    pub guardian_phone: Option<String>,
    pub guardian_relation: Option<String>,
    pub enrolled_status: String,
    pub note: Option<String>,
    pub row_version: i64,
    pub current_class_id: Option<String>,
    pub current_class_name: Option<String>,
    pub current_semester_id: Option<String>,
    pub updated_at: String,
    pub history: Vec<StudentClassHistoryDto>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentUpdateRequest {
    pub id: String,
    pub student_no: Option<String>,
    pub name: Option<String>,
    pub gender: Option<String>,
    pub birth_year: Option<i64>,
    pub guardian_name: Option<String>,
    pub guardian_phone: Option<String>,
    pub guardian_relation: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentMoveRequest {
    pub student_id: String,
    pub to_class_id: String,
    pub semester_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentMoveDto {
    pub history_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentGraduateRequest {
    pub class_id: String,
    pub semester_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StudentGraduateDto {
    pub graduated: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentImportRequest {
    pub source_path: String,
    pub file_name: Option<String>,
    pub mime: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentDto {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
    pub mime: Option<String>,
    pub size_bytes: u64,
    pub created_at: String,
    pub deduplicated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentExportRequest {
    pub attachment_id: String,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentExportDto {
    pub attachment_id: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BackupKind {
    Auto,
    Manual,
    External,
    #[serde(rename = "pre_restore")]
    PreRestore,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCreateRequest {
    pub kind: BackupKind,
    pub target_dir: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupCreateDto {
    pub backup_id: String,
    pub path: String,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupDto {
    pub backup_id: String,
    pub path: String,
    pub kind: BackupKind,
    pub verified: bool,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: String,
    pub consistency: String,
    pub missing: Vec<String>,
    pub encryption: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlanRequest {
    pub backup_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlanDto {
    pub plan_token: String,
    pub compatible: bool,
    pub need_pre_backup: bool,
    pub backup_schema_version: u32,
    pub current_schema_version: u32,
    pub attachment_count: usize,
    pub warnings: Vec<String>,
    pub expires_at: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRunRequest {
    pub backup_path: String,
    pub password: Option<String>,
    pub plan_token: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreDto {
    pub restored: bool,
    pub pre_restore_backup: Option<String>,
    pub ai_key_reset_required: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupVerifyRequest {
    pub backup_path: String,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupVerifyDto {
    pub verified: bool,
    pub schema_version: u32,
    pub attachment_count: usize,
    pub consistency: String,
    pub warnings: Vec<String>,
}

// ---------- T7 附件链接 ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentLinkRequest {
    pub attachment_id: String,
    pub link_type: String,
    pub link_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentUnlinkRequest {
    pub link_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentLinkedRequest {
    pub link_type: String,
    pub link_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentLinkDto {
    pub link_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentUnlinkDto {
    pub removed: usize,
}

// ---------- T10 数据安全 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupHealthDto {
    pub last_local_at: Option<String>,
    pub last_external_at: Option<String>,
    pub same_disk_warning: bool,
    pub stale_days: Option<i64>,
    pub total_backups: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityCheckDto {
    pub integrity: String,
    pub foreign_key_violations: usize,
    pub scope_orphans: usize,
    pub counts: IntegrityCountsDto,
    pub schema_version: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityCountsDto {
    pub teachers: u64,
    pub classes: u64,
    pub students: u64,
    pub lessons: u64,
    pub attachments: u64,
}

// ---------- T3-4 教案模板 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LessonTemplateDto {
    pub id: String,
    pub name: String,
    pub subject_id: Option<String>,
    pub structure: serde_json::Value,
    pub is_builtin: bool,
}

// ---------- 审计留痕 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogDto {
    pub id: String,
    pub at: String,
    pub actor_teacher_id: Option<String>,
    pub action: String,
    pub object_type: Option<String>,
    pub object_ref_hash: Option<String>,
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub result: String,
    pub meta_json: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditListRequest {
    pub limit: Option<i64>,
}

// ---------- 行政事务（契约 §3.5） ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminTaskTypeDto {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub field_schema: serde_json::Value,
    pub checklist_template: serde_json::Value,
    pub default_due_offset_days: Option<i64>,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AdminTypeUpsertRequest {
    pub id: Option<String>,
    pub name: String,
    pub icon: Option<String>,
    pub field_schema: Option<serde_json::Value>,
    pub checklist_template: Option<serde_json::Value>,
    pub default_due_offset_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminTaskDto {
    pub id: String,
    pub type_id: String,
    pub type_name: String,
    pub scope_type: String,
    pub scope_id: String,
    pub title: String,
    pub description: Option<String>,
    pub due_at: Option<String>,
    pub remind_at: Option<String>,
    pub status: String,
    pub priority: i64,
    pub assignee_teacher_id: Option<String>,
    pub related_class_id: Option<String>,
    pub related_student_id: Option<String>,
    pub source: String,
    /// 来源引用：关联的课节 ID（schedule_occurrences.id）。
    pub source_ref: Option<String>,
    pub archived_at: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AdminTaskListRequest {
    pub status: Option<String>,
    pub type_id: Option<String>,
    pub class_id: Option<String>,
    pub include_archived: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AdminTaskUpsertRequest {
    pub id: Option<String>,
    pub type_id: String,
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub due_at: Option<String>,
    pub remind_at: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub assignee_teacher_id: Option<String>,
    pub related_class_id: Option<String>,
    pub related_student_id: Option<String>,
    /// 关联的课节 ID；更新时不传表示保持原关联。
    pub source_ref: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminTaskUpdateRequest {
    pub id: String,
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub due_at: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminArchiveRequest {
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminArchiveDto {
    pub archived: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminRestoreDto {
    pub restored: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminRestoreRequest {
    pub id: String,
}

// ---------- 公开课（契约 §3.6） ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonDto {
    pub id: String,
    pub author_teacher_id: String,
    pub scope_type: String,
    pub scope_id: String,
    pub title: String,
    pub subject_id: String,
    pub grade: Option<String>,
    pub class_id: Option<String>,
    pub lesson_id: Option<String>,
    pub lesson_date: Option<String>,
    pub location: Option<String>,
    pub lesson_type: String,
    pub status: String,
    pub relation: String,
    pub visibility: String,
    pub summary: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonListRequest {
    pub status: Option<String>,
    pub subject_id: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonUpsertRequest {
    pub id: Option<String>,
    pub title: String,
    pub subject_id: String,
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub grade: Option<String>,
    pub class_id: Option<String>,
    pub lesson_id: Option<String>,
    pub lesson_date: Option<String>,
    pub location: Option<String>,
    pub lesson_type: Option<String>,
    pub visibility: Option<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonStatusRequest {
    pub id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonMaterialDto {
    pub id: String,
    pub open_lesson_id: String,
    pub kind: String,
    pub attachment_id: Option<String>,
    pub lesson_version_id: Option<String>,
    pub title: Option<String>,
    pub seq: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonMaterialUpsertRequest {
    pub kind: String,
    pub attachment_id: Option<String>,
    pub lesson_version_id: Option<String>,
    pub title: Option<String>,
    pub seq: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonChildRequest {
    pub open_lesson_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonObservationDto {
    pub id: String,
    pub open_lesson_id: String,
    pub observer_name: String,
    pub observer_org: Option<String>,
    pub score: serde_json::Value,
    pub comments: String,
    pub observed_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservationUpsertRequest {
    pub observer_name: String,
    pub observer_org: Option<String>,
    pub score: Option<serde_json::Value>,
    pub comments: String,
    pub observed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenLessonReflectionDto {
    pub id: String,
    pub open_lesson_id: String,
    pub stage: String,
    pub content: String,
    pub version_no: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflectionUpsertRequest {
    pub stage: String,
    pub content: String,
}

// ---------- 成长记录 ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GrowthLogDto {
    pub id: String,
    pub teacher_id: String,
    pub at: String,
    pub kind: String,
    pub title: String,
    pub detail: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GrowthLogListRequest {
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrowthLogAddRequest {
    pub kind: String,
    pub title: String,
    pub detail: Option<serde_json::Value>,
}

// ---------- 今日工作台 / 课程表 / 课程工作流 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOccurrenceDto {
    pub id: String,
    pub semester_id: String,
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
    pub teacher_id: Option<String>,
    pub lesson_id: Option<String>,
    pub occurrence_date: String,
    pub slot: i64,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub is_recurring: bool,
    pub weekday: Option<i64>,
    pub status: String,
    pub notes: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub class_name: Option<String>,
    pub subject_name: Option<String>,
    pub teacher_name: Option<String>,
    pub lesson_title: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOccurrenceListRequest {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub semester_id: Option<String>,
    pub class_id: Option<String>,
    pub include_cancelled: Option<bool>,
    /// 兼容字段：课程表不再按任教 / 班主任关系过滤，传不传都返回当前教师自己排的全部课程。
    pub only_my_classes: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleUpsertRequest {
    pub id: Option<String>,
    pub semester_id: String,
    pub occurrence_date: String,
    pub slot: i64,
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
    pub lesson_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub is_recurring: Option<bool>,
    pub weekday: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleAdjustmentDto {
    pub id: String,
    pub occurrence_id: String,
    pub adjustment_kind: String,
    pub target_date: Option<String>,
    pub target_slot: Option<i64>,
    pub substitute_teacher_id: Option<String>,
    pub new_room: Option<String>,
    pub reason: String,
    pub applied_at: String,
    pub applied_by: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleAdjustmentRequest {
    pub occurrence_id: String,
    pub adjustment_kind: String,
    pub target_date: Option<String>,
    pub target_slot: Option<i64>,
    pub substitute_teacher_id: Option<String>,
    pub new_room: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteDto {
    pub id: String,
    pub teacher_id: String,
    pub content: String,
    pub category: String,
    pub occurred_at: String,
    pub class_id: Option<String>,
    pub student_id: Option<String>,
    pub lesson_id: Option<String>,
    pub occurrence_id: Option<String>,
    pub task_id: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub class_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteListRequest {
    pub category: Option<String>,
    pub lesson_id: Option<String>,
    pub occurrence_id: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteUpsertRequest {
    pub id: Option<String>,
    pub content: String,
    pub category: Option<String>,
    pub occurred_at: Option<String>,
    pub class_id: Option<String>,
    pub student_id: Option<String>,
    pub lesson_id: Option<String>,
    pub occurrence_id: Option<String>,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteCategorizeRequest {
    pub id: String,
    pub category: String,
    pub lesson_id: Option<String>,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowDto {
    pub id: String,
    pub occurrence_id: String,
    pub lesson_id: Option<String>,
    pub stage: String,
    pub workflow_version: i64,
    pub content: serde_json::Value,
    pub captured_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowUpsertRequest {
    pub occurrence_id: String,
    pub lesson_id: Option<String>,
    pub stage: String,
    pub content: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowStageRequest {
    pub occurrence_id: String,
    pub stage: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TodayOverviewDto {
    pub today: String,
    pub weekday: i64,
    pub weekday_label: String,
    pub course_count: i64,
    pub unscheduled_preps: i64,
    pub overdue_tasks: i64,
    pub todo_today: i64,
}

// ---------- 教材 / 章节树（课时 = 叶子章节；P1 后端补全，不改表结构） ----------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextbookListRequest {
    pub subject_id: Option<String>,
    /// 默认不返回已停用教材。
    pub include_archived: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookUpsertRequest {
    /// None = 新建；Some = 整体覆盖学科/名称/版本/年级。
    pub id: Option<String>,
    pub subject_id: String,
    pub name: String,
    pub edition: Option<String>,
    pub grade: Option<String>,
}

/// 教材：停用（is_archived）≠ 删除；停用后已有教案引用保持不变。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TextbookDto {
    pub id: String,
    pub subject_id: String,
    pub subject_name: Option<String>,
    pub name: String,
    pub edition: Option<String>,
    pub grade: Option<String>,
    pub is_archived: bool,
    pub chapter_count: i64,
    pub lesson_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookArchiveRequest {
    pub id: String,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterTreeRequest {
    /// None = 返回所有教材的根节点（各教材根节点混排，按 textbookId 区分）。
    pub textbook_id: Option<String>,
    pub subject_id: Option<String>,
    /// 默认不返回已停用教材的章节树。
    pub include_archived: Option<bool>,
}

/// 章节树节点。`is_period` = 没有子节点的叶子，即一个可排课、可挂教案的课时。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterNodeDto {
    pub id: String,
    pub textbook_id: Option<String>,
    pub parent_id: Option<String>,
    pub seq: i64,
    pub title: String,
    pub is_period: bool,
    pub lesson_count: i64,
    pub children: Vec<ChapterNodeDto>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterUpsertRequest {
    /// None = 新建（此时 textbook_id 必填）。
    pub id: Option<String>,
    pub textbook_id: Option<String>,
    /// Some = 挂到该父章节下；更新时不传表示保持原层级。
    pub parent_id: Option<String>,
    pub title: String,
    /// None = 新建时取同级最大序号 +1；更新时保持原序号（换了层级则排到末尾）。
    pub seq: Option<i64>,
    /// 仅更新时有效：把章节提到教材根层级。
    #[serde(default)]
    pub make_root: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDeleteRequest {
    pub id: String,
    /// 教师在风险提示里确认“仍然删除”后传 true。
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDeleteDto {
    pub deleted: usize,
}

// ---------- AI Provider 适配层 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub default_model: String,
    pub params_json: Option<String>,
    /// 只暴露"是否已配置"，密钥本体永不出后端。
    pub has_key: bool,
    pub is_default: bool,
    pub status: String,
    pub last_tested_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderUpsertRequest {
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub base_url: Option<String>,
    pub default_model: String,
    pub params_json: Option<String>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSetKeyRequest {
    pub provider_id: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiTestResultDto {
    pub ok: bool,
    pub latency_ms: u64,
    pub error_code: String,
    pub message: String,
    pub tested_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekCompatRequest {
    pub provider_id: String,
    pub purpose: String,
    pub model: Option<String>,
    pub messages: Vec<AiChatMessage>,
    pub temperature: Option<f64>,
    pub max_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiChatReplyDto {
    pub content: String,
    pub model: String,
    pub latency_ms: u64,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
}

// ---------- T6 教案与版本管理（契约 §3.4，R1/R2） ----------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonListRequest {
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub subject_id: Option<String>,
    pub semester_id: Option<String>,
    pub keyword: Option<String>,
    /// 按教材 / 章节节点过滤（配合教材章节树使用）。
    pub textbook_id: Option<String>,
    pub chapter_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LessonDto {
    pub id: String,
    pub author_teacher_id: String,
    pub scope_type: String,
    pub scope_id: String,
    pub title: String,
    pub subject_id: String,
    pub grade: Option<String>,
    pub textbook_id: Option<String>,
    pub chapter_id: Option<String>,
    pub semester_id: Option<String>,
    pub teaching_assignment_id: Option<String>,
    pub template_id: Option<String>,
    pub current_version_id: Option<String>,
    pub lesson_date: Option<String>,
    pub status: String,
    pub visibility: String,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub version_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonCreateRequest {
    pub title: String,
    pub subject_id: String,
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub grade: Option<String>,
    pub textbook_id: Option<String>,
    pub chapter_id: Option<String>,
    pub semester_id: Option<String>,
    pub teaching_assignment_id: Option<String>,
    pub template_id: Option<String>,
    pub lesson_date: Option<String>,
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonSaveVersionRequest {
    pub lesson_id: String,
    pub content: serde_json::Value,
    pub source: Option<String>,
    pub parent_version_id: Option<String>,
    pub title: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LessonVersionDto {
    pub id: String,
    pub lesson_id: String,
    pub version_no: i64,
    pub source: String,
    pub parent_version_id: Option<String>,
    pub title: Option<String>,
    pub content: serde_json::Value,
    pub ai_request_id: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonSetCurrentVersionRequest {
    pub lesson_id: String,
    pub version_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonVersionListRequest {
    pub lesson_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonVersionGetRequest {
    pub lesson_id: String,
    pub version_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LessonVersionSavedDto {
    pub version_id: String,
    pub version_no: i64,
}

// ---------- 第二阶段：课程表固定课程 / 调整历史 / 同教案授课记录 ----------

/// 新增一门固定课程：按学期起止日期把每个上课日展开成实例行。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSeriesCreateRequest {
    pub semester_id: String,
    /// 1=周一 … 7=周日。
    pub weekday: i64,
    pub slot: i64,
    /// 连堂节数（1–3），默认 1；第 n 节占用 slot+n-1。
    pub periods: Option<i64>,
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
    pub lesson_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub notes: Option<String>,
    /// all（每周）| odd（单周）| even（双周）；默认 all。周次从学期开始日期所在周算第 1 周。
    pub week_parity: Option<String>,
    /// 课程自身的起止日期（须落在学期内），不传即整个学期。
    pub from_date: Option<String>,
    pub to_date: Option<String>,
}

/// 批量操作结果：affected = 实际写入行数；skipped = 因时段被占用而跳过的行数。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleBulkResultDto {
    pub affected: usize,
    pub skipped: usize,
    pub skipped_dates: Vec<String>,
}

/// 修改整个学期的固定课程：命中“同学期、同星期、同节次”的全部未上课实例。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSeriesUpdateRequest {
    pub semester_id: String,
    pub weekday: i64,
    pub slot: i64,
    /// 用来区分同一时段的单双周两门课；传了就只改这一门。
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
    /// 只改这一天及以后的实例；不传 = 从今天起。
    pub from_date: Option<String>,
    pub new_weekday: Option<i64>,
    pub new_slot: Option<i64>,
    /// 以下字段 None = 保持不变；clear_lesson = 解除教案关联。
    pub class_id_new: Option<String>,
    pub subject_id_new: Option<String>,
    pub lesson_id_new: Option<String>,
    pub clear_lesson: Option<bool>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDeleteRequest {
    pub id: String,
    /// 教师在风险提示里确认“仍然删除”后传 true；不传时留有授课记录的课节只返回风险说明。
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDeleteDto {
    pub deleted: usize,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleAdjustmentListRequest {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleAdjustmentHistoryDto {
    pub id: String,
    pub occurrence_id: String,
    pub adjustment_kind: String,
    pub target_date: Option<String>,
    pub target_slot: Option<i64>,
    pub new_room: Option<String>,
    pub reason: String,
    pub applied_at: String,
    /// 被调整课程当前所在的日期与节次。
    pub occurrence_date: Option<String>,
    pub slot: Option<i64>,
    pub class_name: Option<String>,
    pub subject_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowLessonHistoryRequest {
    pub lesson_id: String,
    pub limit: Option<i64>,
}

/// 同一份教案的历次实际授课记录（计划与实际分开：这里只有工作流快照）。
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowHistoryDto {
    pub id: String,
    pub occurrence_id: String,
    pub occurrence_date: String,
    pub slot: i64,
    pub class_name: Option<String>,
    pub subject_name: Option<String>,
    pub stage: String,
    pub workflow_version: i64,
    pub content: serde_json::Value,
    pub captured_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookDeleteRequest {
    pub id: String,
    /// 教师在风险提示里确认“仍然删除”后传 true。
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TextbookDeleteDto {
    pub deleted: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonDeleteRequest {
    pub id: String,
    /// 教师在风险提示里确认“仍然删除”后传 true。
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LessonDeleteDto {
    pub deleted: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderDeleteRequest {
    pub provider_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentLinkInfoDto {
    pub link_id: String,
    pub link_type: String,
    /// 被挂载对象的 ID。
    pub target_id: String,
    /// 关联对象的名称（教案标题、任务标题等）；查不到时为 null。
    pub target_label: Option<String>,
}

/// 附件库全量列表项：附件本体 + 它挂在哪些业务对象上。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentListDto {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
    pub mime: Option<String>,
    pub size_bytes: u64,
    pub created_at: String,
    pub links: Vec<AttachmentLinkInfoDto>,
}
