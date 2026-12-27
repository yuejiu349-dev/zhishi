use crate::crypto::Key;
use crate::db::{
    export_database, open_connection, schema_version, validate_database, Db, DbError, DbResult,
};
use crate::repositories::{
    ai, classes, lessons, library, relationships, schedule, students, teachers, workspace,
};
use crate::services::contracts::{
    AdminTaskDto, AdminTaskListRequest, AdminTaskTypeDto, AdminTaskUpsertRequest,
    AiProviderDto, AiProviderSaveRequest, AuditLogDto, BackupDto, BackupKind, ChapterDto, ChapterMoveRequest,
    ChapterUpsertRequest, ClassDto, ClassRoleCreateRequest, ClassRoleDto,
    ClassRoleUpdateRequest, DataGrantDto, GrowthLogDto, IdRequest, ImportChapterRow,
    LessonCreateRequest, LessonDto, LessonListRequest, LessonSaveVersionRequest,
    LessonTemplateDto, LessonVersionDto, LessonVersionSavedDto, MaterialCreateRequest,
    MaterialDto, MaterialListRequest, ObservationUpsertRequest, OpenLessonDto,
    OpenLessonListRequest, OpenLessonMaterialDto, OpenLessonMaterialUpsertRequest,
    OpenLessonObservationDto, OpenLessonReflectionDto, OpenLessonUpsertRequest,
    QuickNoteCreateRequest, QuickNoteDto, QuickNoteListRequest, ReflectionUpsertRequest,
    ScheduleOverrideCreateRequest, ScheduleOverrideDto, ScheduleOverrideListRequest,
    ScheduleRuleDto, ScheduleRuleListRequest, ScheduleRuleUpsertRequest, SchoolDto,
    SemesterDto, SessionDto, SessionLeftoversDto, SessionLinkLessonRequest,
    SessionUpdatePrepRequest, SessionUpdateRecordRequest, StudentDto,
    StudentImportCommitRequest, StudentImportPreviewDto, StudentImportResultDto, StudentMoveDto,
    StudentUpdateRequest, SubjectDto, SubjectTeacherDto, TeacherDto, TextbookDto,
    TextbookUpsertRequest, TeachingAssignmentCreateRequest, TeachingAssignmentDto,
    TeachingAssignmentUpdateRequest, WorkTaskCreateRequest, WorkTaskDto, WorkTaskListRequest,
    WorkTaskSyncDto, WorkTaskUpdateRequest, WorkspaceDto, YearDto,
};
use crate::services::error::{CoreError, ErrorCode, Result};
use crate::services::repository::{
    AttachmentRecord, DatabaseCounts, DatabaseInspection, NewAttachment, NewBackupRecord,
    Repository,
};
use crate::services::{iso8601_now, random_id};
use rusqlite::{params, Connection, OptionalExtension, Row};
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
            self.db
                .read(|connection| match teachers::get(connection, &id) {
                    Ok(teacher) => Ok(Some(teacher_dto(teacher))),
                    Err(DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows)) => Ok(None),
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
            Ok(teacher_dto(teachers::get(tx, &id)?))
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
        if self.self_teacher_id()?.is_none() {
            return Err(CoreError::forbidden("请先完成教师建档，再创建班级"));
        }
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
                      WHERE academic_year_id=?1 AND name=?2 AND deleted_at IS NULL",
                    params![academic_year_id, name],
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
                    AND (?1 IS NULL OR c.academic_year_id=?1)
                    AND (?2=1 OR c.status<>'archived')
                  ORDER BY c.academic_year_id DESC,c.class_no,c.name,c.id",
            )?;
            let rows = statement.query_map(params![year_id, include_archived as i64], |row| {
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
            })?;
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

    // ---------- 本轮集中完善：课程表 / 实例 / 任务 / 随手记 ----------

    pub fn list_schedule_rules(
        &self,
        teacher_id: &str,
        request: &ScheduleRuleListRequest,
    ) -> Result<Vec<ScheduleRuleDto>> {
        map_db(self.db.read(|connection| {
            schedule::list_rules(connection, teacher_id, request.semester_id.as_deref())
        }))
    }

    pub fn upsert_schedule_rule(
        &self,
        teacher_id: &str,
        request: &ScheduleRuleUpsertRequest,
    ) -> Result<ScheduleRuleDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::upsert_rule(tx, teacher_id, request, &now)))
    }

    pub fn delete_schedule_rule(&self, teacher_id: &str, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::delete_rule(tx, teacher_id, id, &now)))
    }

    pub fn list_schedule_overrides(
        &self,
        teacher_id: &str,
        request: &ScheduleOverrideListRequest,
    ) -> Result<Vec<ScheduleOverrideDto>> {
        map_db(self.db.read(|connection| {
            schedule::list_overrides(
                connection,
                teacher_id,
                request.semester_id.as_deref(),
                request.from_date.as_deref(),
                request.to_date.as_deref(),
            )
        }))
    }

    pub fn create_schedule_override(
        &self,
        teacher_id: &str,
        request: &ScheduleOverrideCreateRequest,
    ) -> Result<ScheduleOverrideDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::create_override(tx, teacher_id, request, &now)))
    }

    pub fn delete_schedule_override(&self, teacher_id: &str, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::delete_override(tx, teacher_id, id, &now)))
    }

    pub fn list_sessions(
        &self,
        teacher_id: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<SessionDto>> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::ensure_sessions(tx, teacher_id, from, to, &now)))?;
        map_db(self.db.read(|connection| {
            schedule::list_sessions(connection, teacher_id, from, to)
        }))
    }

    pub fn get_session(&self, teacher_id: &str, id: &str) -> Result<SessionDto> {
        map_db(self.db.read(|connection| schedule::session_by_id(connection, teacher_id, id)))
    }

    pub fn link_session_lesson(
        &self,
        teacher_id: &str,
        request: &SessionLinkLessonRequest,
    ) -> Result<SessionDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::link_session_lesson(tx, teacher_id, request, &now)))
    }

    pub fn update_session_prep(
        &self,
        teacher_id: &str,
        request: &SessionUpdatePrepRequest,
    ) -> Result<SessionDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::update_session_prep(tx, teacher_id, request, &now)))
    }

    pub fn update_session_record(
        &self,
        teacher_id: &str,
        request: &SessionUpdateRecordRequest,
    ) -> Result<SessionDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::update_session_record(tx, teacher_id, request, &now)))
    }

    pub fn complete_session(&self, teacher_id: &str, id: &str) -> Result<SessionDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::complete_session(tx, teacher_id, id, &now)))
    }

    pub fn session_leftovers(&self, teacher_id: &str, id: &str) -> Result<SessionLeftoversDto> {
        map_db(self.db.read(|connection| {
            let session = schedule::session_by_id(connection, teacher_id, id)?;
            schedule::previous_leftovers(connection, teacher_id, &session)
        }))
    }

    pub fn list_session_materials(
        &self,
        teacher_id: &str,
        session_id: &str,
    ) -> Result<Vec<MaterialDto>> {
        map_db(self.db.read(|connection| {
            schedule::list_session_materials(connection, teacher_id, session_id)
        }))
    }

    pub fn link_session_material(
        &self,
        teacher_id: &str,
        session_id: &str,
        material_id: &str,
    ) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            schedule::link_session_material(tx, teacher_id, session_id, material_id, &now)
        }))
    }

    pub fn unlink_session_material(
        &self,
        teacher_id: &str,
        session_id: &str,
        material_id: &str,
    ) -> Result<()> {
        map_db(self.db.write(|tx| {
            schedule::unlink_session_material(tx, teacher_id, session_id, material_id)
        }))
    }

    pub fn list_materials(
        &self,
        teacher_id: &str,
        request: &MaterialListRequest,
    ) -> Result<Vec<MaterialDto>> {
        map_db(self.db.read(|connection| schedule::list_materials(connection, teacher_id, request)))
    }

    pub fn create_material(
        &self,
        teacher_id: &str,
        request: &MaterialCreateRequest,
    ) -> Result<MaterialDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::create_material(tx, teacher_id, request, &now)))
    }

    pub fn list_work_tasks(
        &self,
        teacher_id: &str,
        request: &WorkTaskListRequest,
    ) -> Result<Vec<WorkTaskDto>> {
        map_db(self.db.read(|connection| schedule::list_tasks(connection, teacher_id, request)))
    }

    pub fn create_work_task(
        &self,
        teacher_id: &str,
        request: &WorkTaskCreateRequest,
    ) -> Result<WorkTaskDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::create_task(tx, teacher_id, request, &now)))
    }

    pub fn update_work_task(
        &self,
        teacher_id: &str,
        request: &WorkTaskUpdateRequest,
    ) -> Result<WorkTaskDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::update_task(tx, teacher_id, request, &now)))
    }

    pub fn complete_work_task(&self, teacher_id: &str, id: &str) -> Result<WorkTaskDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::complete_task(tx, teacher_id, id, &now)))
    }

    pub fn postpone_work_task(
        &self,
        teacher_id: &str,
        id: &str,
        due_at: &str,
    ) -> Result<WorkTaskDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::postpone_task(tx, teacher_id, id, due_at, &now)))
    }

    pub fn sync_prep_tasks(
        &self,
        teacher_id: &str,
        from: &str,
        to: &str,
    ) -> Result<WorkTaskSyncDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let (created, removed) = schedule::sync_prep_tasks(tx, teacher_id, from, to, &now)?;
            Ok(WorkTaskSyncDto { created, removed })
        }))
    }

    pub fn list_quick_notes(
        &self,
        teacher_id: &str,
        request: &QuickNoteListRequest,
    ) -> Result<Vec<QuickNoteDto>> {
        let include_filed = request.include_filed.unwrap_or(false);
        let limit = request.limit.unwrap_or(50).clamp(1, 200);
        map_db(self.db.read(|connection| {
            schedule::list_notes(connection, teacher_id, include_filed, limit)
        }))
    }

    pub fn create_quick_note(
        &self,
        teacher_id: &str,
        request: &QuickNoteCreateRequest,
    ) -> Result<QuickNoteDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::create_note(tx, teacher_id, request, &now)))
    }

    pub fn delete_quick_note(&self, teacher_id: &str, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| schedule::delete_note(tx, teacher_id, id, &now)))
    }

    /// 随手记归档：转工作任务或成长日志，单事务完成并回写 filed 留痕。
    pub fn file_quick_note(
        &self,
        teacher_id: &str,
        note_id: &str,
        target: &str,
        category: Option<&str>,
    ) -> Result<QuickNoteDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            let note = schedule::note_by_id(tx, teacher_id, note_id)?;
            if note.filed_kind.is_some() {
                return Err(DbError::Conflict("该随手记录已经归档过".into()));
            }
            let title: String = note.content.chars().take(40).collect();
            let filed_ref_id = match target {
                "work_task" => {
                    let task = schedule::create_task(
                        tx,
                        teacher_id,
                        &WorkTaskCreateRequest {
                            category: category.unwrap_or("teaching").to_string(),
                            title,
                            detail: Some(note.content.clone()),
                            source: Some("manual".to_string()),
                            source_ref_id: Some(note.id.clone()),
                            session_id: None,
                            class_id: None,
                            priority: None,
                            due_at: None,
                        },
                        &now,
                    )?;
                    task.id
                }
                "growth_log" => {
                    let entry = workspace::add_growth_log(
                        tx,
                        teacher_id,
                        "note",
                        &title,
                        &serde_json::json!({"text": note.content, "fromQuickNote": note.id}),
                        &now,
                    )?;
                    entry.id
                }
                other => {
                    return Err(DbError::InvalidInput(format!(
                        "随手记归档目标不合法：{other}（只允许 work_task / growth_log）"
                    )))
                }
            };
            schedule::mark_note_filed(tx, teacher_id, note_id, target, &filed_ref_id, &now)
        }))
    }

    // ---------- 本轮集中完善：教材 / 章节 ----------

    pub fn list_textbooks(&self, subject_id: Option<&str>) -> Result<Vec<TextbookDto>> {
        map_db(self.db.read(|connection| library::list_textbooks(connection, subject_id)))
    }

    pub fn upsert_textbook(&self, request: &TextbookUpsertRequest) -> Result<TextbookDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| library::upsert_textbook(tx, request, &now)))
    }

    pub fn delete_textbook(&self, request: &IdRequest) -> Result<()> {
        map_db(self.db.write(|tx| library::delete_textbook(tx, &request.id)))
    }

    pub fn list_chapters(&self, textbook_id: &str) -> Result<Vec<ChapterDto>> {
        map_db(self.db.read(|connection| library::list_chapters(connection, textbook_id)))
    }

    pub fn upsert_chapter(&self, request: &ChapterUpsertRequest) -> Result<ChapterDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| library::upsert_chapter(tx, request, &now)))
    }

    pub fn delete_chapter(&self, textbook_id: &str, id: &str) -> Result<()> {
        map_db(self.db.write(|tx| library::delete_chapter(tx, textbook_id, id)))
    }

    pub fn move_chapter(&self, request: &ChapterMoveRequest) -> Result<ChapterDto> {
        map_db(self.db.write(|tx| {
            library::move_chapter(tx, &request.textbook_id, &request.id, &request.direction)
        }))
    }

    pub fn import_chapters(
        &self,
        textbook_id: &str,
        rows: &[ImportChapterRow],
    ) -> Result<usize> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| library::import_chapters(tx, textbook_id, rows, &now)))
    }

    // ---------- 本轮集中完善：AI 数据层 ----------

    pub fn list_ai_providers(&self) -> Result<Vec<(AiProviderDto, Option<String>)>> {
        map_db(self.db.read(|connection| ai::list_providers(connection)))
    }

    pub fn get_ai_provider(&self, id: &str) -> Result<(AiProviderDto, Option<String>)> {
        map_db(self.db.read(|connection| ai::provider_by_id(connection, id)))
    }

    pub fn default_ai_provider(&self) -> Result<(AiProviderDto, Option<String>)> {
        map_db(self.db.read(|connection| ai::default_provider(connection)))
    }

    pub fn get_data_grant(&self, teacher_id: &str, id: &str) -> Result<DataGrantDto> {
        map_db(self.db.read(|connection| ai::grant_by_id(connection, teacher_id, id)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_ai_provider(
        &self,
        id: &str,
        request: &AiProviderSaveRequest,
        kind: &str,
        key_ref: Option<&str>,
        set_key_ref: bool,
    ) -> Result<(AiProviderDto, Option<String>)> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            ai::save_provider(tx, id, request, kind, key_ref, set_key_ref, &now)
        }))
    }

    pub fn delete_ai_provider(&self, id: &str) -> Result<()> {
        map_db(self.db.write(|tx| ai::delete_provider(tx, id)))
    }

    pub fn update_ai_provider_test_result(&self, id: &str, ok: bool) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| ai::update_provider_test_result(tx, id, ok, &now)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_data_grant(
        &self,
        teacher_id: &str,
        purpose: &str,
        level: &str,
        scope_json: &str,
        payload_hash: Option<&str>,
        include_names: bool,
        expires_at: &str,
    ) -> Result<DataGrantDto> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| {
            ai::create_grant(
                tx, teacher_id, purpose, level, scope_json, payload_hash, include_names,
                expires_at, &now,
            )
        }))
    }

    pub fn revoke_data_grant(&self, teacher_id: &str, id: &str) -> Result<()> {
        let now = iso8601_now();
        map_db(self.db.write(|tx| ai::revoke_grant(tx, teacher_id, id, &now)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_ai_request(
        &self,
        teacher_id: &str,
        provider_id: Option<&str>,
        model: &str,
        purpose: &str,
        grant_id: Option<&str>,
        prompt_hash: &str,
        tokens_in: Option<i64>,
        tokens_out: Option<i64>,
        status: &str,
        error_code: Option<&str>,
    ) -> Result<String> {
        let now = iso8601_now();
        let id = random_id("aireq");
        let id_for_tx = id.clone();
        map_db(self.db.write(|tx| {
            ai::insert_ai_request(
                tx, &id_for_tx, teacher_id, provider_id, model, purpose, grant_id, prompt_hash,
                tokens_in, tokens_out, status, error_code, &now,
            )?;
            if let Some(grant_id) = grant_id {
                if status == "ok" {
                    ai::mark_grant_used(tx, grant_id, &now)?;
                }
            }
            Ok(())
        }))?;
        Ok(id)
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
                "SELECT l.id,a.id,a.sha256,a.file_name,a.mime,a.size_bytes,a.created_at
                   FROM attachment_links l
                   JOIN attachments a ON a.id=l.attachment_id
                  WHERE l.link_type=?1 AND l.link_id=?2 AND a.deleted_at IS NULL
                  ORDER BY l.created_at,l.id",
            )?;
            let rows = statement.query_map(params![link_type, link_id], |row| {
                Ok(AttachmentRecord {
                    link_id: row.get(0)?,
                    id: row.get(1)?,
                    sha256: row.get(2)?,
                    file_name: row.get(3)?,
                    mime: row.get(4)?,
                    size_bytes: row.get::<_, i64>(5)? as u64,
                    created_at: row.get(6)?,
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
}

fn teacher_dto(teacher: teachers::Teacher) -> TeacherDto {
    TeacherDto {
        id: teacher.id,
        name: teacher.name,
        title: teacher.title,
        primary_subject_id: teacher.primary_subject_id,
        updated_at: teacher.updated_at,
    }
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
        .map_err(|_| DbError::Integrity("无法从系统时间解析学期".into()))?;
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
        link_id: None,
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
        link_id: None,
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
