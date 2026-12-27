use crate::db::{DbError, DbResult};
use crate::services::contracts::{
    AdminTaskDto, AdminTaskListRequest, AdminTaskTypeDto, AdminTaskUpsertRequest,
    OpenLessonDto, OpenLessonListRequest,
    OpenLessonObservationDto, OpenLessonReflectionDto, OpenLessonUpsertRequest,
    OpenLessonMaterialDto, OpenLessonMaterialUpsertRequest, ObservationUpsertRequest,
    ReflectionUpsertRequest,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

/// 数据校验：class 空间必须指向真实存在、未删除的班级档案。
fn ensure_class_exists(tx: &Connection, class_id: &str) -> DbResult<()> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM classes WHERE id=?1 AND deleted_at IS NULL)",
        params![class_id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(DbError::NotFound(
            "班级档案不存在，请先在「教师与班级」建立班级".into(),
        ))
    }
}

// ---------- 行政事务 ----------

const TASK_COLUMNS: &str =
    "t.id,t.type_id,t.scope_type,t.scope_id,t.title,t.description,t.due_at,t.remind_at,t.status,
     t.priority,t.assignee_teacher_id,t.related_class_id,t.related_student_id,t.source,
     t.archived_at,t.row_version,t.created_at,t.updated_at,
     (SELECT name FROM admin_task_types ty WHERE ty.id=t.type_id),t.source_ref";

fn task_row(row: &Row<'_>) -> rusqlite::Result<AdminTaskDto> {
    Ok(AdminTaskDto {
        id: row.get(0)?,
        type_id: row.get(1)?,
        scope_type: row.get(2)?,
        scope_id: row.get(3)?,
        title: row.get(4)?,
        description: row.get(5)?,
        due_at: row.get(6)?,
        remind_at: row.get(7)?,
        status: row.get(8)?,
        priority: row.get(9)?,
        assignee_teacher_id: row.get(10)?,
        related_class_id: row.get(11)?,
        related_student_id: row.get(12)?,
        source: row.get(13)?,
        source_ref: row.get(19)?,
        archived_at: row.get(14)?,
        row_version: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
        type_name: row.get(18)?,
    })
}

pub fn list_admin_types(connection: &Connection) -> DbResult<Vec<AdminTaskTypeDto>> {
    let mut statement = connection.prepare(
        "SELECT id,name,icon,field_schema_json,checklist_template_json,default_due_offset_days,is_builtin
           FROM admin_task_types ORDER BY is_builtin DESC, name",
    )?;
    let rows = statement.query_map([], |row| {
        let field_schema_json: String = row.get(3)?;
        let checklist_json: String = row.get(4)?;
        Ok(AdminTaskTypeDto {
            id: row.get(0)?,
            name: row.get(1)?,
            icon: row.get(2)?,
            field_schema: serde_json::from_str(&field_schema_json).unwrap_or_default(),
            checklist_template: serde_json::from_str(&checklist_json).unwrap_or_default(),
            default_due_offset_days: row.get(5)?,
            is_builtin: row.get::<_, i64>(6)? == 1,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 内置四类行政任务类型，幂等种入。
pub const BUILTIN_ADMIN_TYPES: [(&str, &str, i64); 4] = [
    ("atype-homeroom", "班主任日常", 0),
    ("atype-grading", "批改与成绩", 3),
    ("atype-report", "报表与上交", 5),
    ("atype-meeting", "会议与培训", 1),
];

pub fn ensure_builtin_admin_types(connection: &Connection, now: &str) -> DbResult<()> {
    for (id, name, offset) in BUILTIN_ADMIN_TYPES {
        connection.execute(
            "INSERT INTO admin_task_types (id,name,icon,field_schema_json,checklist_template_json,default_due_offset_days,is_builtin,created_at,updated_at)
             VALUES (?1,?2,NULL,'[]','[]',?3,1,?4,?4)
             ON CONFLICT(id) DO NOTHING",
            params![id, name, offset, now],
        )?;
    }
    Ok(())
}

pub fn list_admin_tasks(
    connection: &Connection,
    teacher_id: &str,
    request: &AdminTaskListRequest,
) -> DbResult<Vec<AdminTaskDto>> {
    let include_archived = request.include_archived.unwrap_or(false);
    let mut statement = connection.prepare(&format!(
        "SELECT {TASK_COLUMNS}
           FROM admin_tasks t
          WHERE t.deleted_at IS NULL
            AND t.created_by=?1
            AND (?2 IS NULL OR t.status=?2)
            AND (?3 IS NULL OR t.type_id=?3)
            AND (?4 = 1 OR t.archived_at IS NULL)
            AND (?5 IS NULL OR t.related_class_id=?5)
          ORDER BY t.archived_at IS NOT NULL, t.status='done', t.due_at IS NULL, t.due_at, t.updated_at DESC
          LIMIT 500"
    ))?;
    let rows = statement.query_map(
        params![
            teacher_id,
            request.status.as_deref().filter(|v| !v.trim().is_empty()),
            request.type_id.as_deref().filter(|v| !v.trim().is_empty()),
            include_archived as i64,
            request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
        ],
        task_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn upsert_admin_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &AdminTaskUpsertRequest,
    now: &str,
) -> DbResult<AdminTaskDto> {
    let type_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM admin_task_types WHERE id=?1)",
        params![request.type_id],
        |row| row.get(0),
    )?;
    if !type_exists {
        return Err(DbError::NotFound("行政任务类型不存在".into()));
    }
    if !matches!(
        request.status.as_deref().unwrap_or("todo"),
        "todo" | "doing" | "blocked" | "done" | "cancelled"
    ) {
        return Err(DbError::InvalidInput("任务状态不合法".into()));
    }
    if !(1..=3).contains(&request.priority.unwrap_or(2)) {
        return Err(DbError::InvalidInput("优先级必须在 1-3 之间".into()));
    }
    // 空间数据校验：class 空间的任务必须指向一个真实存在的班级（是否任教不作限制）。
    let scope_type = request.scope_type.as_deref().unwrap_or("personal");
    let scope_id = request
        .scope_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(teacher_id);
    if scope_type == "class" {
        ensure_class_exists(tx, scope_id)?;
    }
    // 关联课节：必须是真实存在、未删除的课节。
    let source_ref = request
        .source_ref
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(occurrence_id) = source_ref {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM schedule_occurrences WHERE id=?1 AND deleted_at IS NULL)",
            params![occurrence_id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(DbError::NotFound("关联的课程不存在".into()));
        }
    }

    let Some(id) = request.id.as_deref().filter(|v| !v.trim().is_empty()) else {
        let new_id = random_id("admin-task");
        tx.execute(
            "INSERT INTO admin_tasks
               (id,type_id,scope_type,scope_id,created_by,title,description,due_at,remind_at,
                status,priority,assignee_teacher_id,related_class_id,related_student_id,source,source_ref,
                row_version,created_at,updated_at,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,'manual',?15,1,?16,?16,NULL)",
            params![
                new_id,
                request.type_id,
                scope_type,
                scope_id,
                teacher_id,
                request.title.trim(),
                request.description.as_deref().filter(|v| !v.trim().is_empty()),
                request.due_at.as_deref().filter(|v| !v.trim().is_empty()),
                request.remind_at.as_deref().filter(|v| !v.trim().is_empty()),
                request.status.as_deref().unwrap_or("todo"),
                request.priority.unwrap_or(2),
                request.assignee_teacher_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.related_class_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.related_student_id.as_deref().filter(|v| !v.trim().is_empty()),
                source_ref,
                now
            ],
        )?;
        return task_by_id(tx, &new_id);
    };

    // 归档只读保护
    let archived_at: Option<String> = tx
        .query_row(
            "SELECT archived_at FROM admin_tasks WHERE id=?1 AND deleted_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    if archived_at.is_some() {
        return Err(DbError::Conflict(
            "已归档的行政任务为只读；请先整批或单条恢复再修改".into(),
        ));
    }
    let changed = tx.execute(
        "UPDATE admin_tasks
            SET type_id=?2, title=?3, description=?4, due_at=?5, remind_at=?6, status=?7,
                priority=?8, assignee_teacher_id=?9, related_class_id=?10, related_student_id=?11,
                source_ref=COALESCE(?14,source_ref),
                updated_at=?12, row_version=row_version+1
          WHERE id=?1 AND created_by=?13 AND deleted_at IS NULL",
        params![
            id,
            request.type_id,
            request.title.trim(),
            request.description.as_deref().filter(|v| !v.trim().is_empty()),
            request.due_at.as_deref().filter(|v| !v.trim().is_empty()),
            request.remind_at.as_deref().filter(|v| !v.trim().is_empty()),
            request.status.as_deref().unwrap_or("todo"),
            request.priority.unwrap_or(2),
            request.assignee_teacher_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.related_class_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.related_student_id.as_deref().filter(|v| !v.trim().is_empty()),
            now,
            teacher_id,
            source_ref
        ],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("行政任务不存在".into()));
    }
    task_by_id(tx, id)
}

fn task_by_id(connection: &Connection, id: &str) -> DbResult<AdminTaskDto> {
    connection
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM admin_tasks t WHERE t.id=?1 AND t.deleted_at IS NULL"),
            params![id],
            task_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("行政任务不存在".into()),
            other => other.into(),
        })
}

/// 归档（写 archived_at，不删行）；恢复（同语句置 NULL）——契约 §3.5。
pub fn archive_admin_tasks(
    tx: &Transaction<'_>,
    teacher_id: &str,
    ids: &[String],
    now: &str,
) -> DbResult<usize> {
    let mut count = 0;
    for id in ids {
        let changed = tx.execute(
            "UPDATE admin_tasks SET archived_at=?2, updated_at=?2
              WHERE id=?1 AND created_by=?3 AND archived_at IS NULL AND deleted_at IS NULL",
            params![id, now, teacher_id],
        )?;
        count += changed;
    }
    Ok(count)
}

pub fn restore_admin_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    now: &str,
) -> DbResult<usize> {
    let changed = tx.execute(
        "UPDATE admin_tasks SET archived_at=NULL, updated_at=?2
          WHERE id=?1 AND created_by=?3 AND archived_at IS NOT NULL AND deleted_at IS NULL",
        params![id, now, teacher_id],
    )?;
    Ok(changed)
}

// ---------- 公开课 ----------

const OPEN_LESSON_COLUMNS: &str =
    "o.id,o.author_teacher_id,o.scope_type,o.scope_id,o.title,o.subject_id,o.grade,o.class_id,
     o.lesson_id,o.lesson_date,o.location,o.lesson_type,o.status,o.relation,o.visibility,o.summary,
     o.row_version,o.created_at,o.updated_at";

fn open_lesson_row(row: &Row<'_>) -> rusqlite::Result<OpenLessonDto> {
    Ok(OpenLessonDto {
        id: row.get(0)?,
        author_teacher_id: row.get(1)?,
        scope_type: row.get(2)?,
        scope_id: row.get(3)?,
        title: row.get(4)?,
        subject_id: row.get(5)?,
        grade: row.get(6)?,
        class_id: row.get(7)?,
        lesson_id: row.get(8)?,
        lesson_date: row.get(9)?,
        location: row.get(10)?,
        lesson_type: row.get(11)?,
        status: row.get(12)?,
        relation: row.get(13)?,
        visibility: row.get(14)?,
        summary: row.get(15)?,
        row_version: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
    })
}

/// 公开课工作台列表。
///
/// 知师 V1 是单一教师的本地个人工作站，本机数据全部归当前教师所有，
/// 因此不再按任教关系 / 班级管理角色过滤可见性；`teacher_id` 保留形参以兼容
/// 既有调用方，但不参与过滤。
pub fn list_open_lessons(
    connection: &Connection,
    _teacher_id: &str,
    request: &OpenLessonListRequest,
) -> DbResult<Vec<OpenLessonDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OPEN_LESSON_COLUMNS}
           FROM open_lessons o
          WHERE o.deleted_at IS NULL
            AND (?1 IS NULL OR o.status=?1)
            AND (?2 IS NULL OR o.subject_id=?2)
            AND (?3 IS NULL OR o.title LIKE '%'||?3||'%')
          ORDER BY o.updated_at DESC
          LIMIT 500"
    ))?;
    let rows = statement.query_map(
        params![
            request.status.as_deref().filter(|v| !v.trim().is_empty()),
            request.subject_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.keyword.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        ],
        open_lesson_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn upsert_open_lesson(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &OpenLessonUpsertRequest,
    now: &str,
) -> DbResult<OpenLessonDto> {
    if !matches!(
        request.lesson_type.as_deref().unwrap_or("school"),
        "school" | "district" | "city" | "demo" | "contest" | "other"
    ) {
        return Err(DbError::InvalidInput("公开课级别不合法".into()));
    }
    let scope_type = request.scope_type.as_deref().unwrap_or("personal");
    let scope_id = request
        .scope_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(teacher_id);
    if scope_type == "class" {
        ensure_class_exists(tx, scope_id)?;
    }
    if let Some(class_id) = request.class_id.as_deref().filter(|v| !v.trim().is_empty()) {
        let class_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM classes WHERE id=?1 AND deleted_at IS NULL)",
            params![class_id],
            |row| row.get(0),
        )?;
        if !class_exists {
            return Err(DbError::NotFound("关联班级不存在".into()));
        }
    }
    if let Some(lesson_id) = request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()) {
        let lesson_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM lessons WHERE id=?1 AND deleted_at IS NULL)",
            params![lesson_id],
            |row| row.get(0),
        )?;
        if !lesson_exists {
            return Err(DbError::NotFound("关联教案不存在".into()));
        }
    }

    let Some(id) = request.id.as_deref().filter(|v| !v.trim().is_empty()) else {
        let new_id = random_id("open-lesson");
        tx.execute(
            "INSERT INTO open_lessons
               (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,grade,
                class_id,lesson_id,lesson_date,location,lesson_type,status,relation,visibility,
                summary,row_version,created_at,updated_at,deleted_at)
             VALUES (?1,?2,?3,?4,?2,?5,?6,?7,?8,?9,?10,?11,?12,'draft','original',?13,?14,1,?15,?15,NULL)",
            params![
                new_id,
                teacher_id,
                scope_type,
                scope_id,
                request.title.trim(),
                request.subject_id,
                request.grade.as_deref().filter(|v| !v.trim().is_empty()),
                request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.lesson_date.as_deref().filter(|v| !v.trim().is_empty()),
                request.location.as_deref().filter(|v| !v.trim().is_empty()),
                request.lesson_type.as_deref().unwrap_or("school"),
                request.visibility.as_deref().unwrap_or("private"),
                request.summary.as_deref().filter(|v| !v.trim().is_empty()),
                now
            ],
        )?;
        return open_lesson_by_id(tx, &new_id);
    };

    let changed = tx.execute(
        "UPDATE open_lessons
            SET title=?2, grade=?3, class_id=?4, lesson_id=?5, lesson_date=?6, location=?7,
                lesson_type=?8, summary=?9, updated_at=?10, row_version=row_version+1
          WHERE id=?1 AND author_teacher_id=?11 AND deleted_at IS NULL",
        params![
            id,
            request.title.trim(),
            request.grade.as_deref().filter(|v| !v.trim().is_empty()),
            request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_date.as_deref().filter(|v| !v.trim().is_empty()),
            request.location.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_type.as_deref().unwrap_or("school"),
            request.summary.as_deref().filter(|v| !v.trim().is_empty()),
            now,
            teacher_id
        ],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("公开课不存在或不是你的".into()));
    }
    open_lesson_by_id(tx, id)
}

fn open_lesson_by_id(connection: &Connection, id: &str) -> DbResult<OpenLessonDto> {
    connection
        .query_row(
            &format!("SELECT {OPEN_LESSON_COLUMNS} FROM open_lessons o WHERE o.id=?1 AND o.deleted_at IS NULL"),
            params![id],
            open_lesson_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("公开课不存在".into()),
            other => other.into(),
        })
}

/// 状态机：draft → preparing → taught → reviewed → archived。
pub fn update_open_lesson_status(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    status: &str,
    now: &str,
) -> DbResult<OpenLessonDto> {
    if !matches!(
        status,
        "draft" | "preparing" | "taught" | "reviewed" | "archived"
    ) {
        return Err(DbError::InvalidInput("公开课状态不合法".into()));
    }
    let current: String = tx
        .query_row(
            "SELECT status FROM open_lessons WHERE id=?1 AND author_teacher_id=?2 AND deleted_at IS NULL",
            params![id, teacher_id],
            |row| row.get(0),
        )
        .map_err(|_| DbError::NotFound("公开课不存在或不是你的".into()))?;
    let allowed: &[&str] = match current.as_str() {
        "draft" => &["draft", "preparing"],
        "preparing" => &["preparing", "taught"],
        "taught" => &["taught", "reviewed", "archived"],
        "reviewed" => &["reviewed", "archived"],
        _ => &["archived"],
    };
    if !allowed.contains(&status) {
        return Err(DbError::Conflict(format!(
            "不能从 {current} 直接变更为 {status}"
        )));
    }
    tx.execute(
        "UPDATE open_lessons SET status=?2, updated_at=?3, row_version=row_version+1
          WHERE id=?1",
        params![id, status, now],
    )?;
    open_lesson_by_id(tx, id)
}

const OLM_COLUMNS: &str =
    "m.id,m.open_lesson_id,m.kind,m.attachment_id,m.lesson_version_id,m.title,m.seq,m.created_at";

fn material_row(row: &Row<'_>) -> rusqlite::Result<OpenLessonMaterialDto> {
    Ok(OpenLessonMaterialDto {
        id: row.get(0)?,
        open_lesson_id: row.get(1)?,
        kind: row.get(2)?,
        attachment_id: row.get(3)?,
        lesson_version_id: row.get(4)?,
        title: row.get(5)?,
        seq: row.get(6)?,
        created_at: row.get(7)?,
    })
}

pub fn list_materials(connection: &Connection, open_lesson_id: &str) -> DbResult<Vec<OpenLessonMaterialDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OLM_COLUMNS} FROM open_lesson_materials m
          WHERE m.open_lesson_id=?1 ORDER BY m.seq, m.created_at"
    ))?;
    let rows = statement.query_map(params![open_lesson_id], material_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn upsert_material(
    tx: &Transaction<'_>,
    open_lesson_id: &str,
    request: &OpenLessonMaterialUpsertRequest,
    now: &str,
) -> DbResult<OpenLessonMaterialDto> {
    if !matches!(
        request.kind.as_str(),
        "plan" | "slide" | "handout" | "experiment" | "video" | "photo" | "other"
    ) {
        return Err(DbError::InvalidInput("材料类型不合法".into()));
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM open_lessons WHERE id=?1 AND deleted_at IS NULL)",
        params![open_lesson_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("公开课不存在".into()));
    }
    let id = random_id("ol-material");
    tx.execute(
        "INSERT INTO open_lesson_materials
           (id,open_lesson_id,kind,attachment_id,lesson_version_id,title,seq,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            id,
            open_lesson_id,
            request.kind,
            request.attachment_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_version_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.title.as_deref().filter(|v| !v.trim().is_empty()),
            request.seq.unwrap_or(0),
            now
        ],
    )?;
    tx.query_row(
        &format!("SELECT {OLM_COLUMNS} FROM open_lesson_materials m WHERE m.id=?1"),
        params![id],
        material_row,
    )
    .map_err(Into::into)
}

const OBS_COLUMNS: &str =
    "v.id,v.open_lesson_id,v.observer_name,v.observer_org,v.score_json,v.comments,v.observed_at,v.created_at,v.updated_at";

fn observation_row(row: &Row<'_>) -> rusqlite::Result<OpenLessonObservationDto> {
    Ok(OpenLessonObservationDto {
        id: row.get(0)?,
        open_lesson_id: row.get(1)?,
        observer_name: row.get(2)?,
        observer_org: row.get(3)?,
        score: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default(),
        comments: row.get(5)?,
        observed_at: row.get(6)?,
        created_at: row.get(8)?,
    })
}

pub fn list_observations(
    connection: &Connection,
    open_lesson_id: &str,
) -> DbResult<Vec<OpenLessonObservationDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OBS_COLUMNS} FROM open_lesson_observations v
          WHERE v.open_lesson_id=?1 ORDER BY v.observed_at DESC, v.created_at DESC"
    ))?;
    let rows = statement.query_map(params![open_lesson_id], observation_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn add_observation(
    tx: &Transaction<'_>,
    open_lesson_id: &str,
    request: &ObservationUpsertRequest,
    now: &str,
) -> DbResult<OpenLessonObservationDto> {
    if request.observer_name.trim().is_empty() {
        return Err(DbError::InvalidInput("评课人姓名不能为空".into()));
    }
    if request.comments.trim().is_empty() {
        return Err(DbError::InvalidInput("评课内容不能为空".into()));
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM open_lessons WHERE id=?1 AND deleted_at IS NULL)",
        params![open_lesson_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("公开课不存在".into()));
    }
    let id = random_id("ol-observation");
    tx.execute(
        "INSERT INTO open_lesson_observations
           (id,open_lesson_id,observer_name,observer_org,score_json,comments,observed_at,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
        params![
            id,
            open_lesson_id,
            request.observer_name.trim(),
            request.observer_org.as_deref().filter(|v| !v.trim().is_empty()),
            serde_json::to_string(&request.score).unwrap_or_else(|_| "null".into()),
            request.comments.trim(),
            request.observed_at.as_deref().filter(|v| !v.trim().is_empty()),
            now
        ],
    )?;
    tx.query_row(
        &format!("SELECT {OBS_COLUMNS} FROM open_lesson_observations v WHERE v.id=?1"),
        params![id],
        observation_row,
    )
    .map_err(Into::into)
}

const REF_COLUMNS: &str = "r.id,r.open_lesson_id,r.stage,r.content,r.version_no,r.created_at";

fn reflection_row(row: &Row<'_>) -> rusqlite::Result<OpenLessonReflectionDto> {
    Ok(OpenLessonReflectionDto {
        id: row.get(0)?,
        open_lesson_id: row.get(1)?,
        stage: row.get(2)?,
        content: row.get(3)?,
        version_no: row.get(4)?,
        created_at: row.get(5)?,
    })
}

pub fn list_reflections(
    connection: &Connection,
    open_lesson_id: &str,
) -> DbResult<Vec<OpenLessonReflectionDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {REF_COLUMNS} FROM open_lesson_reflections r
          WHERE r.open_lesson_id=?1 ORDER BY r.stage, r.version_no DESC"
    ))?;
    let rows = statement.query_map(params![open_lesson_id], reflection_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn save_reflection(
    tx: &Transaction<'_>,
    open_lesson_id: &str,
    request: &ReflectionUpsertRequest,
    now: &str,
) -> DbResult<OpenLessonReflectionDto> {
    if !matches!(request.stage.as_str(), "pre" | "post") {
        return Err(DbError::InvalidInput("反思阶段只能是 pre 或 post".into()));
    }
    if request.content.trim().is_empty() {
        return Err(DbError::InvalidInput("反思内容不能为空".into()));
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM open_lessons WHERE id=?1 AND deleted_at IS NULL)",
        params![open_lesson_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("公开课不存在".into()));
    }
    let version_no: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version_no),0)+1 FROM open_lesson_reflections
          WHERE open_lesson_id=?1 AND stage=?2",
        params![open_lesson_id, request.stage],
        |row| row.get(0),
    )?;
    let id = random_id("ol-reflection");
    tx.execute(
        "INSERT INTO open_lesson_reflections
           (id,open_lesson_id,stage,content,version_no,created_at)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![id, open_lesson_id, request.stage, request.content.trim(), version_no, now],
    )?;
    tx.query_row(
        &format!("SELECT {REF_COLUMNS} FROM open_lesson_reflections r WHERE r.id=?1"),
        params![id],
        reflection_row,
    )
    .map_err(Into::into)
}

// ---------- 成长记录 ----------

const GROWTH_COLUMNS: &str = "g.id,g.teacher_id,g.at,g.kind,g.title,g.detail_json";

fn growth_row(row: &Row<'_>) -> rusqlite::Result<crate::services::contracts::GrowthLogDto> {
    let detail_json: Option<String> = row.get(5)?;
    Ok(crate::services::contracts::GrowthLogDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        at: row.get(2)?,
        kind: row.get(3)?,
        title: row.get(4)?,
        detail: serde_json::from_str(&detail_json.unwrap_or_else(|| "null".into()))
            .unwrap_or_default(),
    })
}

pub fn list_growth_log(
    connection: &Connection,
    teacher_id: &str,
    limit: i64,
) -> DbResult<Vec<crate::services::contracts::GrowthLogDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {GROWTH_COLUMNS} FROM growth_log g
          WHERE g.teacher_id=?1 ORDER BY g.at DESC LIMIT {limit}"
    ))?;
    let rows = statement.query_map(params![teacher_id], growth_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn add_growth_log(
    tx: &Transaction<'_>,
    teacher_id: &str,
    kind: &str,
    title: &str,
    detail: &serde_json::Value,
    now: &str,
) -> DbResult<crate::services::contracts::GrowthLogDto> {
    if title.trim().is_empty() {
        return Err(DbError::InvalidInput("成长记录标题不能为空".into()));
    }
    let id = random_id("growth");
    tx.execute(
        "INSERT INTO growth_log (id,teacher_id,at,kind,title,detail_json)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            id,
            teacher_id,
            now,
            kind,
            title.trim(),
            serde_json::to_string(detail).ok()
        ],
    )?;
    tx.query_row(
        &format!("SELECT {GROWTH_COLUMNS} FROM growth_log g WHERE g.id=?1"),
        params![id],
        growth_row,
    )
    .map_err(Into::into)
}

/// 行为埋点：usage_events 只记对象 id，红线禁写学生姓名/内容。
pub fn record_usage_event(
    tx: &Transaction<'_>,
    teacher_id: &str,
    module: &str,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<&str>,
    session_id: &str,
    now: &str,
) -> DbResult<()> {
    let local_date = &now[..10.min(now.len())];
    tx.execute(
        "INSERT INTO usage_events
           (id,occurred_at,local_date,teacher_id,module,action,target_type,target_id,session_id)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            random_id("usage"),
            now,
            local_date,
            teacher_id,
            module,
            action,
            target_type,
            target_id,
            session_id
        ],
    )?;
    Ok(())
}
