use crate::db::{DbError, DbResult};
use crate::repositories::lessons::{write_audit, AuditEntry};
use crate::services::contracts::{
    StudentClassHistoryDto, StudentDto, StudentImportCommitRequest, StudentImportDuplicate,
    StudentImportIssue, StudentImportPreviewDto, StudentImportResultDto, StudentImportRow,
    StudentMoveDto, StudentUpdateRequest,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const STUDENT_SELECT: &str = "SELECT s.id,s.student_no,s.name,s.gender,s.birth_year,
    s.guardian_name,s.guardian_phone,s.guardian_relation,s.enrolled_status,s.note,s.row_version,
    h.class_id,c.name,h.semester_id,s.updated_at
    FROM students s
    LEFT JOIN student_class_history h ON h.student_id=s.id AND h.left_on IS NULL
    LEFT JOIN classes c ON c.id=h.class_id";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StudentSnapshot {
    student_no: Option<String>,
    name: String,
    gender: String,
    birth_year: Option<i64>,
    guardian_name: Option<String>,
    guardian_phone: Option<String>,
    guardian_relation: Option<String>,
    enrolled_status: String,
    note: Option<String>,
    row_version: i64,
    deleted_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct UndoStudentSnapshot {
    before: Option<StudentSnapshot>,
    expected_row_version: i64,
}

pub fn ensure_class_scope(
    connection: &Connection,
    teacher_id: &str,
    class_id: &str,
    semester_id: Option<&str>,
) -> DbResult<()> {
    let allowed: bool = connection.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM teaching_assignments
             WHERE teacher_id=?1 AND class_id=?2 AND voided_at IS NULL AND status<>'ended'
               AND (?3 IS NULL OR semester_id=?3)
        ) OR EXISTS(
            SELECT 1 FROM class_management_roles
             WHERE teacher_id=?1 AND class_id=?2 AND voided_at IS NULL AND status<>'ended'
               AND (?3 IS NULL OR semester_id=?3)
        )",
        params![teacher_id, class_id, semester_id],
        |row| row.get(0),
    )?;
    if allowed {
        Ok(())
    } else {
        Err(DbError::ScopeDenied(
            "当前教师没有该班级在所选学期的任教或管理关系".into(),
        ))
    }
}

fn ensure_student_scope(
    connection: &Connection,
    teacher_id: &str,
    student_id: &str,
) -> DbResult<()> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM students WHERE id=?1 AND deleted_at IS NULL)",
        params![student_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("学生不存在或已删除".into()));
    }
    let allowed: bool = connection.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM v_student_scope vs
            JOIN teaching_assignments ta ON ta.class_id=vs.class_id
             WHERE vs.student_id=?1 AND ta.teacher_id=?2 AND ta.voided_at IS NULL AND ta.status<>'ended'
        ) OR EXISTS(
            SELECT 1 FROM v_student_scope vs
            JOIN class_management_roles cmr ON cmr.class_id=vs.class_id
             WHERE vs.student_id=?1 AND cmr.teacher_id=?2 AND cmr.voided_at IS NULL AND cmr.status<>'ended'
        )",
        params![student_id, teacher_id],
        |row| row.get(0),
    )?;
    if allowed {
        Ok(())
    } else {
        Err(DbError::ScopeDenied(
            "当前教师与这名学生的任何班级都没有有效关系".into(),
        ))
    }
}

fn validate_class_semester(
    connection: &Connection,
    class_id: &str,
    semester_id: &str,
) -> DbResult<(String, String)> {
    connection
        .query_row(
            "SELECT s.start_date,s.end_date FROM classes c
             JOIN semesters s ON s.academic_year_id=c.academic_year_id
             WHERE c.id=?1 AND s.id=?2 AND c.status='active' AND c.deleted_at IS NULL",
            params![class_id, semester_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::InvalidInput("班级与学期不存在、不属于同一学年，或班级已归档".into())
            }
            other => other.into(),
        })
}

pub fn preview_import(
    connection: &Connection,
    teacher_id: &str,
    class_id: &str,
    semester_id: &str,
    raw_text: &str,
) -> DbResult<StudentImportPreviewDto> {
    ensure_class_scope(connection, teacher_id, class_id, Some(semester_id))?;
    validate_class_semester(connection, class_id, semester_id)?;
    let (rows, mut invalid) = parse_import(raw_text)?;
    let mut parsed = Vec::new();
    let mut duplicates = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        if let Some(student_no) = row.student_no.as_deref() {
            if !seen.insert(student_no.to_owned()) {
                duplicates.push(StudentImportDuplicate {
                    row_number: row.row_number,
                    student_no: student_no.to_owned(),
                    name: row.name.clone(),
                    existing_student_id: None,
                    disposition: "skipped".into(),
                    reason: "本次导入中学号重复，仅保留第一次出现的行".into(),
                });
                continue;
            }
            let existing: Option<(String, Option<String>)> = connection
                .query_row(
                    "SELECT s.id,(SELECT h.class_id FROM student_class_history h
                       WHERE h.student_id=s.id AND h.left_on IS NULL) AS current_class
                       FROM students s WHERE s.student_no=?1 AND s.deleted_at IS NULL",
                    params![student_no],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if let Some((student_id, current_class)) = existing {
                if current_class.as_deref() == Some(class_id) {
                    duplicates.push(StudentImportDuplicate {
                        row_number: row.row_number,
                        student_no: student_no.to_owned(),
                        name: row.name.clone(),
                        existing_student_id: Some(student_id),
                        disposition: "update".into(),
                        reason: "学号已存在且学生在本班，提交后仅更新资料".into(),
                    });
                    parsed.push(row);
                } else {
                    duplicates.push(StudentImportDuplicate {
                        row_number: row.row_number,
                        student_no: student_no.to_owned(),
                        name: row.name.clone(),
                        existing_student_id: Some(student_id),
                        disposition: "skipped".into(),
                        reason: "学号已存在但学生不在本班；请使用转班，不用导入覆盖班级历史".into(),
                    });
                }
                continue;
            }
        }
        parsed.push(row);
    }
    parsed.sort_by_key(|row| row.row_number);
    duplicates.sort_by_key(|row| row.row_number);
    invalid.sort_by_key(|row| row.row_number);
    Ok(StudentImportPreviewDto {
        parsed,
        duplicates,
        invalid,
    })
}

pub fn commit_import(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &StudentImportCommitRequest,
    now: &str,
) -> DbResult<StudentImportResultDto> {
    ensure_class_scope(
        tx,
        teacher_id,
        &request.class_id,
        Some(&request.semester_id),
    )?;
    let (enrolled_on, _) = validate_class_semester(tx, &request.class_id, &request.semester_id)?;
    if let Some(existing) = import_marker(tx, &request.op_id)? {
        if existing.1.is_some() {
            return Err(DbError::Conflict(
                "该导入批次已经撤销，不能重复使用同一 opId".into(),
            ));
        }
        return serde_json::from_str(&existing.0)
            .map_err(|error| DbError::Integrity(format!("导入批次结果损坏: {error}")));
    }
    let mut result = StudentImportResultDto {
        created: 0,
        updated: 0,
        skipped: 0,
    };
    let mut seen = HashSet::new();
    for row in &request.rows {
        if let Some(student_no) = row.student_no.as_deref() {
            if !seen.insert(student_no.to_owned()) {
                result.skipped += 1;
                continue;
            }
        }
        let existing: Option<(String, Option<String>)> =
            if let Some(student_no) = row.student_no.as_deref() {
                tx.query_row(
                    "SELECT s.id,(SELECT h.class_id FROM student_class_history h
                   WHERE h.student_id=s.id AND h.left_on IS NULL)
                   FROM students s WHERE s.student_no=?1 AND s.deleted_at IS NULL",
                    params![student_no],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
            } else {
                None
            };
        if let Some((student_id, current_class)) = existing {
            if current_class.as_deref() != Some(request.class_id.as_str()) {
                result.skipped += 1;
                continue;
            }
            let before = student_snapshot(tx, &student_id)?;
            let expected_row_version = before.row_version + 1;
            update_student_row(tx, &student_id, row, now)?;
            save_undo_snapshot(
                tx,
                &request.op_id,
                &student_id,
                Some(before),
                expected_row_version,
                now,
            )?;
            result.updated += 1;
        } else {
            let student_id = random_id("student");
            insert_student(tx, &student_id, row, now)?;
            let history_id = random_id("student-history");
            tx.execute(
                "INSERT INTO student_class_history
                   (id,student_id,class_id,semester_id,enrolled_on,left_on,reason,note,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,NULL,'enroll',NULL,?6,?6)",
                params![history_id, student_id, request.class_id, request.semester_id, enrolled_on, now],
            )?;
            save_undo_snapshot(tx, &request.op_id, &student_id, None, 1, now)?;
            result.created += 1;
        }
    }
    let marker = serde_json::to_string(&result)
        .map_err(|error| DbError::Integrity(format!("无法保存导入批次结果: {error}")))?;
    tx.execute(
        "INSERT INTO undo_snapshots (id,op_id,entity,entity_id,before_json,at,undone_at,undone_by)
         VALUES (?1,?2,'student_import',?2,?3,?4,NULL,NULL)",
        params![random_id("undo"), request.op_id, marker, now],
    )?;
    write_audit(
        tx,
        AuditEntry {
            actor_teacher_id: Some(teacher_id),
            action: "student_import_commit",
            object_type: Some("class"),
            object_ref_hash: Some(&request.class_id),
            scope_type: Some("class"),
            scope_id: Some(&request.class_id),
            result: "ok",
            meta_json: Some(&format!(
                "{{\"opId\":\"{}\",\"created\":{},\"updated\":{},\"skipped\":{}}}",
                request.op_id, result.created, result.updated, result.skipped
            )),
        },
        now,
    )?;
    Ok(result)
}

pub fn undo_import(
    tx: &Transaction<'_>,
    teacher_id: &str,
    op_id: &str,
    now: &str,
) -> DbResult<usize> {
    let Some((_, undone_at)) = import_marker(tx, op_id)? else {
        return Err(DbError::NotFound("找不到该导入批次".into()));
    };
    if undone_at.is_some() {
        return Err(DbError::Conflict("该导入批次已经撤销".into()));
    }
    let mut statement = tx.prepare(
        "SELECT entity_id,before_json FROM undo_snapshots
          WHERE op_id=?1 AND entity='student' AND undone_at IS NULL ORDER BY at,id",
    )?;
    let snapshots = statement
        .query_map(params![op_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(statement);
    let mut undone = 0;
    for (student_id, json) in snapshots {
        let snapshot: UndoStudentSnapshot = serde_json::from_str(&json)
            .map_err(|error| DbError::Integrity(format!("撤销快照损坏: {error}")))?;
        let current = student_snapshot(tx, &student_id)?;
        if current.row_version != snapshot.expected_row_version || current.deleted_at.is_some() {
            return Err(DbError::Conflict(format!(
                "学生 {} 在导入后又被修改，未执行整批撤销",
                current.name
            )));
        }
        if let Some(before) = snapshot.before {
            tx.execute(
                "UPDATE students SET student_no=?2,name=?3,gender=?4,birth_year=?5,
                    guardian_name=?6,guardian_phone=?7,guardian_relation=?8,enrolled_status=?9,
                    note=?10,row_version=row_version+1,updated_at=?11,deleted_at=?12 WHERE id=?1",
                params![
                    student_id,
                    before.student_no,
                    before.name,
                    before.gender,
                    before.birth_year,
                    before.guardian_name,
                    before.guardian_phone,
                    before.guardian_relation,
                    before.enrolled_status,
                    before.note,
                    now,
                    before.deleted_at
                ],
            )?;
        } else {
            tx.execute(
                "UPDATE student_class_history
                    SET left_on=COALESCE(left_on,enrolled_on),reason=CASE WHEN left_on IS NULL THEN 'transfer_out' ELSE reason END,
                        note=CASE WHEN left_on IS NULL THEN '撤销学生导入' ELSE note END,updated_at=?2
                  WHERE student_id=?1 AND left_on IS NULL",
                params![student_id, now],
            )?;
            tx.execute(
                "UPDATE students SET deleted_at=?2,updated_at=?2,row_version=row_version+1 WHERE id=?1",
                params![student_id, now],
            )?;
        }
        undone += 1;
    }
    tx.execute(
        "UPDATE undo_snapshots SET undone_at=?2,undone_by=?3 WHERE op_id=?1 AND undone_at IS NULL",
        params![op_id, now, teacher_id],
    )?;
    write_audit(
        tx,
        AuditEntry {
            actor_teacher_id: Some(teacher_id),
            action: "student_import_undo",
            object_type: Some("op"),
            object_ref_hash: Some(op_id),
            scope_type: None,
            scope_id: None,
            result: "ok",
            meta_json: Some(&format!("{{\"undone\":{undone}}}")),
        },
        now,
    )?;
    Ok(undone)
}

fn import_marker(tx: &Transaction<'_>, op_id: &str) -> DbResult<Option<(String, Option<String>)>> {
    Ok(tx
        .query_row(
            "SELECT before_json,undone_at FROM undo_snapshots
              WHERE op_id=?1 AND entity='student_import' ORDER BY at DESC LIMIT 1",
            params![op_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn save_undo_snapshot(
    tx: &Transaction<'_>,
    op_id: &str,
    student_id: &str,
    before: Option<StudentSnapshot>,
    expected_row_version: i64,
    now: &str,
) -> DbResult<()> {
    let json = serde_json::to_string(&UndoStudentSnapshot {
        before,
        expected_row_version,
    })
    .map_err(|error| DbError::Integrity(format!("无法生成撤销快照: {error}")))?;
    tx.execute(
        "INSERT INTO undo_snapshots (id,op_id,entity,entity_id,before_json,at,undone_at,undone_by)
         VALUES (?1,?2,'student',?3,?4,?5,NULL,NULL)",
        params![random_id("undo"), op_id, student_id, json, now],
    )?;
    Ok(())
}

fn insert_student(
    tx: &Transaction<'_>,
    id: &str,
    row: &StudentImportRow,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "INSERT INTO students (id,student_no,name,gender,birth_year,guardian_name,guardian_phone,
            guardian_relation,enrolled_status,note,row_version,created_at,updated_at,deleted_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'active',?9,1,?10,?10,NULL)",
        params![
            id,
            row.student_no,
            row.name,
            row.gender,
            row.birth_year,
            row.guardian_name,
            row.guardian_phone,
            row.guardian_relation,
            row.note,
            now
        ],
    )?;
    Ok(())
}

fn update_student_row(
    tx: &Transaction<'_>,
    id: &str,
    row: &StudentImportRow,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "UPDATE students SET name=?2,gender=?3,birth_year=?4,guardian_name=?5,guardian_phone=?6,
            guardian_relation=?7,note=?8,row_version=row_version+1,updated_at=?9 WHERE id=?1",
        params![
            id,
            row.name,
            row.gender,
            row.birth_year,
            row.guardian_name,
            row.guardian_phone,
            row.guardian_relation,
            row.note,
            now
        ],
    )?;
    Ok(())
}

fn student_snapshot(connection: &Connection, id: &str) -> DbResult<StudentSnapshot> {
    Ok(connection.query_row(
        "SELECT student_no,name,gender,birth_year,guardian_name,guardian_phone,guardian_relation,
            enrolled_status,note,row_version,deleted_at FROM students WHERE id=?1",
        params![id],
        |row| {
            Ok(StudentSnapshot {
                student_no: row.get(0)?,
                name: row.get(1)?,
                gender: row.get(2)?,
                birth_year: row.get(3)?,
                guardian_name: row.get(4)?,
                guardian_phone: row.get(5)?,
                guardian_relation: row.get(6)?,
                enrolled_status: row.get(7)?,
                note: row.get(8)?,
                row_version: row.get(9)?,
                deleted_at: row.get(10)?,
            })
        },
    )?)
}

pub fn list_students(
    connection: &Connection,
    teacher_id: &str,
    class_id: Option<&str>,
    semester_id: Option<&str>,
    keyword: Option<&str>,
) -> DbResult<Vec<StudentDto>> {
    if let Some(class_id) = class_id {
        ensure_class_scope(connection, teacher_id, class_id, semester_id)?;
    }
    let pattern = keyword.map(|value| format!("%{value}%"));
    let sql = format!(
        "{STUDENT_SELECT}
         WHERE s.deleted_at IS NULL
           AND (?1 IS NULL OR EXISTS(SELECT 1 FROM student_class_history hf
                WHERE hf.student_id=s.id AND hf.class_id=?1 AND (?2 IS NULL OR hf.semester_id=?2)))
           AND (?2 IS NULL OR ?1 IS NOT NULL OR EXISTS(SELECT 1 FROM student_class_history hs
                WHERE hs.student_id=s.id AND hs.semester_id=?2))
           AND (?3 IS NULL OR s.name LIKE ?3 OR s.student_no LIKE ?3)
           AND (EXISTS(SELECT 1 FROM v_student_scope vs JOIN teaching_assignments ta ON ta.class_id=vs.class_id
                WHERE vs.student_id=s.id AND ta.teacher_id=?4 AND ta.voided_at IS NULL AND ta.status<>'ended')
            OR EXISTS(SELECT 1 FROM v_student_scope vs JOIN class_management_roles cmr ON cmr.class_id=vs.class_id
                WHERE vs.student_id=s.id AND cmr.teacher_id=?4 AND cmr.voided_at IS NULL AND cmr.status<>'ended'))
         ORDER BY s.name,s.student_no,s.id"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(
        params![class_id, semester_id, pattern, teacher_id],
        student_dto,
    )?;
    let mut students = rows.collect::<std::result::Result<Vec<_>, _>>()?;
    drop(statement);
    for student in &mut students {
        student.history = list_history_for_student(connection, &student.id)?;
    }
    Ok(students)
}

pub fn get_student(connection: &Connection, teacher_id: &str, id: &str) -> DbResult<StudentDto> {
    ensure_student_scope(connection, teacher_id, id)?;
    let mut student = connection.query_row(
        &format!("{STUDENT_SELECT} WHERE s.id=?1 AND s.deleted_at IS NULL"),
        params![id],
        student_dto,
    )?;
    student.history = list_history_for_student(connection, id)?;
    Ok(student)
}

pub fn update_student(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &StudentUpdateRequest,
    now: &str,
) -> DbResult<StudentDto> {
    ensure_student_scope(tx, teacher_id, &request.id)?;
    if let Some(gender) = request.gender.as_deref() {
        validate_gender(gender).map_err(DbError::InvalidInput)?;
    }
    if let Some(year) = request.birth_year {
        validate_birth_year(year).map_err(DbError::InvalidInput)?;
    }
    if let Some(name) = request.name.as_deref() {
        if name.trim().is_empty() {
            return Err(DbError::InvalidInput("学生姓名不能为空".into()));
        }
    }
    tx.execute(
        "UPDATE students SET student_no=CASE WHEN ?2 IS NULL THEN student_no ELSE NULLIF(?2,'') END,
            name=COALESCE(?3,name),gender=COALESCE(?4,gender),birth_year=COALESCE(?5,birth_year),
            guardian_name=CASE WHEN ?6 IS NULL THEN guardian_name ELSE NULLIF(?6,'') END,
            guardian_phone=CASE WHEN ?7 IS NULL THEN guardian_phone ELSE NULLIF(?7,'') END,
            guardian_relation=CASE WHEN ?8 IS NULL THEN guardian_relation ELSE NULLIF(?8,'') END,
            note=CASE WHEN ?9 IS NULL THEN note ELSE NULLIF(?9,'') END,
            row_version=row_version+1,updated_at=?10 WHERE id=?1 AND deleted_at IS NULL",
        params![
            request.id, request.student_no, request.name, request.gender, request.birth_year,
            request.guardian_name, request.guardian_phone, request.guardian_relation, request.note, now
        ],
    )?;
    get_student(tx, teacher_id, &request.id)
}

pub fn move_student(
    tx: &Transaction<'_>,
    teacher_id: &str,
    student_id: &str,
    to_class_id: &str,
    semester_id: &str,
    reason: &str,
    now: &str,
) -> DbResult<StudentMoveDto> {
    ensure_student_scope(tx, teacher_id, student_id)?;
    ensure_class_scope(tx, teacher_id, to_class_id, Some(semester_id))?;
    let (semester_start, semester_end) = validate_class_semester(tx, to_class_id, semester_id)?;
    let current = tx
        .query_row(
            "SELECT id,class_id,enrolled_on FROM student_class_history
              WHERE student_id=?1 AND left_on IS NULL",
            params![student_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| DbError::Conflict("学生没有可转出的在读班级".into()))?;
    if current.1 == to_class_id {
        return Err(DbError::Conflict("学生已经在目标班级".into()));
    }
    if semester_start < current.2 || semester_start > semester_end {
        return Err(DbError::InvalidInput(
            "目标学期开始日期早于当前入学日期，无法保留正确的历史时间线".into(),
        ));
    }
    tx.execute(
        "UPDATE student_class_history SET left_on=?2,reason='transfer_out',note=?3,updated_at=?4
          WHERE id=?1",
        params![current.0, semester_start, reason, now],
    )?;
    let history_id = random_id("student-history");
    tx.execute(
        "INSERT INTO student_class_history
           (id,student_id,class_id,semester_id,enrolled_on,left_on,reason,note,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,NULL,'transfer_in',?6,?7,?7)",
        params![history_id, student_id, to_class_id, semester_id, semester_start, reason, now],
    )?;
    tx.execute(
        "UPDATE students SET enrolled_status='active',updated_at=?2,row_version=row_version+1 WHERE id=?1",
        params![student_id, now],
    )?;
    Ok(StudentMoveDto { history_id })
}

pub fn graduate_students(
    tx: &Transaction<'_>,
    teacher_id: &str,
    class_id: &str,
    semester_id: &str,
    now: &str,
) -> DbResult<usize> {
    ensure_class_scope(tx, teacher_id, class_id, Some(semester_id))?;
    let (_, semester_end) = validate_class_semester(tx, class_id, semester_id)?;
    let mut statement = tx.prepare(
        "SELECT id,student_id FROM student_class_history
          WHERE class_id=?1 AND semester_id=?2 AND left_on IS NULL AND enrolled_on<=?3",
    )?;
    let rows = statement
        .query_map(params![class_id, semester_id, semester_end], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(statement);
    for (history_id, student_id) in &rows {
        tx.execute(
            "UPDATE student_class_history SET left_on=?2,reason='graduate',updated_at=?3 WHERE id=?1",
            params![history_id, semester_end, now],
        )?;
        tx.execute(
            "UPDATE students SET enrolled_status='graduated',updated_at=?2,row_version=row_version+1 WHERE id=?1",
            params![student_id, now],
        )?;
    }
    Ok(rows.len())
}

fn student_dto(row: &Row<'_>) -> rusqlite::Result<StudentDto> {
    Ok(StudentDto {
        id: row.get(0)?,
        student_no: row.get(1)?,
        name: row.get(2)?,
        gender: row.get(3)?,
        birth_year: row.get(4)?,
        guardian_name: row.get(5)?,
        guardian_phone: row.get(6)?,
        guardian_relation: row.get(7)?,
        enrolled_status: row.get(8)?,
        note: row.get(9)?,
        row_version: row.get(10)?,
        current_class_id: row.get(11)?,
        current_class_name: row.get(12)?,
        current_semester_id: row.get(13)?,
        updated_at: row.get(14)?,
        history: Vec::new(),
    })
}

fn list_history_for_student(
    connection: &Connection,
    student_id: &str,
) -> DbResult<Vec<StudentClassHistoryDto>> {
    let mut statement = connection.prepare(
        "SELECT h.id,h.class_id,c.name,h.semester_id,s.name,h.enrolled_on,h.left_on,h.reason,h.note
           FROM student_class_history h JOIN classes c ON c.id=h.class_id
           JOIN semesters s ON s.id=h.semester_id WHERE h.student_id=?1
          ORDER BY h.enrolled_on DESC,h.rowid DESC",
    )?;
    let rows = statement.query_map(params![student_id], |row| {
        Ok(StudentClassHistoryDto {
            id: row.get(0)?,
            class_id: row.get(1)?,
            class_name: row.get(2)?,
            semester_id: row.get(3)?,
            semester_name: row.get(4)?,
            enrolled_on: row.get(5)?,
            left_on: row.get(6)?,
            reason: row.get(7)?,
            note: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn parse_import(raw_text: &str) -> DbResult<(Vec<StudentImportRow>, Vec<StudentImportIssue>)> {
    if raw_text.trim().is_empty() {
        return Err(DbError::InvalidInput("导入内容不能为空".into()));
    }
    if raw_text.len() > 2_000_000 {
        return Err(DbError::InvalidInput("单次导入内容不能超过 2 MB".into()));
    }
    let delimiter = if raw_text.contains('\t') && !raw_text.contains(',') {
        b'\t'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(raw_text.as_bytes());
    let records = reader
        .records()
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| DbError::InvalidInput(format!("CSV/表格文本解析失败: {error}")))?;
    if records.len() > 2001 {
        return Err(DbError::InvalidInput("单次最多导入 2000 名学生".into()));
    }
    let first_is_header = records.first().is_some_and(|record| {
        record.iter().any(|value| {
            matches!(
                value.trim().trim_start_matches('\u{feff}'),
                "姓名" | "name" | "student_name"
            )
        })
    });
    let headers: Vec<String> = if first_is_header {
        records[0]
            .iter()
            .map(|value| {
                value
                    .trim()
                    .trim_start_matches('\u{feff}')
                    .to_ascii_lowercase()
            })
            .collect()
    } else {
        [
            "student_no",
            "name",
            "gender",
            "birth_year",
            "guardian_name",
            "guardian_phone",
            "guardian_relation",
            "note",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    };
    let start = usize::from(first_is_header);
    let mut parsed = Vec::new();
    let mut invalid = Vec::new();
    for (index, record) in records.iter().enumerate().skip(start) {
        if record.iter().all(|value| value.trim().is_empty()) {
            continue;
        }
        let row_number = index + 1;
        let fields: HashMap<&str, &str> = headers
            .iter()
            .enumerate()
            .filter_map(|(column, header)| {
                let key = match header.as_str() {
                    "学号" | "student_no" | "studentno" | "no" => "student_no",
                    "姓名" | "name" | "student_name" => "name",
                    "性别" | "gender" | "sex" => "gender",
                    "出生年份" | "birth_year" | "birthyear" => "birth_year",
                    "家长姓名" | "监护人" | "guardian_name" => "guardian_name",
                    "家长电话" | "监护人电话" | "guardian_phone" => "guardian_phone",
                    "与家长关系" | "家长关系" | "guardian_relation" => "guardian_relation",
                    "备注" | "note" => "note",
                    _ => return None,
                };
                Some((key, record.get(column).map(str::trim).unwrap_or("")))
            })
            .collect();
        let value = |key: &str| fields.get(key).copied().unwrap_or("").trim();
        let name = value("name");
        let student_no = nonempty(value("student_no"));
        if name.is_empty() {
            invalid.push(issue(row_number, student_no, None, "姓名不能为空"));
            continue;
        }
        if name.chars().count() > 60 {
            invalid.push(issue(
                row_number,
                student_no,
                Some(name),
                "姓名不能超过 60 个字符",
            ));
            continue;
        }
        let gender = match value("gender") {
            "" | "未知" | "unknown" => "unknown",
            "男" | "male" | "m" => "male",
            "女" | "female" | "f" => "female",
            _ => {
                invalid.push(issue(
                    row_number,
                    student_no,
                    Some(name),
                    "性别只能为男、女或未知",
                ));
                continue;
            }
        };
        let birth_year = if value("birth_year").is_empty() {
            None
        } else {
            match value("birth_year").parse::<i64>() {
                Ok(year) if (1990..=2035).contains(&year) => Some(year),
                _ => {
                    invalid.push(issue(
                        row_number,
                        student_no,
                        Some(name),
                        "出生年份必须是 1990 至 2035 的整数",
                    ));
                    continue;
                }
            }
        };
        parsed.push(StudentImportRow {
            row_number,
            student_no: student_no.map(str::to_owned),
            name: name.to_owned(),
            gender: gender.to_owned(),
            birth_year,
            guardian_name: nonempty(value("guardian_name")).map(str::to_owned),
            guardian_phone: nonempty(value("guardian_phone")).map(str::to_owned),
            guardian_relation: nonempty(value("guardian_relation")).map(str::to_owned),
            note: nonempty(value("note")).map(str::to_owned),
        });
    }
    Ok((parsed, invalid))
}

fn nonempty(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}

fn issue(
    row_number: usize,
    student_no: Option<&str>,
    name: Option<&str>,
    reason: &str,
) -> StudentImportIssue {
    StudentImportIssue {
        row_number,
        student_no: student_no.map(str::to_owned),
        name: name.map(str::to_owned),
        reason: reason.to_owned(),
    }
}

fn validate_gender(value: &str) -> std::result::Result<(), String> {
    if matches!(value, "male" | "female" | "unknown") {
        Ok(())
    } else {
        Err("性别必须为 male、female 或 unknown".into())
    }
}

fn validate_birth_year(value: i64) -> std::result::Result<(), String> {
    if (1990..=2035).contains(&value) {
        Ok(())
    } else {
        Err("出生年份必须在 1990 至 2035 之间".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headers_quotes_and_invalid_rows_without_writing() {
        let raw = "学号,姓名,性别,出生年份,备注\n001,张三,男,2011,\"含,逗号\"\n002,,女,2012,\n003,李四,其他,2012,";
        let (rows, invalid) = parse_import(raw).expect("parse");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].note.as_deref(), Some("含,逗号"));
        assert_eq!(invalid.len(), 2);
    }

    #[test]
    fn accepts_headerless_spreadsheet_rows() {
        let (rows, invalid) = parse_import("001\t张三\t男\t2011").expect("parse");
        assert_eq!(rows.len(), 1);
        assert!(invalid.is_empty());
        assert_eq!(rows[0].student_no.as_deref(), Some("001"));
    }
}
