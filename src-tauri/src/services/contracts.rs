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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeacherUpdateRequest {
    pub name: Option<String>,
    pub title: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_id: Option<String>,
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

// ---------- T6 教案与版本管理（契约 §3.4，R1/R2） ----------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonListRequest {
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
    pub subject_id: Option<String>,
    pub semester_id: Option<String>,
    pub keyword: Option<String>,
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

// ---------- 本轮集中完善：课程表 / 授课实例（迁移 003） ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRuleDto {
    pub id: String,
    pub teacher_id: String,
    pub teaching_assignment_id: String,
    pub semester_id: String,
    pub class_id: String,
    pub class_name: String,
    pub subject_id: String,
    pub subject_name: String,
    pub weekday: i64,
    pub period_no: i64,
    pub start_time: String,
    pub end_time: String,
    pub room: Option<String>,
    pub default_lesson_id: Option<String>,
    pub default_chapter_id: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRuleUpsertRequest {
    pub id: Option<String>,
    pub teaching_assignment_id: String,
    pub semester_id: String,
    pub weekday: i64,
    pub period_no: i64,
    pub start_time: String,
    pub end_time: String,
    pub room: Option<String>,
    pub default_lesson_id: Option<String>,
    pub default_chapter_id: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRuleListRequest {
    pub semester_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverrideDto {
    pub id: String,
    pub rule_id: Option<String>,
    pub teacher_id: String,
    pub teaching_assignment_id: Option<String>,
    pub class_id: Option<String>,
    pub class_name: Option<String>,
    pub subject_id: Option<String>,
    pub semester_id: String,
    pub session_date: String,
    pub override_type: String,
    pub new_date: Option<String>,
    pub new_period_no: Option<i64>,
    pub new_start_time: Option<String>,
    pub new_end_time: Option<String>,
    pub substitute_teacher_id: Option<String>,
    pub substitute_name: Option<String>,
    pub room: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverrideCreateRequest {
    pub rule_id: Option<String>,
    pub teaching_assignment_id: Option<String>,
    pub class_id: Option<String>,
    pub subject_id: Option<String>,
    pub semester_id: String,
    pub session_date: String,
    pub override_type: String,
    pub new_date: Option<String>,
    pub new_period_no: Option<i64>,
    pub new_start_time: Option<String>,
    pub new_end_time: Option<String>,
    pub substitute_teacher_id: Option<String>,
    pub substitute_name: Option<String>,
    pub room: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverrideListRequest {
    pub semester_id: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub id: String,
    pub session_date: String,
    pub semester_id: String,
    pub teaching_assignment_id: Option<String>,
    pub class_id: String,
    pub class_name: String,
    pub subject_id: Option<String>,
    pub subject_name: Option<String>,
    pub teacher_id: String,
    pub rule_id: Option<String>,
    pub override_id: Option<String>,
    pub period_no: Option<i64>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub substitute_name: Option<String>,
    pub session_kind: String,
    pub status: String,
    pub lesson_id: Option<String>,
    pub lesson_title: Option<String>,
    pub lesson_version_id: Option<String>,
    pub lesson_version_no: Option<i64>,
    pub chapter_id: Option<String>,
    pub chapter_title: Option<String>,
    pub prep_status: String,
    pub prep_note: Option<String>,
    pub actual_progress: Option<String>,
    pub unfinished: Option<String>,
    pub reflection: Option<String>,
    pub next_adjustments: Option<String>,
    pub observations: Option<String>,
    pub homework: Option<String>,
    pub class_adjustments: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDayRequest {
    pub date: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRangeRequest {
    pub from_date: String,
    pub to_date: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLinkLessonRequest {
    pub session_id: String,
    pub lesson_id: String,
    pub chapter_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUpdatePrepRequest {
    pub session_id: String,
    pub prep_status: Option<String>,
    pub prep_note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUpdateRecordRequest {
    pub session_id: String,
    pub actual_progress: Option<String>,
    pub unfinished: Option<String>,
    pub reflection: Option<String>,
    pub next_adjustments: Option<String>,
    pub observations: Option<String>,
    pub homework: Option<String>,
    pub class_adjustments: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionLeftoversDto {
    pub previous_session_id: Option<String>,
    pub previous_date: Option<String>,
    pub lesson_title: Option<String>,
    pub actual_progress: Option<String>,
    pub unfinished: Option<String>,
    pub next_adjustments: Option<String>,
    pub observations: Option<String>,
}

// ---------- 本轮集中完善：教学材料（契约 §3.4 既有命令补实现） ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MaterialDto {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub attachment_id: Option<String>,
    pub url: Option<String>,
    pub subject_id: Option<String>,
    pub grade: Option<String>,
    pub tags: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialCreateRequest {
    pub title: String,
    pub kind: String,
    pub attachment_id: Option<String>,
    pub url: Option<String>,
    pub subject_id: Option<String>,
    pub grade: Option<String>,
    pub tags: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MaterialListRequest {
    pub subject_id: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMaterialLinkRequest {
    pub session_id: String,
    pub material_id: String,
}

// ---------- 本轮集中完善：通用工作任务 / 随手记录（迁移 003） ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskDto {
    pub id: String,
    pub teacher_id: String,
    pub category: String,
    pub title: String,
    pub detail: Option<String>,
    pub source: String,
    pub source_ref_id: Option<String>,
    pub session_id: Option<String>,
    pub session_date: Option<String>,
    pub class_id: Option<String>,
    pub class_name: Option<String>,
    pub priority: String,
    pub status: String,
    pub due_at: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskCreateRequest {
    pub category: String,
    pub title: String,
    pub detail: Option<String>,
    pub source: Option<String>,
    pub source_ref_id: Option<String>,
    pub session_id: Option<String>,
    pub class_id: Option<String>,
    pub priority: Option<String>,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskUpdateRequest {
    pub id: String,
    pub title: Option<String>,
    pub detail: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub due_at: Option<String>,
    pub session_id: Option<String>,
    pub class_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskListRequest {
    pub status: Option<String>,
    pub category: Option<String>,
    pub date: Option<String>,
    pub include_done: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskPostponeRequest {
    pub id: String,
    pub due_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkTaskSyncDto {
    pub created: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteDto {
    pub id: String,
    pub teacher_id: String,
    pub content: String,
    pub filed_kind: Option<String>,
    pub filed_ref_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteCreateRequest {
    pub content: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteListRequest {
    pub include_filed: Option<bool>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteFileRequest {
    pub note_id: String,
    pub target: String,
    pub category: Option<String>,
}

// ---------- 本轮集中完善：教材 / 章节目录维护 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TextbookDto {
    pub id: String,
    pub subject_id: String,
    pub subject_name: Option<String>,
    pub name: String,
    pub edition: Option<String>,
    pub grade: Option<String>,
    pub chapter_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookUpsertRequest {
    pub id: Option<String>,
    pub subject_id: String,
    pub name: String,
    pub edition: Option<String>,
    pub grade: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDto {
    pub id: String,
    pub textbook_id: String,
    pub parent_id: Option<String>,
    pub seq: i64,
    pub title: String,
    pub depth: i64,
    pub lesson_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterUpsertRequest {
    pub id: Option<String>,
    pub textbook_id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub seq: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterMoveRequest {
    pub id: String,
    pub textbook_id: String,
    pub direction: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDeleteRequest {
    pub id: String,
    pub textbook_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookListRequest {
    pub subject_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterListRequest {
    pub textbook_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportChapterRow {
    pub title: String,
    pub depth: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TextbookImportPreviewDto {
    pub rows: Vec<ImportChapterRow>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookImportPreviewRequest {
    pub textbook_id: String,
    pub raw_text: Option<String>,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextbookImportApplyRequest {
    pub textbook_id: String,
    pub rows: Vec<ImportChapterRow>,
}

// ---------- 本轮集中完善：AI Provider 基础设施 ----------

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub default_model: String,
    pub params_json: Option<String>,
    pub has_key: bool,
    pub is_default: bool,
    pub status: String,
    pub last_tested_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderSaveRequest {
    pub id: Option<String>,
    pub name: String,
    pub kind: Option<String>,
    pub base_url: String,
    pub default_model: String,
    pub params_json: Option<String>,
    pub api_key: Option<String>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderTestDto {
    pub ok: bool,
    pub message: String,
    pub latency_ms: Option<i64>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatPreviewRequest {
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub purpose: String,
    pub messages: Vec<AiChatMessage>,
    pub contains_student_data: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiChatPreviewDto {
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub payload_json: String,
    pub payload_hash: String,
    pub contains_student_data: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatSendRequest {
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub purpose: String,
    pub messages: Vec<AiChatMessage>,
    pub contains_student_data: bool,
    pub grant_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResultDto {
    pub request_id: String,
    pub provider_id: String,
    pub model: String,
    pub content: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DataGrantDto {
    pub id: String,
    pub teacher_id: String,
    pub purpose: String,
    pub level: String,
    pub scope_json: String,
    pub payload_hash: Option<String>,
    pub include_names: bool,
    pub created_at: String,
    pub expires_at: String,
    pub used_at: Option<String>,
    pub revoked_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataGrantCreateRequest {
    pub purpose: String,
    pub level: Option<String>,
    pub scope_json: Option<String>,
    pub payload_hash: Option<String>,
    pub include_names: Option<bool>,
    pub ttl_minutes: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TodayCountsDto {
    pub date: String,
    pub weekday: i64,
    pub session_total: usize,
    pub prep_pending: usize,
    pub task_todo: usize,
    pub task_overdue: usize,
}
