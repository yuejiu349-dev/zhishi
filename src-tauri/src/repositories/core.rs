use crate::crypto::Key;
use crate::db::{
    export_database, open_connection, schema_version, validate_database, Db, DbError, DbResult,
};
use crate::repositories::{
    classes, lessons, profile, relationships, students, teachers, textbook, workbench, workspace,
};
use crate::services::contracts::{
    AdminTaskDto, AdminTaskListRequest, AdminTaskTypeDto, AdminTaskUpsertRequest,
    AuditLogDto, BackupDto, BackupKind, ChapterNodeDto, ChapterTreeRequest,
    ChapterUpsertRequest, ClassDto, ClassRoleCreateRequest, ClassRoleDto,
    ClassRoleUpdateRequest, GrowthLogDto, LessonCreateRequest, LessonDto, LessonListRequest,
    LessonSaveVersionRequest, LessonTemplateDto, LessonVersionDto, LessonVersionSavedDto,
    ObservationUpsertRequest, OpenLessonDto, OpenLessonListRequest, OpenLessonMaterialDto,
    OpenLessonMaterialUpsertRequest, OpenLessonObservationDto, OpenLessonReflectionDto,
    OpenLessonUpsertRequest, QuickNoteDto, QuickNoteListRequest, QuickNoteUpsertRequest,
    ReflectionUpsertRequest, ScheduleAdjustmentDto, ScheduleAdjustmentHistoryDto,
    ScheduleAdjustmentListRequest, ScheduleAdjustmentRequest, ScheduleBulkResultDto,
    ScheduleOccurrenceDto, ScheduleOccurrenceListRequest, ScheduleSeriesCreateRequest,
    ScheduleSeriesUpdateRequest, ScheduleUpsertRequest, SchoolDto,
    SemesterDto, StudentDto, StudentImportCommitRequest, StudentImportPreviewDto,
    StudentImportResultDto, StudentMoveDto, StudentUpdateRequest, SubjectDto, SubjectTeacherDto,
    TeacherDto, TeachingAssignmentCreateRequest, TeachingAssignmentDto,
    TeachingAssignmentUpdateRequest, TextbookArchiveRequest, TextbookDto, TextbookListRequest,
    TextbookUpsertRequest, WorkflowDto, WorkflowHistoryDto, WorkflowUpsertRequest, WorkspaceDto,
    YearDto,
};
use crate::services::error::{CoreError, ErrorCode, Result, RiskNotice};
use crate::services::repository::{
    AttachmentLinkRow, AttachmentRecord, DatabaseCounts, DatabaseInspection, NewAttachment,
    NewBackupRecord, Repository,
};
use crate::services::{iso8601_now, random_id};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use std::path::Path;

pub struct LocalRepository {
    db: Db,
}

impl LocalRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    pub fn schema_version(&self) -> Result<u32> {
        map_db(self.db.read(|connection| schema_version(connection)))
    }

    pub fn self_teacher_id(&self) -> Result<Option<String>> {
        map_db(self.db.read(|connection| {
            Ok(connection
                .query_row(
                    "SELECT value FROM app_meta WHERE key='self_teacher_id'",
                    [],
                    |row| row.get(0),
                )
                .optional()?)
        }))
    }

    pub fn self_teacher(&self) -> Result<Option<TeacherDto>> {
        let Some(id) = self.self_teacher_id()? else {
            return Ok(None);
        };
        map_db(
            self.db.read(|connection| match profile::get(connection, &id) {
                Ok(teacher) => Ok(Some(TeacherDto {
                    id: teacher.id,
                    name: teacher.name,
                    title: teacher.title,
                    primary_subject_id: teacher.primary_subject_id,
                    updated_at: teacher.updated_at,
                    startup_lock: teacher.startup_lock,
                })),
                Err(DbError::NotFound(_)) => Ok(None),
                Err(error) => Err(error),
            }),
        )
    }

    pub fn upsert_self_teacher(
        &self,
        name: Option<&str>,
        title: Option<&str>,
    ) -> Result<TeacherDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let existing_id: Option<String> = tx
                .query_row(
                    "SELECT value FROM app_meta WHERE key='self_teacher_id'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let id = if let Some(id) = existing_id {
                let changed = tx.execute(
                    "UPDATE teachers
                        SET name=COALESCE(?2,name),
                            title=CASE WHEN ?3 IS NULL THEN title ELSE NULLIF(?3,'') END,
                            updated_at=?4
                      WHERE id=?1 AND deleted_at IS NULL",
                    params![id, name, title, now],
                )?;
                if changed != 1 {
                    return Err(DbError::Integrity(
                        "本地教师身份指向了不存在的教师记录".into(),
                    ));
                }
                id
            } else {
                let name = name.ok_or_else(|| {
                    DbError::InvalidInput("首次建档必须填写教师姓名".into())
                })?;
                let id = random_id("teacher");
                teachers::insert(
                    tx,
                    teachers::NewTeacher {
                        id: &id,
                        staff_no: None,
                        name,
                        title: title.filter(|value| !value.is_empty()),
                        primary_subject_id: None,
                        note: None,
                        now: &now,
                    },
                )?;
                tx.execute(
                    "INSERT INTO app_meta (key,value,updated_at) VALUES ('self_teacher_id',?1,?2)
                     ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                    params![id, now],
                )?;
                initialize_academic_calendar(tx, &now)?;
                id
            };
            Ok(teacher_dto(tx, &id)?)
        }))
    }

    pub fn list_years(&self) -> Result<Vec<YearDto>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,name,start_date,end_date,is_current
                   FROM academic_years ORDER BY start_date DESC,id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(YearDto {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    start_date: row.get(2)?,
                    end_date: row.get(3)?,
                    is_current: row.get::<_, i64>(4)? == 1,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    pub fn list_semesters(&self, year_id: Option<&str>) -> Result<Vec<SemesterDto>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,academic_year_id,name,seq,start_date,end_date,is_current
                   FROM semesters
                  WHERE (?1 IS NULL OR academic_year_id=?1)
                  ORDER BY academic_year_id,seq",
            )?;
            let rows = statement.query_map(params![year_id], |row| {
                Ok(SemesterDto {
                    id: row.get(0)?,
                    academic_year_id: row.get(1)?,
                    name: row.get(2)?,
                    seq: row.get(3)?,
                    start_date: row.get(4)?,
                    end_date: row.get(5)?,
                    is_current: row.get::<_, i64>(6)? == 1,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    pub fn create_class(
        &self,
        academic_year_id: &str,
        name: &str,
        grade: &str,
        class_no: Option<i64>,
    ) -> Result<ClassDto> {
        let owner = self
            .self_teacher_id()?
            .ok_or_else(|| CoreError::forbidden("请先完成教师建档，再创建班级"))?;
        let academic_year_id = academic_year_id.trim();
        if academic_year_id.is_empty() {
            return Err(CoreError::validation("请选择学年"));
        }
        let now = iso8601_now();
        let id = random_id("class");
        map_db(self.db.write(|tx| {
            let year_exists: i64 = tx.query_row(
                "SELECT count(*) FROM academic_years WHERE id=?1",
                params![academic_year_id],
                |row| row.get(0),
            )?;
            if year_exists != 1 {
                return Err(DbError::InvalidInput("所选学年不存在".into()));
            }
            let duplicate: Option<String> = tx
                .query_row(
                    "SELECT id FROM classes
                      WHERE academic_year_id=?1 AND name=?2 AND deleted_at IS NULL
                        AND owner_teacher_id=?3",
                    params![academic_year_id, name, owner],
                    |row| row.get(0),
                )
                .optional()?;
            if duplicate.is_some() {
                return Err(DbError::Conflict(
                    "该学年已经存在同名班级，请修改班级名称".into(),
                ));
            }
            classes::insert(
                tx,
                classes::NewClass {
                    id: &id,
                    academic_year_id,
                    name,
                    grade,
                    class_no,
                    note: None,
                    owner_teacher_id: &owner,
                    now: &now,
                },
            )?;
            class_by_id(tx, &id)
        }))
    }

    pub fn list_classes(
        &self,
        year_id: Option<&str>,
        include_archived: bool,
    ) -> Result<Vec<ClassDto>> {
        // 只显示当前教师自己的班级；其他档案的班级不可见、不可选。
        let owner = self.self_teacher_id()?;
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT c.id,c.academic_year_id,c.name,c.grade,c.class_no,c.status,c.updated_at,
                        (SELECT count(*) FROM student_class_history h
                          WHERE h.class_id=c.id AND h.left_on IS NULL) AS student_count,
                        (SELECT t.name FROM class_management_roles r
                          JOIN teachers t ON t.id=r.teacher_id
                          WHERE r.class_id=c.id AND r.role='homeroom'
                            AND r.status<>'ended' AND r.voided_at IS NULL
                          ORDER BY r.start_date DESC LIMIT 1) AS head_name
                   FROM classes c
                  WHERE c.deleted_at IS NULL
                    AND c.owner_teacher_id=?3
                    AND (?1 IS NULL OR c.academic_year_id=?1)
                    AND (?2=1 OR c.status<>'archived')
                  ORDER BY c.academic_year_id DESC,c.class_no,c.name,c.id",
            )?;
            let rows = statement.query_map(
                params![year_id, include_archived as i64, owner],
                |row| {
                    Ok(ClassDto {
                        id: row.get(0)?,
                        academic_year_id: row.get(1)?,
                        name: row.get(2)?,
                        grade: row.get(3)?,
                        class_no: row.get(4)?,
                        status: row.get(5)?,
                        updated_at: row.get(6)?,
                        student_count: row.get(7)?,
                        head_teacher_name: row.get(8)?,
                        subject_teachers: Vec::new(),
                    })
                },
            )?;
            let mut classes = rows.collect::<std::result::Result<Vec<_>, _>>()?;
            drop(statement);
            for class in &mut classes {
                class.subject_teachers = subject_teachers(connection, &class.id)?;
            }
            Ok(classes)
        }))
    }

    pub fn upsert_school(
        &self,
        id: Option<&str>,
        name: &str,
        region: Option<&str>,
    ) -> Result<SchoolDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let id = if let Some(id) = id.filter(|id| !id.trim().is_empty()) {
                let changed = tx.execute(
                    "UPDATE schools SET name=?2,region=?3,updated_at=?4 WHERE id=?1",
                    params![id, name, region, now],
                )?;
                if changed != 1 {
                    return Err(DbError::NotFound(format!("school {id}")));
                }
                id.to_owned()
            } else if let Some(existing) = tx
                .query_row(
                    "SELECT id FROM schools WHERE name=?1 ORDER BY created_at LIMIT 1",
                    params![name],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
            {
                existing
            } else {
                let id = random_id("school");
                tx.execute(
                    "INSERT INTO schools (id,name,region,created_at,updated_at)
                     VALUES (?1,?2,?3,?4,?4)",
                    params![id, name, region, now],
                )?;
                id
            };
            Ok(tx.query_row(
                "SELECT id,name,region,updated_at FROM schools WHERE id=?1",
                params![id],
                |row| {
                    Ok(SchoolDto {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        region: row.get(2)?,
                        updated_at: row.get(3)?,
                    })
                },
            )?)
        }))
    }

    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceDto>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT scope_type,scope_id,label,kind_label,anchor_id
                   FROM v_workspaces
                  ORDER BY CASE scope_type WHEN 'personal' THEN 1 WHEN 'class' THEN 2 ELSE 3 END,
                           label,scope_id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(WorkspaceDto {
                    scope_type: row.get(0)?,
                    scope_id: row.get(1)?,
                    label: row.get(2)?,
                    kind_label: row.get(3)?,
                    anchor_id: row.get(4)?,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    pub fn list_subjects(&self) -> Result<Vec<SubjectDto>> {
        map_db(self.db.read(relationships::list_subjects))
    }

    pub fn list_teaching_assignments(
        &self,
        class_id: Option<&str>,
        teacher_id: Option<&str>,
        semester_id: Option<&str>,
    ) -> Result<Vec<TeachingAssignmentDto>> {
        map_db(self.db.read(|connection| {
            relationships::list_teaching(connection, class_id, teacher_id, semester_id)
        }))
    }

    pub fn create_teaching_assignment(
        &self,
        request: &TeachingAssignmentCreateRequest,
    ) -> Result<TeachingAssignmentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::create_teaching(tx, request, &now)),
        )
    }

    pub fn update_teaching_assignment(
        &self,
        request: &TeachingAssignmentUpdateRequest,
    ) -> Result<TeachingAssignmentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::update_teaching(tx, request, &now)),
        )
    }

    pub fn end_teaching_assignment(
        &self,
        id: &str,
        end_date: &str,
    ) -> Result<TeachingAssignmentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::end_teaching(tx, id, end_date, &now)),
        )
    }

    pub fn void_teaching_assignment(
        &self,
        id: &str,
        reason: &str,
    ) -> Result<TeachingAssignmentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::void_teaching(tx, id, reason, &now)),
        )
    }

    pub fn list_class_roles(
        &self,
        class_id: Option<&str>,
        semester_id: Option<&str>,
    ) -> Result<Vec<ClassRoleDto>> {
        map_db(
            self.db
                .read(|connection| relationships::list_roles(connection, class_id, semester_id)),
        )
    }

    pub fn create_class_role(&self, request: &ClassRoleCreateRequest) -> Result<ClassRoleDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::create_role(tx, request, &now)),
        )
    }

    pub fn update_class_role(&self, request: &ClassRoleUpdateRequest) -> Result<ClassRoleDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::update_role(tx, request, &now)),
        )
    }

    pub fn end_class_role(&self, id: &str, end_date: &str) -> Result<ClassRoleDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::end_role(tx, id, end_date, &now)),
        )
    }

    pub fn void_class_role(&self, id: &str, reason: &str) -> Result<ClassRoleDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| relationships::void_role(tx, id, reason, &now)),
        )
    }

    pub fn preview_student_import(
        &self,
        teacher_id: &str,
        class_id: &str,
        semester_id: &str,
        raw_text: &str,
    ) -> Result<StudentImportPreviewDto> {
        map_db(self.db.read(|connection| {
            students::preview_import(connection, teacher_id, class_id, semester_id, raw_text)
        }))
    }

    pub fn commit_student_import(
        &self,
        teacher_id: &str,
        request: &StudentImportCommitRequest,
    ) -> Result<StudentImportResultDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| students::commit_import(tx, teacher_id, request, &now)),
        )
    }

    pub fn undo_student_import(&self, teacher_id: &str, op_id: &str) -> Result<usize> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| students::undo_import(tx, teacher_id, op_id, &now)),
        )
    }

    pub fn list_students(
        &self,
        teacher_id: &str,
        class_id: Option<&str>,
        semester_id: Option<&str>,
        keyword: Option<&str>,
    ) -> Result<Vec<StudentDto>> {
        map_db(self.db.read(|connection| {
            students::list_students(connection, teacher_id, class_id, semester_id, keyword)
        }))
    }

    pub fn update_student(
        &self,
        teacher_id: &str,
        request: &StudentUpdateRequest,
    ) -> Result<StudentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| students::update_student(tx, teacher_id, request, &now)),
        )
    }

    pub fn move_student(
        &self,
        teacher_id: &str,
        student_id: &str,
        to_class_id: &str,
        semester_id: &str,
        reason: &str,
    ) -> Result<StudentMoveDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            students::move_student(
                tx,
                teacher_id,
                student_id,
                to_class_id,
                semester_id,
                reason,
                &now,
            )
        }))
    }

    pub fn graduate_students(
        &self,
        teacher_id: &str,
        class_id: &str,
        semester_id: &str,
    ) -> Result<usize> {
        let now = iso8601_now();
        map_db(
            self.db.write(|tx| {
                students::graduate_students(tx, teacher_id, class_id, semester_id, &now)
            }),
        )
    }

    pub fn list_lessons(&self, teacher_id: &str, request: &LessonListRequest) -> Result<Vec<LessonDto>> {
        map_db(self.db.read(|connection| {
            lessons::list_lessons(connection, teacher_id, request)
        }))
    }

    pub fn create_lesson(&self, teacher_id: &str, request: &LessonCreateRequest) -> Result<LessonDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| lessons::create_lesson(tx, teacher_id, request, &now)),
        )
    }

    pub fn save_lesson_version(
        &self,
        teacher_id: &str,
        request: &LessonSaveVersionRequest,
    ) -> Result<LessonVersionSavedDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let (version_id, version_no) =
                lessons::save_lesson_version(tx, teacher_id, request, &now)?;
            Ok(LessonVersionSavedDto {
                version_id,
                version_no,
            })
        }))
    }

    pub fn list_lesson_versions(
        &self,
        teacher_id: &str,
        lesson_id: &str,
    ) -> Result<Vec<LessonVersionDto>> {
        map_db(self.db.read(|connection| {
            lessons::list_lesson_versions(connection, teacher_id, lesson_id)
        }))
    }

    pub fn get_lesson_version(
        &self,
        teacher_id: &str,
        lesson_id: &str,
        version_id: &str,
    ) -> Result<LessonVersionDto> {
        map_db(self.db.read(|connection| {
            lessons::get_lesson_version(connection, teacher_id, lesson_id, version_id)
        }))
    }

    pub fn set_current_lesson_version(
        &self,
        teacher_id: &str,
        lesson_id: &str,
        version_id: &str,
    ) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            lessons::set_current_version(tx, teacher_id, lesson_id, version_id, &now)
        }))
    }

    pub fn list_lesson_templates(&self) -> Result<Vec<LessonTemplateDto>> {
        let now = iso8601_now();
        map_db(self.db.read(|connection| {
            lessons::ensure_builtin_templates(connection, &now)?;
            lessons::list_templates(connection)
        }))
    }

    pub fn list_recent_audit(&self, limit: i64) -> Result<Vec<AuditLogDto>> {
        map_db(
            self.db
                .read(|connection| lessons::list_recent_audit(connection, limit)),
        )
    }

    // ---- 行政事务 / 公开课 / 成长记录（workspace 模块）----

    pub fn list_admin_types(&self) -> Result<Vec<AdminTaskTypeDto>> {
        let now = iso8601_now();
        map_db(self.db.read(|connection| {
            workspace::ensure_builtin_admin_types(connection, &now)?;
            workspace::list_admin_types(connection)
        }))
    }

    pub fn list_admin_tasks(
        &self,
        teacher_id: &str,
        request: &AdminTaskListRequest,
    ) -> Result<Vec<AdminTaskDto>> {
        map_db(self.db.read(|connection| {
            workspace::list_admin_tasks(connection, teacher_id, request)
        }))
    }

    pub fn upsert_admin_task(
        &self,
        teacher_id: &str,
        request: &AdminTaskUpsertRequest,
    ) -> Result<AdminTaskDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workspace::upsert_admin_task(tx, teacher_id, request, &now)),
        )
    }

    pub fn archive_admin_tasks(&self, teacher_id: &str, ids: &[String]) -> Result<usize> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workspace::archive_admin_tasks(tx, teacher_id, ids, &now)),
        )
    }

    pub fn restore_admin_task(&self, teacher_id: &str, id: &str) -> Result<usize> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workspace::restore_admin_task(tx, teacher_id, id, &now)),
        )
    }

    pub fn list_open_lessons(
        &self,
        teacher_id: &str,
        request: &OpenLessonListRequest,
    ) -> Result<Vec<OpenLessonDto>> {
        map_db(self.db.read(|connection| {
            workspace::list_open_lessons(connection, teacher_id, request)
        }))
    }

    pub fn upsert_open_lesson(
        &self,
        teacher_id: &str,
        request: &OpenLessonUpsertRequest,
    ) -> Result<OpenLessonDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workspace::upsert_open_lesson(tx, teacher_id, request, &now)),
        )
    }

    pub fn update_open_lesson_status(
        &self,
        teacher_id: &str,
        id: &str,
        status: &str,
    ) -> Result<OpenLessonDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workspace::update_open_lesson_status(tx, teacher_id, id, status, &now)
        }))
    }

    pub fn list_materials(&self, open_lesson_id: &str) -> Result<Vec<OpenLessonMaterialDto>> {
        map_db(
            self.db
                .read(|connection| workspace::list_materials(connection, open_lesson_id)),
        )
    }

    pub fn add_material(
        &self,
        open_lesson_id: &str,
        request: &OpenLessonMaterialUpsertRequest,
    ) -> Result<OpenLessonMaterialDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workspace::upsert_material(tx, open_lesson_id, request, &now)
        }))
    }

    pub fn list_observations(
        &self,
        open_lesson_id: &str,
    ) -> Result<Vec<OpenLessonObservationDto>> {
        map_db(self.db.read(|connection| {
            workspace::list_observations(connection, open_lesson_id)
        }))
    }

    pub fn add_observation(
        &self,
        open_lesson_id: &str,
        request: &ObservationUpsertRequest,
    ) -> Result<OpenLessonObservationDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workspace::add_observation(tx, open_lesson_id, request, &now)
        }))
    }

    pub fn list_reflections(
        &self,
        open_lesson_id: &str,
    ) -> Result<Vec<OpenLessonReflectionDto>> {
        map_db(self.db.read(|connection| {
            workspace::list_reflections(connection, open_lesson_id)
        }))
    }

    pub fn save_reflection(
        &self,
        open_lesson_id: &str,
        request: &ReflectionUpsertRequest,
    ) -> Result<OpenLessonReflectionDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workspace::save_reflection(tx, open_lesson_id, request, &now)
        }))
    }

    pub fn list_growth_log(&self, teacher_id: &str, limit: i64) -> Result<Vec<GrowthLogDto>> {
        map_db(
            self.db
                .read(|connection| workspace::list_growth_log(connection, teacher_id, limit)),
        )
    }

    pub fn add_growth_log(
        &self,
        teacher_id: &str,
        kind: &str,
        title: &str,
        detail: &serde_json::Value,
    ) -> Result<GrowthLogDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workspace::add_growth_log(tx, teacher_id, kind, title, detail, &now)
        }))
    }

    // ---- 今日工作台 / 课程表 / 课程工作流 ----

    pub fn list_occurrences(
        &self,
        teacher_id: &str,
        request: &ScheduleOccurrenceListRequest,
    ) -> Result<Vec<ScheduleOccurrenceDto>> {
        map_db(self.db.read(|connection| {
            workbench::list_occurrences(connection, teacher_id, request)
        }))
    }

    pub fn upsert_occurrence(
        &self,
        teacher_id: &str,
        request: &ScheduleUpsertRequest,
    ) -> Result<ScheduleOccurrenceDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::upsert_occurrence(tx, teacher_id, request, &now)),
        )
    }

    pub fn apply_adjustment(
        &self,
        teacher_id: &str,
        request: &ScheduleAdjustmentRequest,
    ) -> Result<ScheduleAdjustmentDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::apply_adjustment(tx, teacher_id, request, &now)),
        )
    }

    pub fn list_quick_notes(
        &self,
        teacher_id: &str,
        request: &QuickNoteListRequest,
    ) -> Result<Vec<QuickNoteDto>> {
        map_db(self.db.read(|connection| {
            workbench::list_quick_notes(connection, teacher_id, request)
        }))
    }

    pub fn upsert_quick_note(
        &self,
        teacher_id: &str,
        request: &QuickNoteUpsertRequest,
    ) -> Result<QuickNoteDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::upsert_quick_note(tx, teacher_id, request, &now)),
        )
    }

    pub fn categorize_quick_note(
        &self,
        teacher_id: &str,
        id: &str,
        category: &str,
        lesson_id: Option<&str>,
        task_id: Option<&str>,
    ) -> Result<QuickNoteDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            workbench::categorize_quick_note(tx, teacher_id, id, category, lesson_id, task_id, &now)
        }))
    }

    pub fn list_workflows(&self, occurrence_id: &str) -> Result<Vec<WorkflowDto>> {
        map_db(
            self.db
                .read(|connection| workbench::list_workflows(connection, occurrence_id)),
        )
    }

    pub fn previous_workflow(&self, occurrence_id: &str) -> Result<Option<WorkflowDto>> {
        map_db(
            self.db
                .read(|connection| workbench::previous_workflow(connection, occurrence_id)),
        )
    }

    pub fn save_workflow(
        &self,
        teacher_id: &str,
        request: &WorkflowUpsertRequest,
    ) -> Result<WorkflowDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::save_workflow(tx, teacher_id, request, &now)),
        )
    }

    pub fn today_overview(&self, teacher_id: &str, today: &str) -> Result<workbench::TodayOverview> {
        map_db(
            self.db
                .read(|connection| workbench::today_overview(connection, teacher_id, today)),
        )
    }

    // ---- 第二阶段：固定课程 / 删除 / 调整历史 / 同教案授课记录 ----

    pub fn create_schedule_series(
        &self,
        teacher_id: &str,
        request: &ScheduleSeriesCreateRequest,
    ) -> Result<ScheduleBulkResultDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::create_series(tx, teacher_id, request, &now)),
        )
    }

    pub fn update_schedule_series(
        &self,
        teacher_id: &str,
        request: &ScheduleSeriesUpdateRequest,
    ) -> Result<ScheduleBulkResultDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::update_series(tx, teacher_id, request, &now)),
        )
    }

    pub fn delete_occurrence(&self, teacher_id: &str, id: &str, force: bool) -> Result<usize> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| workbench::delete_occurrence(tx, teacher_id, id, &now, force)),
        )
    }

    pub fn list_schedule_adjustments(
        &self,
        request: &ScheduleAdjustmentListRequest,
    ) -> Result<Vec<ScheduleAdjustmentHistoryDto>> {
        map_db(
            self.db
                .read(|connection| workbench::list_adjustments(connection, request)),
        )
    }

    pub fn lesson_workflow_history(
        &self,
        lesson_id: &str,
        limit: i64,
    ) -> Result<Vec<WorkflowHistoryDto>> {
        map_db(self.db.read(|connection| {
            workbench::lesson_workflow_history(connection, lesson_id, limit)
        }))
    }

    // ---- 教材 / 章节树（课时 = 叶子章节）----

    pub fn list_textbooks(&self, request: &TextbookListRequest) -> Result<Vec<TextbookDto>> {
        map_db(self.db.read(|connection| textbook::list_textbooks(connection, request)))
    }

    pub fn upsert_textbook(&self, request: &TextbookUpsertRequest) -> Result<TextbookDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| textbook::upsert_textbook(tx, request, &now)),
        )
    }

    pub fn set_textbook_archived(
        &self,
        request: &TextbookArchiveRequest,
    ) -> Result<TextbookDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| textbook::set_textbook_archived(tx, request, &now)),
        )
    }

    pub fn chapter_tree(&self, request: &ChapterTreeRequest) -> Result<Vec<ChapterNodeDto>> {
        map_db(self.db.read(|connection| textbook::chapter_tree(connection, request)))
    }

    pub fn upsert_chapter(&self, request: &ChapterUpsertRequest) -> Result<ChapterNodeDto> {
        let now = iso8601_now();
        map_db(
            self.db
                .write(|tx| textbook::upsert_chapter(tx, request, &now)),
        )
    }

    pub fn delete_chapter(&self, id: &str, force: bool) -> Result<usize> {
        map_db(self.db.write(|tx| textbook::delete_chapter(tx, id, force)))
    }

    pub fn delete_textbook(&self, id: &str, force: bool) -> Result<usize> {
        map_db(self.db.write(|tx| textbook::delete_textbook(tx, id, force)))
    }

    pub fn delete_lesson(&self, teacher_id: &str, id: &str, force: bool) -> Result<usize> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| lessons::delete_lesson(tx, teacher_id, id, &now, force)))
    }
}

impl Repository for LocalRepository {
    fn attachment_by_id(&self, id: &str) -> Result<AttachmentRecord> {
        map_db(self.db.read(|connection| {
            Ok(connection.query_row(
                "SELECT id,sha256,file_name,mime,size_bytes,created_at
                   FROM attachments WHERE id=?1 AND deleted_at IS NULL",
                params![id],
                map_attachment,
            )?)
        }))
    }

    fn put_attachment(&self, attachment: &NewAttachment) -> Result<(AttachmentRecord, bool)> {
        map_db(self.db.write(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id,sha256,file_name,mime,size_bytes,created_at
                       FROM attachments WHERE sha256=?1 AND deleted_at IS NULL",
                    params![attachment.sha256],
                    map_attachment,
                )
                .optional()?;
            if let Some(existing) = existing {
                return Ok((existing, true));
            }
            tx.execute(
                "INSERT INTO attachments
                   (id,sha256,file_name,mime,size_bytes,enc,created_at,deleted_at)
                 VALUES (?1,?2,?3,?4,?5,'aes-gcm',?6,NULL)",
                params![
                    attachment.id,
                    attachment.sha256,
                    attachment.file_name,
                    attachment.mime,
                    attachment.size_bytes as i64,
                    attachment.created_at
                ],
            )?;
            Ok((new_attachment_record(attachment), false))
        }))
    }

    fn attachments_for_backup(&self) -> Result<Vec<AttachmentRecord>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,sha256,file_name,mime,size_bytes,created_at
                   FROM attachments WHERE deleted_at IS NULL ORDER BY created_at,id",
            )?;
            let rows = statement.query_map([], map_attachment)?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    fn link_attachment(
        &self,
        attachment_id: &str,
        link_type: &str,
        link_id: &str,
    ) -> Result<String> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM attachments WHERE id=?1 AND deleted_at IS NULL)",
                params![attachment_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(DbError::NotFound("附件不存在或已删除".into()));
            }
            let id = random_id("att-link");
            tx.execute(
                "INSERT INTO attachment_links (id,attachment_id,link_type,link_id,created_at)
                 VALUES (?1,?2,?3,?4,?5)",
                params![id, attachment_id, link_type, link_id, now],
            )?;
            Ok(id)
        }))
    }

    fn unlink_attachment(&self, link_id: &str) -> Result<usize> {
        map_db(self.db.write(|tx| {
            let changed = tx.execute(
                "DELETE FROM attachment_links WHERE id=?1",
                params![link_id],
            )?;
            Ok(changed)
        }))
    }

    fn attachments_linked_to(
        &self,
        link_type: &str,
        link_id: &str,
    ) -> Result<Vec<AttachmentRecord>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT a.id,a.sha256,a.file_name,a.mime,a.size_bytes,a.created_at
                   FROM attachment_links l
                   JOIN attachments a ON a.id=l.attachment_id
                  WHERE l.link_type=?1 AND l.link_id=?2 AND a.deleted_at IS NULL
                  ORDER BY l.created_at,l.id",
            )?;
            let rows = statement.query_map(params![link_type, link_id], map_attachment)?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    fn attachment_links(&self) -> Result<Vec<AttachmentLinkRow>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT a.id,a.sha256,a.file_name,a.mime,a.size_bytes,a.created_at,
                        COALESCE(l.id,''),COALESCE(l.link_type,''),COALESCE(l.link_id,''),
                        CASE l.link_type
                          WHEN 'lesson' THEN (SELECT title FROM lessons t WHERE t.id=l.link_id)
                          WHEN 'open_lesson' THEN (SELECT title FROM open_lessons t WHERE t.id=l.link_id)
                          WHEN 'admin_task' THEN (SELECT title FROM admin_tasks t WHERE t.id=l.link_id)
                          WHEN 'student' THEN (SELECT name FROM students t WHERE t.id=l.link_id)
                          ELSE NULL END
                   FROM attachments a
                   LEFT JOIN attachment_links l ON l.attachment_id=a.id
                  WHERE a.deleted_at IS NULL
                  ORDER BY a.created_at DESC, a.id, l.created_at, l.id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(AttachmentLinkRow {
                    attachment: map_attachment(row)?,
                    link_id: row.get(6)?,
                    link_type: row.get(7)?,
                    target_id: row.get(8)?,
                    target_label: row.get(9)?,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }))
    }

    fn record_backup(&self, backup: &NewBackupRecord) -> Result<()> {
        map_db(self.db.write(|tx| {
            tx.execute(
                "INSERT INTO backups
                   (id,kind,target_kind,path,size_bytes,sha256,schema_version,enc,kdf,
                    kdf_params_json,wrapped_dek,includes_media,consistency,verified_at,created_at,note,deleted_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL,NULL,?10,?11,?12,?13,?14,NULL)",
                params![
                    backup.id,
                    kind_name(backup.kind),
                    backup.target_kind,
                    backup.path,
                    backup.size_bytes as i64,
                    backup.sha256,
                    backup.schema_version,
                    backup.encryption,
                    (backup.encryption == "passphrase").then_some("argon2id"),
                    backup.includes_media as i64,
                    backup.consistency,
                    backup.verified_at,
                    backup.created_at,
                    backup.note
                ],
            )?;
            Ok(())
        }))
    }

    fn list_backups(&self) -> Result<Vec<BackupDto>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,kind,target_kind,path,size_bytes,sha256,enc,consistency,verified_at,created_at,note
                   FROM backups WHERE deleted_at IS NULL ORDER BY created_at DESC, id",
            )?;
            let rows = statement.query_map([], |row| {
                let kind: String = row.get(1)?;
                Ok((
                    row.get::<_, String>(0)?,
                    kind,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)? as u64,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, Option<String>>(10)?,
                ))
            })?;
            let mut result = Vec::new();
            for tuple in rows {
                let (
                    backup_id,
                    kind,
                    _target_kind,
                    path,
                    size_bytes,
                    sha256,
                    encryption,
                    consistency,
                    verified_at,
                    created_at,
                    _note,
                ) = tuple?;
                let Some(kind) = parse_kind(&kind) else {
                    continue;
                };
                let verified = verified_at.is_some();
                result.push(BackupDto {
                    backup_id,
                    path,
                    kind,
                    verified,
                    size_bytes,
                    sha256,
                    created_at,
                    consistency,
                    missing: Vec::new(),
                    encryption,
                });
            }
            Ok(result)
        }))
    }

    fn inspect_live_database(&self) -> Result<DatabaseInspection> {
        let key = self.db_key();
        let path = self.db.path().to_path_buf();
        let connection = open_connection(&path, &key).map_err(map_db_error)?;
        map_db(inspect_connection(&connection))
    }

    fn snapshot_database(&self, target: &Path, new_key: Option<&Key>) -> Result<()> {
        map_db(self.db.read(|connection| {
            export_database(connection, target, new_key.unwrap_or(&self.db_key()))
        }))
    }

    fn inspect_database(&self, path: &Path, key: &Key) -> Result<DatabaseInspection> {
        let connection = open_connection(path, key).map_err(map_db_error)?;
        map_db(inspect_connection(&connection))
    }

    fn rekey_database(&self, path: &Path, current_key: &Key, new_key: &Key) -> Result<()> {
        let connection = open_connection(path, current_key).map_err(map_db_error)?;
        map_db(
            connection
                .pragma_update(None, "rekey", raw_key_sql(new_key))
                .map_err(DbError::from),
        )?;
        drop(connection);
        let reopened = open_connection(path, new_key).map_err(map_db_error)?;
        map_db(validate_database(&reopened))
    }

    fn close_for_restore(&self) -> Result<()> {
        map_db(self.db.close_for_restore())
    }

    fn reopen_after_restore(&self) -> Result<()> {
        map_db(self.db.reopen_after_restore())
    }
}

impl LocalRepository {
    fn db_key(&self) -> Key {
        self.db.key()
    }

    /// AI 适配层等受限服务使用：只读连接，不得绕过 Repository 写业务数据。
    pub(crate) fn with_read<T>(
        &self,
        f: impl FnOnce(&Connection) -> DbResult<T>,
    ) -> DbResult<T> {
        self.db.read(f)
    }

    /// AI 适配层等受限服务使用：写事务（ai_providers / ai_requests 专用）。
    pub(crate) fn with_write<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> DbResult<T>,
    ) -> DbResult<T> {
        self.db.write(f)
    }

    // ------------------------------------------------------------ 个人中心 / 多教师档案

    pub fn profiles(&self) -> Result<Vec<profile::TeacherProfile>> {
        map_db(self.db.read(profile::list))
    }

    pub fn profile_by_id(&self, id: &str) -> Result<profile::TeacherProfile> {
        map_db(self.db.read(|connection| profile::get(connection, id)))
    }

    /// 当前教师的完整档案（含 password_hash，仅供密码校验，不得序列化给前端）。
    pub fn self_teacher_profile(&self) -> Result<Option<profile::TeacherProfile>> {
        let Some(id) = self.self_teacher_id()? else {
            return Ok(None);
        };
        map_db(self.db.read(|connection| {
            match profile::get(connection, &id) {
                Ok(row) => Ok(Some(row)),
                Err(DbError::NotFound(_)) => Ok(None),
                Err(error) => Err(error),
            }
        }))
    }

    pub fn create_teacher_row(&self, name: &str, subject: Option<&str>) -> Result<String> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let id = random_id("teacher");
            teachers::insert(
                tx,
                teachers::NewTeacher {
                    id: &id,
                    staff_no: None,
                    name,
                    title: None,
                    primary_subject_id: subject,
                    note: None,
                    now: &now,
                },
            )?;
            Ok(id)
        }))
    }

    pub fn update_teacher_row(&self, id: &str, patch: &profile::ProfilePatch<'_>) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| profile::update_profile(tx, id, patch, &now)))
    }

    pub fn set_current_teacher(&self, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| profile::set_current_id(tx, id, &now)))
    }

    pub fn clear_current_teacher(&self) -> Result<()> {
        map_db(self.db.write(|tx| {
            tx.execute("DELETE FROM app_meta WHERE key='self_teacher_id'", [])?;
            Ok(())
        }))
    }

    pub fn set_teacher_password(&self, id: &str, hash: Option<&str>, algo: Option<&str>) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| profile::set_password(tx, id, hash, algo, &now)))
    }

    pub fn set_teacher_startup_lock(&self, id: &str, enabled: bool) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| profile::set_startup_lock(tx, id, enabled, &now)))
    }

    pub fn soft_delete_teacher(&self, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| profile::soft_delete(tx, id, &now)))
    }

    pub fn purge_teacher(&self, id: &str) -> Result<()> {
        map_db(self.db.write(|tx| profile::purge(tx, id)))
    }

    pub fn teacher_scope_counts(&self, id: &str) -> Result<profile::TeacherScopeCounts> {
        map_db(self.db.read(|connection| profile::scope_counts(connection, id)))
    }

    pub fn subject_name(&self, id: &str) -> Result<Option<String>> {
        map_db(self.db.read(|connection| {
            Ok(connection
                .query_row("SELECT name FROM subjects WHERE id=?1", params![id], |row| row.get(0))
                .optional()?)
        }))
    }

    /// 任教班级派生：任教关系 + 班主任角色，去重；这是「任教班级」的唯一事实来源。
    pub fn teaching_class_names(&self, teacher_id: &str) -> Result<Vec<String>> {
        map_db(self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT DISTINCT c.name FROM classes c
                  WHERE c.deleted_at IS NULL AND (
                    EXISTS (SELECT 1 FROM teaching_assignments a
                             WHERE a.class_id=c.id AND a.teacher_id=?1 AND a.voided_at IS NULL)
                 OR EXISTS (SELECT 1 FROM class_management_roles r
                             WHERE r.class_id=c.id AND r.teacher_id=?1 AND r.voided_at IS NULL))
                  ORDER BY c.name",
            )?;
            let rows = statement.query_map(params![teacher_id], |row| row.get::<_, String>(0))?;
            let names = rows.collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(names)
        }))
    }

    pub fn ai_provider_ids_of(&self, teacher_id: &str) -> Result<Vec<String>> {
        map_db(self.db.read(|connection| {
            let mut statement =
                connection.prepare("SELECT id FROM ai_providers WHERE owner_teacher_id=?1")?;
            let rows = statement.query_map(params![teacher_id], |row| row.get::<_, String>(0))?;
            let ids = rows.collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(ids)
        }))
    }
}

fn teacher_dto(tx: &Transaction<'_>, id: &str) -> DbResult<TeacherDto> {
    let teacher = profile::get(tx, id)?;
    Ok(TeacherDto {
        id: teacher.id,
        name: teacher.name,
        title: teacher.title,
        primary_subject_id: teacher.primary_subject_id,
        updated_at: teacher.updated_at,
        startup_lock: teacher.startup_lock,
    })
}

fn class_by_id(connection: &Connection, id: &str) -> DbResult<ClassDto> {
    let mut class = connection.query_row(
        "SELECT c.id,c.academic_year_id,c.name,c.grade,c.class_no,c.status,c.updated_at,
                (SELECT count(*) FROM student_class_history h
                  WHERE h.class_id=c.id AND h.left_on IS NULL),
                (SELECT t.name FROM class_management_roles r
                  JOIN teachers t ON t.id=r.teacher_id
                  WHERE r.class_id=c.id AND r.role='homeroom'
                    AND r.status<>'ended' AND r.voided_at IS NULL
                  ORDER BY r.start_date DESC LIMIT 1)
           FROM classes c WHERE c.id=?1 AND c.deleted_at IS NULL",
        params![id],
        |row| {
            Ok(ClassDto {
                id: row.get(0)?,
                academic_year_id: row.get(1)?,
                name: row.get(2)?,
                grade: row.get(3)?,
                class_no: row.get(4)?,
                status: row.get(5)?,
                updated_at: row.get(6)?,
                student_count: row.get(7)?,
                head_teacher_name: row.get(8)?,
                subject_teachers: Vec::new(),
            })
        },
    )?;
    class.subject_teachers = subject_teachers(connection, id)?;
    Ok(class)
}

fn subject_teachers(connection: &Connection, class_id: &str) -> DbResult<Vec<SubjectTeacherDto>> {
    let mut statement = connection.prepare(
        "SELECT ta.subject_id,s.name,t.name
           FROM teaching_assignments ta
           JOIN subjects s ON s.id=ta.subject_id
           JOIN teachers t ON t.id=ta.teacher_id
          WHERE ta.class_id=?1 AND ta.status<>'ended' AND ta.voided_at IS NULL
          ORDER BY s.name,t.name,ta.id",
    )?;
    let rows = statement.query_map(params![class_id], |row| {
        Ok(SubjectTeacherDto {
            subject_id: row.get(0)?,
            subject_name: row.get(1)?,
            teacher_name: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn initialize_academic_calendar(tx: &rusqlite::Transaction<'_>, now: &str) -> DbResult<()> {
    let year: i32 = now[0..4]
        .parse()
        .map_err(|_| DbError::Integrity("无法从系统时间解析学年".into()))?;
    let month: u32 = now[5..7]
        .parse()
        .map_err(|_| DbError::Integrity("无法从系统时间解析学年".into()))?;
    let start_year = if month >= 8 { year } else { year - 1 };
    let year_id = format!("year-{start_year}");
    let year_name = format!("{start_year}-{}", start_year + 1);
    let year_start = format!("{start_year}-09-01");
    let year_end = format!("{}-07-10", start_year + 1);
    tx.execute(
        "INSERT INTO academic_years
           (id,name,start_date,end_date,is_current,created_at,updated_at)
         VALUES (?1,?2,?3,?4,1,?5,?5)",
        params![year_id, year_name, year_start, year_end, now],
    )?;
    let current_seq = if month >= 8 || month == 1 { 1 } else { 2 };
    for (seq, name, start_date, end_date) in [
        (
            1,
            "第一学期",
            format!("{start_year}-09-01"),
            format!("{}-01-20", start_year + 1),
        ),
        (
            2,
            "第二学期",
            format!("{}-02-20", start_year + 1),
            format!("{}-07-10", start_year + 1),
        ),
    ] {
        tx.execute(
            "INSERT INTO semesters
               (id,academic_year_id,name,seq,start_date,end_date,is_current,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
            params![
                format!("semester-{start_year}-{seq}"),
                year_id,
                name,
                seq,
                start_date,
                end_date,
                (seq == current_seq) as i64,
                now
            ],
        )?;
    }
    Ok(())
}

fn inspect_connection(connection: &Connection) -> DbResult<DatabaseInspection> {
    validate_database(connection)?;
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    let foreign_key_violations: i64 =
        connection.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })?;
    let scope_orphans: i64 =
        connection.query_row("SELECT count(*) FROM v_scope_orphans", [], |row| row.get(0))?;
    Ok(DatabaseInspection {
        schema_version: schema_version(connection)?,
        integrity,
        foreign_key_violations: foreign_key_violations as usize,
        scope_orphans: scope_orphans as usize,
        counts: DatabaseCounts {
            teachers: count(
                connection,
                "SELECT count(*) FROM teachers WHERE deleted_at IS NULL",
            )?,
            classes: count(
                connection,
                "SELECT count(*) FROM classes WHERE deleted_at IS NULL",
            )?,
            students: count(connection, "SELECT count(*) FROM students")?,
            lessons: count(connection, "SELECT count(*) FROM lessons")?,
            attachments: count(
                connection,
                "SELECT count(*) FROM attachments WHERE deleted_at IS NULL",
            )?,
        },
    })
}

fn count(connection: &Connection, sql: &str) -> DbResult<u64> {
    Ok(connection.query_row(sql, [], |row| row.get::<_, i64>(0))? as u64)
}

fn map_attachment(row: &Row<'_>) -> rusqlite::Result<AttachmentRecord> {
    Ok(AttachmentRecord {
        id: row.get(0)?,
        sha256: row.get(1)?,
        file_name: row.get(2)?,
        mime: row.get(3)?,
        size_bytes: row.get::<_, i64>(4)? as u64,
        created_at: row.get(5)?,
    })
}

fn new_attachment_record(attachment: &NewAttachment) -> AttachmentRecord {
    AttachmentRecord {
        id: attachment.id.clone(),
        sha256: attachment.sha256.clone(),
        file_name: attachment.file_name.clone(),
        mime: attachment.mime.clone(),
        size_bytes: attachment.size_bytes,
        created_at: attachment.created_at.clone(),
    }
}

fn kind_name(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Auto => "auto",
        BackupKind::Manual => "manual",
        BackupKind::External => "external",
        BackupKind::PreRestore => "pre_restore",
    }
}

fn parse_kind(kind: &str) -> Option<BackupKind> {
    match kind {
        "auto" => Some(BackupKind::Auto),
        "manual" => Some(BackupKind::Manual),
        "external" => Some(BackupKind::External),
        "pre_restore" => Some(BackupKind::PreRestore),
        _ => None,
    }
}

fn raw_key_sql(key: &Key) -> String {
    format!("x'{}'", hex::encode(key))
}

fn map_db<T>(result: DbResult<T>) -> Result<T> {
    result.map_err(map_db_error)
}

fn map_db_error(error: DbError) -> CoreError {
    if let DbError::Risk(risk) = &error {
        return CoreError::conflict(risk.message.clone()).with_risk(RiskNotice {
            summary: risk.message.clone(),
            impact: risk.impact.clone(),
            reversible: risk.reversible,
            advice: risk.advice.clone(),
        });
    }
    let code = match error {
        DbError::Locked | DbError::Closed => ErrorCode::DbBusy,
        DbError::InvalidInput(_) => ErrorCode::Validation,
        DbError::Conflict(_) => ErrorCode::Conflict,
        DbError::ScopeDenied(_) => ErrorCode::ScopeDenied,
        DbError::NotFound(_) => ErrorCode::NotFound,
        DbError::FutureVersion { .. } | DbError::VersionMismatch(_) => ErrorCode::VersionGate,
        DbError::Integrity(_) => ErrorCode::DbCorrupt,
        DbError::Io(_) => ErrorCode::Io,
        DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows) => ErrorCode::NotFound,
        _ => ErrorCode::Internal,
    };
    CoreError::new(code, error.to_string())
}
