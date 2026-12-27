use crate::commands::error::{run_command, CommandResult};
use crate::commands::state::CoreState;
use crate::services::contracts::{
    AuditListRequest, AuditLogDto, ClassCreateRequest, ClassDto, ClassListRequest,
    ClassRoleCreateRequest, ClassRoleDto, ClassRoleListRequest, ClassRoleUpdateRequest, EndedDto,
    RelationshipEndRequest, RelationshipVoidRequest, SchoolDto, SchoolUpsertRequest, SemesterDto,
    StudentDto, StudentGraduateDto, StudentGraduateRequest, StudentImportCommitRequest,
    StudentImportPreviewDto, StudentImportPreviewRequest, StudentImportResultDto,
    StudentImportUndoDto, StudentImportUndoRequest, StudentListRequest, StudentMoveDto,
    StudentMoveRequest, StudentUpdateRequest, SubjectDto, TeacherDto, TeacherUpdateRequest,
    TeachingAssignmentCreateRequest, TeachingAssignmentDto, TeachingAssignmentListRequest,
    TeachingAssignmentUpdateRequest, WorkspaceDto, YearDto,
};
use crate::services::policy::{AccessPolicy, Action};
use tauri::State;

#[tauri::command]
pub async fn audit_list(
    state: State<'_, CoreState>,
    request: AuditListRequest,
) -> CommandResult<Vec<AuditLogDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.recent_audit(request.limit)
    })
    .await
}

#[tauri::command]
pub async fn teacher_me(state: State<'_, CoreState>) -> CommandResult<Option<TeacherDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityRead)?;
        service.teacher()
    })
    .await
}

#[tauri::command]
pub async fn teacher_update(
    state: State<'_, CoreState>,
    request: TeacherUpdateRequest,
) -> CommandResult<TeacherDto> {
    // 旧入口（教师与班级页改名/职称）：统一走 ProfileService，与个人中心共用一条校验与写入路径。
    let service = state.profile.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::IdentityWrite)?;
        let teacher = service.update_self_basic(
            request.name.as_deref(),
            request.title.as_deref(),
        )?;
        policy.activate(teacher.id.clone())?;
        Ok(teacher)
    })
    .await
}

#[tauri::command]
pub async fn year_list(state: State<'_, CoreState>) -> CommandResult<Vec<YearDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.years()
    })
    .await
}

#[tauri::command]
pub async fn semester_list(
    state: State<'_, CoreState>,
    year_id: Option<String>,
) -> CommandResult<Vec<SemesterDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.semesters(year_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn class_list(
    state: State<'_, CoreState>,
    request: ClassListRequest,
) -> CommandResult<Vec<ClassDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.classes(
            request.year_id.as_deref(),
            request.include_archived.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
pub async fn class_create(
    state: State<'_, CoreState>,
    request: ClassCreateRequest,
) -> CommandResult<ClassDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create_class(request)
    })
    .await
}

#[tauri::command]
pub async fn school_upsert(
    state: State<'_, CoreState>,
    request: SchoolUpsertRequest,
) -> CommandResult<SchoolDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.upsert_school(request)
    })
    .await
}

#[tauri::command]
pub async fn workspace_list(state: State<'_, CoreState>) -> CommandResult<Vec<WorkspaceDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.workspaces()
    })
    .await
}

#[tauri::command]
pub async fn subject_list(state: State<'_, CoreState>) -> CommandResult<Vec<SubjectDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.subjects()
    })
    .await
}

#[tauri::command]
pub async fn teaching_assign_list(
    state: State<'_, CoreState>,
    request: TeachingAssignmentListRequest,
) -> CommandResult<Vec<TeachingAssignmentDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.teaching_assignments(
            request.class_id.as_deref(),
            request.teacher_id.as_deref(),
            request.semester_id.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn teaching_assign_create(
    state: State<'_, CoreState>,
    request: TeachingAssignmentCreateRequest,
) -> CommandResult<TeachingAssignmentDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create_teaching_assignment(request)
    })
    .await
}

#[tauri::command]
pub async fn teaching_assign_update(
    state: State<'_, CoreState>,
    request: TeachingAssignmentUpdateRequest,
) -> CommandResult<TeachingAssignmentDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.update_teaching_assignment(request)
    })
    .await
}

#[tauri::command]
pub async fn teaching_assign_end(
    state: State<'_, CoreState>,
    request: RelationshipEndRequest,
) -> CommandResult<EndedDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.end_teaching_assignment(&request.id, &request.end_date)?;
        Ok(EndedDto { ended: true })
    })
    .await
}

#[tauri::command]
pub async fn teaching_assign_void(
    state: State<'_, CoreState>,
    request: RelationshipVoidRequest,
) -> CommandResult<TeachingAssignmentDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.void_teaching_assignment(&request.id, &request.reason)
    })
    .await
}

#[tauri::command]
pub async fn class_role_list(
    state: State<'_, CoreState>,
    request: ClassRoleListRequest,
) -> CommandResult<Vec<ClassRoleDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.class_roles(request.class_id.as_deref(), request.semester_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn class_role_assign_create(
    state: State<'_, CoreState>,
    request: ClassRoleCreateRequest,
) -> CommandResult<ClassRoleDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.create_class_role(request)
    })
    .await
}

#[tauri::command]
pub async fn class_role_assign_update(
    state: State<'_, CoreState>,
    request: ClassRoleUpdateRequest,
) -> CommandResult<ClassRoleDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.update_class_role(request)
    })
    .await
}

#[tauri::command]
pub async fn class_role_assign_end(
    state: State<'_, CoreState>,
    request: RelationshipEndRequest,
) -> CommandResult<EndedDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.end_class_role(&request.id, &request.end_date)?;
        Ok(EndedDto { ended: true })
    })
    .await
}

#[tauri::command]
pub async fn class_role_assign_void(
    state: State<'_, CoreState>,
    request: RelationshipVoidRequest,
) -> CommandResult<ClassRoleDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.void_class_role(&request.id, &request.reason)
    })
    .await
}

#[tauri::command]
pub async fn student_import_preview(
    state: State<'_, CoreState>,
    request: StudentImportPreviewRequest,
) -> CommandResult<StudentImportPreviewDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.preview_student_import(&request.class_id, &request.semester_id, &request.raw_text)
    })
    .await
}

#[tauri::command]
pub async fn student_import_commit(
    state: State<'_, CoreState>,
    request: StudentImportCommitRequest,
) -> CommandResult<StudentImportResultDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.commit_student_import(request)
    })
    .await
}

#[tauri::command]
pub async fn student_import_undo(
    state: State<'_, CoreState>,
    request: StudentImportUndoRequest,
) -> CommandResult<StudentImportUndoDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        let undone = service.undo_student_import(&request.op_id)?;
        Ok(StudentImportUndoDto { undone })
    })
    .await
}

#[tauri::command]
pub async fn student_list(
    state: State<'_, CoreState>,
    request: StudentListRequest,
) -> CommandResult<Vec<StudentDto>> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessRead)?;
        service.students(
            request.class_id.as_deref(),
            request.semester_id.as_deref(),
            request.keyword.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn student_update(
    state: State<'_, CoreState>,
    request: StudentUpdateRequest,
) -> CommandResult<StudentDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.update_student(request)
    })
    .await
}

#[tauri::command]
pub async fn student_move(
    state: State<'_, CoreState>,
    request: StudentMoveRequest,
) -> CommandResult<StudentMoveDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        service.move_student(
            &request.student_id,
            &request.to_class_id,
            &request.semester_id,
            &request.reason,
        )
    })
    .await
}

#[tauri::command]
pub async fn student_graduate(
    state: State<'_, CoreState>,
    request: StudentGraduateRequest,
) -> CommandResult<StudentGraduateDto> {
    let service = state.workstations.clone();
    let policy = state.policy.clone();
    run_command(move || {
        policy.ensure(Action::BusinessWrite)?;
        let graduated = service.graduate_students(&request.class_id, &request.semester_id)?;
        Ok(StudentGraduateDto { graduated })
    })
    .await
}
