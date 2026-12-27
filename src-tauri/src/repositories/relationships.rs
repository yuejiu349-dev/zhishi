use crate::db::{DbError, DbResult};
use crate::repositories::history::{self, HistoryKind};
use crate::services::contracts::{
    ClassRoleCreateRequest, ClassRoleDto, ClassRoleUpdateRequest, SubjectDto,
    TeachingAssignmentCreateRequest, TeachingAssignmentDto, TeachingAssignmentUpdateRequest,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

const TEACHING_SELECT: &str = "SELECT id,teacher_id,class_id,subject_id,semester_id,
    assignment_kind,start_date,end_date,status,replaced_assignment_id,note,voided_at,void_reason
    FROM teaching_assignments";
const ROLE_SELECT: &str = "SELECT id,teacher_id,class_id,semester_id,role,is_acting,
    start_date,end_date,status,replaced_role_id,note,voided_at,void_reason
    FROM class_management_roles";

pub fn list_subjects(connection: &Connection) -> DbResult<Vec<SubjectDto>> {
    let mut statement =
        connection.prepare("SELECT id,code,name,stage FROM subjects ORDER BY name,id")?;
    let rows = statement.query_map([], |row| {
        Ok(SubjectDto {
            id: row.get(0)?,
            code: row.get(1)?,
            name: row.get(2)?,
            stage: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn list_teaching(
    connection: &Connection,
    class_id: Option<&str>,
    teacher_id: Option<&str>,
    semester_id: Option<&str>,
) -> DbResult<Vec<TeachingAssignmentDto>> {
    let sql = format!(
        "{TEACHING_SELECT} WHERE (?1 IS NULL OR class_id=?1)
           AND (?2 IS NULL OR teacher_id=?2) AND (?3 IS NULL OR semester_id=?3)
         ORDER BY voided_at IS NOT NULL,start_date DESC,created_at DESC,id"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![class_id, teacher_id, semester_id], teaching_dto)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn teaching_by_id(connection: &Connection, id: &str) -> DbResult<TeachingAssignmentDto> {
    Ok(connection.query_row(
        &format!("{TEACHING_SELECT} WHERE id=?1"),
        params![id],
        teaching_dto,
    )?)
}

pub fn create_teaching(
    tx: &Transaction<'_>,
    request: &TeachingAssignmentCreateRequest,
    now: &str,
) -> DbResult<TeachingAssignmentDto> {
    validate_teaching_references(
        tx,
        &request.teacher_id,
        &request.class_id,
        &request.subject_id,
        &request.semester_id,
        &request.start_date,
        request.end_date.as_deref(),
    )?;
    if let Some(replaced_id) = request.replaced_assignment_id.as_deref() {
        let replaced = teaching_by_id(tx, replaced_id)?;
        if replaced.class_id != request.class_id
            || replaced.subject_id != request.subject_id
            || replaced.semester_id != request.semester_id
        {
            return Err(DbError::InvalidInput(
                "被替换的任教关系必须属于同一班级、学科和学期".into(),
            ));
        }
    }
    let duplicate: Option<String> = tx
        .query_row(
            "SELECT id FROM teaching_assignments
              WHERE teacher_id=?1 AND class_id=?2 AND subject_id=?3 AND semester_id=?4
                AND status<>'ended' AND voided_at IS NULL",
            params![
                request.teacher_id,
                request.class_id,
                request.subject_id,
                request.semester_id
            ],
            |row| row.get(0),
        )
        .optional()?;
    if duplicate.is_some() {
        return Err(DbError::Conflict(
            "该教师在此班级、学科和学期已有未结束的任教关系".into(),
        ));
    }
    let id = random_id("teaching");
    let status = initial_status(&request.start_date, request.end_date.as_deref(), now);
    tx.execute(
        "INSERT INTO teaching_assignments
           (id,teacher_id,class_id,subject_id,semester_id,assignment_kind,start_date,end_date,
            status,replaced_assignment_id,note,created_at,updated_at,voided_at,void_reason)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12,NULL,NULL)",
        params![
            id,
            request.teacher_id,
            request.class_id,
            request.subject_id,
            request.semester_id,
            request.assignment_kind,
            request.start_date,
            request.end_date,
            status,
            request.replaced_assignment_id,
            request.note.as_deref().filter(|value| !value.is_empty()),
            now
        ],
    )?;
    teaching_by_id(tx, &id)
}

pub fn update_teaching(
    tx: &Transaction<'_>,
    request: &TeachingAssignmentUpdateRequest,
    now: &str,
) -> DbResult<TeachingAssignmentDto> {
    let current = teaching_by_id(tx, &request.id)?;
    ensure_mutable(
        current.voided_at.is_some(),
        &current.status,
        request.end_date.is_some(),
        request.status.is_some(),
    )?;
    if let Some(status) = request.status.as_deref() {
        if !matches!(status, "planned" | "active") {
            return Err(DbError::InvalidInput(
                "状态只能改为 planned 或 active；结束请使用 teaching_assign_end".into(),
            ));
        }
    }
    if let Some(end_date) = request.end_date.as_deref() {
        validate_date(end_date, "结束日期")?;
        validate_end_date(tx, &current.semester_id, &current.start_date, end_date)?;
    }
    tx.execute(
        "UPDATE teaching_assignments
            SET end_date=COALESCE(?2,end_date),status=COALESCE(?3,status),
                note=CASE WHEN ?4 IS NULL THEN note ELSE NULLIF(?4,'') END,updated_at=?5
          WHERE id=?1",
        params![
            request.id,
            request.end_date,
            request.status,
            request.note,
            now
        ],
    )?;
    teaching_by_id(tx, &request.id)
}

pub fn end_teaching(
    tx: &Transaction<'_>,
    id: &str,
    end_date: &str,
    now: &str,
) -> DbResult<TeachingAssignmentDto> {
    let current = teaching_by_id(tx, id)?;
    if current.voided_at.is_some() || current.status == "ended" {
        return Err(DbError::Conflict("该任教关系已结束或已作废".into()));
    }
    validate_date(end_date, "结束日期")?;
    validate_end_date(tx, &current.semester_id, &current.start_date, end_date)?;
    history::end(tx, HistoryKind::TeachingAssignment, id, end_date, now)?;
    teaching_by_id(tx, id)
}

pub fn void_teaching(
    tx: &Transaction<'_>,
    id: &str,
    reason: &str,
    now: &str,
) -> DbResult<TeachingAssignmentDto> {
    history::void(tx, HistoryKind::TeachingAssignment, id, reason, now)?;
    teaching_by_id(tx, id)
}

pub fn list_roles(
    connection: &Connection,
    class_id: Option<&str>,
    semester_id: Option<&str>,
) -> DbResult<Vec<ClassRoleDto>> {
    let sql = format!(
        "{ROLE_SELECT} WHERE (?1 IS NULL OR class_id=?1)
           AND (?2 IS NULL OR semester_id=?2)
         ORDER BY voided_at IS NOT NULL,start_date DESC,created_at DESC,id"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![class_id, semester_id], role_dto)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn role_by_id(connection: &Connection, id: &str) -> DbResult<ClassRoleDto> {
    Ok(connection.query_row(&format!("{ROLE_SELECT} WHERE id=?1"), params![id], role_dto)?)
}

pub fn create_role(
    tx: &Transaction<'_>,
    request: &ClassRoleCreateRequest,
    now: &str,
) -> DbResult<ClassRoleDto> {
    validate_role_references(
        tx,
        &request.teacher_id,
        &request.class_id,
        &request.semester_id,
        &request.start_date,
        request.end_date.as_deref(),
    )?;
    let duplicate: Option<String> = tx
        .query_row(
            "SELECT id FROM class_management_roles
              WHERE class_id=?1 AND semester_id=?2 AND status<>'ended' AND voided_at IS NULL
                AND ((?3='homeroom' AND role='homeroom')
                     OR (teacher_id=?4 AND role=?3))",
            params![
                request.class_id,
                request.semester_id,
                request.role,
                request.teacher_id
            ],
            |row| row.get(0),
        )
        .optional()?;
    if duplicate.is_some() {
        return Err(DbError::Conflict(if request.role == "homeroom" {
            "该班级本学期已有在任班主任，请先结束或作废旧关系".into()
        } else {
            "该教师在此班级和学期已有相同的未结束管理角色".into()
        }));
    }
    let id = random_id("class-role");
    let status = initial_status(&request.start_date, request.end_date.as_deref(), now);
    tx.execute(
        "INSERT INTO class_management_roles
           (id,teacher_id,class_id,semester_id,role,is_acting,start_date,end_date,status,
            replaced_role_id,note,created_at,updated_at,voided_at,void_reason)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL,NULL,?10,?10,NULL,NULL)",
        params![
            id,
            request.teacher_id,
            request.class_id,
            request.semester_id,
            request.role,
            request.is_acting as i64,
            request.start_date,
            request.end_date,
            status,
            now
        ],
    )?;
    role_by_id(tx, &id)
}

pub fn update_role(
    tx: &Transaction<'_>,
    request: &ClassRoleUpdateRequest,
    now: &str,
) -> DbResult<ClassRoleDto> {
    let current = role_by_id(tx, &request.id)?;
    ensure_mutable(
        current.voided_at.is_some(),
        &current.status,
        request.end_date.is_some(),
        request.status.is_some(),
    )?;
    if let Some(status) = request.status.as_deref() {
        if !matches!(status, "planned" | "active") {
            return Err(DbError::InvalidInput(
                "状态只能改为 planned 或 active；结束请使用 class_role_assign_end".into(),
            ));
        }
    }
    if let Some(end_date) = request.end_date.as_deref() {
        validate_date(end_date, "结束日期")?;
        validate_end_date(tx, &current.semester_id, &current.start_date, end_date)?;
    }
    tx.execute(
        "UPDATE class_management_roles
            SET end_date=COALESCE(?2,end_date),status=COALESCE(?3,status),updated_at=?4
          WHERE id=?1",
        params![request.id, request.end_date, request.status, now],
    )?;
    role_by_id(tx, &request.id)
}

pub fn end_role(
    tx: &Transaction<'_>,
    id: &str,
    end_date: &str,
    now: &str,
) -> DbResult<ClassRoleDto> {
    let current = role_by_id(tx, id)?;
    if current.voided_at.is_some() || current.status == "ended" {
        return Err(DbError::Conflict("该管理关系已结束或已作废".into()));
    }
    validate_date(end_date, "结束日期")?;
    validate_end_date(tx, &current.semester_id, &current.start_date, end_date)?;
    history::end(tx, HistoryKind::ClassManagementRole, id, end_date, now)?;
    role_by_id(tx, id)
}

pub fn void_role(
    tx: &Transaction<'_>,
    id: &str,
    reason: &str,
    now: &str,
) -> DbResult<ClassRoleDto> {
    history::void(tx, HistoryKind::ClassManagementRole, id, reason, now)?;
    role_by_id(tx, id)
}

fn teaching_dto(row: &Row<'_>) -> rusqlite::Result<TeachingAssignmentDto> {
    Ok(TeachingAssignmentDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        class_id: row.get(2)?,
        subject_id: row.get(3)?,
        semester_id: row.get(4)?,
        assignment_kind: row.get(5)?,
        start_date: row.get(6)?,
        end_date: row.get(7)?,
        status: row.get(8)?,
        replaced_assignment_id: row.get(9)?,
        note: row.get(10)?,
        voided_at: row.get(11)?,
        void_reason: row.get(12)?,
    })
}

fn role_dto(row: &Row<'_>) -> rusqlite::Result<ClassRoleDto> {
    Ok(ClassRoleDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        class_id: row.get(2)?,
        semester_id: row.get(3)?,
        role: row.get(4)?,
        is_acting: row.get::<_, i64>(5)? == 1,
        start_date: row.get(6)?,
        end_date: row.get(7)?,
        status: row.get(8)?,
        replaced_role_id: row.get(9)?,
        note: row.get(10)?,
        voided_at: row.get(11)?,
        void_reason: row.get(12)?,
    })
}

fn validate_teaching_references(
    connection: &Connection,
    teacher_id: &str,
    class_id: &str,
    subject_id: &str,
    semester_id: &str,
    start_date: &str,
    end_date: Option<&str>,
) -> DbResult<()> {
    validate_common_references(
        connection,
        teacher_id,
        class_id,
        semester_id,
        start_date,
        end_date,
    )?;
    let subject_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE id=?1)",
        params![subject_id],
        |row| row.get(0),
    )?;
    if !subject_exists {
        return Err(DbError::InvalidInput("所选学科不存在".into()));
    }
    Ok(())
}

fn validate_role_references(
    connection: &Connection,
    teacher_id: &str,
    class_id: &str,
    semester_id: &str,
    start_date: &str,
    end_date: Option<&str>,
) -> DbResult<()> {
    validate_common_references(
        connection,
        teacher_id,
        class_id,
        semester_id,
        start_date,
        end_date,
    )
}

fn validate_common_references(
    connection: &Connection,
    teacher_id: &str,
    class_id: &str,
    semester_id: &str,
    start_date: &str,
    end_date: Option<&str>,
) -> DbResult<()> {
    validate_date(start_date, "开始日期")?;
    if let Some(end_date) = end_date {
        validate_date(end_date, "结束日期")?;
    }
    let teacher_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM teachers WHERE id=?1 AND deleted_at IS NULL)",
        params![teacher_id],
        |row| row.get(0),
    )?;
    if !teacher_exists {
        return Err(DbError::InvalidInput("教师不存在或已删除".into()));
    }
    let context = connection
        .query_row(
            "SELECT c.academic_year_id,s.academic_year_id,s.start_date,s.end_date
           FROM classes c,semesters s WHERE c.id=?1 AND s.id=?2 AND c.deleted_at IS NULL",
            params![class_id, semester_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((class_year, semester_year, semester_start, semester_end)) = context else {
        return Err(DbError::InvalidInput("班级或学期不存在".into()));
    };
    if class_year != semester_year {
        return Err(DbError::InvalidInput("班级与学期不属于同一学年".into()));
    }
    if start_date < semester_start.as_str() || start_date > semester_end.as_str() {
        return Err(DbError::InvalidInput("开始日期必须在所选学期内".into()));
    }
    if let Some(end_date) = end_date {
        if end_date < start_date || end_date > semester_end.as_str() {
            return Err(DbError::InvalidInput(
                "结束日期不得早于开始日期，且必须在所选学期内".into(),
            ));
        }
    }
    Ok(())
}

fn validate_end_date(
    connection: &Connection,
    semester_id: &str,
    start_date: &str,
    end_date: &str,
) -> DbResult<()> {
    let (semester_start, semester_end): (String, String) = connection.query_row(
        "SELECT start_date,end_date FROM semesters WHERE id=?1",
        params![semester_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if end_date < start_date
        || end_date < semester_start.as_str()
        || end_date > semester_end.as_str()
    {
        return Err(DbError::InvalidInput(
            "结束日期不得早于开始日期，且必须在所选学期内".into(),
        ));
    }
    Ok(())
}

fn ensure_mutable(
    voided: bool,
    status: &str,
    changes_end: bool,
    changes_status: bool,
) -> DbResult<()> {
    if voided {
        return Err(DbError::Conflict("已作废关系不可再修改".into()));
    }
    if status == "ended" && (changes_end || changes_status) {
        return Err(DbError::Conflict(
            "已结束关系不可改写日期或恢复 active；请新建关系".into(),
        ));
    }
    Ok(())
}

fn initial_status(start_date: &str, end_date: Option<&str>, now: &str) -> &'static str {
    let today = &now[..10];
    if end_date.is_some_and(|date| date < today) {
        "ended"
    } else if start_date > today {
        "planned"
    } else {
        "active"
    }
}

pub(crate) fn validate_date(value: &str, label: &str) -> DbResult<()> {
    let bytes = value.as_bytes();
    let valid_shape = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !valid_shape {
        return Err(DbError::InvalidInput(format!(
            "{label}必须使用 YYYY-MM-DD 格式"
        )));
    }
    let year = value[0..4].parse::<u32>().unwrap_or(0);
    let month = value[5..7].parse::<u32>().unwrap_or(0);
    let day = value[8..10].parse::<u32>().unwrap_or(0);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    if year == 0 || day == 0 || day > days {
        return Err(DbError::InvalidInput(format!("{label}不是有效日期")));
    }
    Ok(())
}
