use crate::db::{DbError, DbResult, RiskInfo};
use crate::services::contracts::{
    QuickNoteDto, QuickNoteListRequest, QuickNoteUpsertRequest, ScheduleAdjustmentHistoryDto,
    ScheduleAdjustmentListRequest, ScheduleAdjustmentDto, ScheduleAdjustmentRequest,
    ScheduleBulkResultDto, ScheduleOccurrenceDto, ScheduleOccurrenceListRequest,
    ScheduleSeriesCreateRequest, ScheduleSeriesUpdateRequest, ScheduleUpsertRequest, WorkflowDto,
    WorkflowHistoryDto, WorkflowUpsertRequest,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

// ---------- 课程安排（基础周课表 + 特殊日期统一为一行实例） ----------

const SO_COLUMNS: &str =
    "s.id,s.semester_id,s.class_id,s.subject_id,s.teacher_id,s.lesson_id,s.occurrence_date,s.slot,
     s.start_time,s.end_time,s.room,s.is_recurring,s.weekday,s.status,s.notes,s.row_version,
     s.created_at,s.updated_at,
     (SELECT c.name FROM classes c WHERE c.id=s.class_id),
     (SELECT sub.name FROM subjects sub WHERE sub.id=s.subject_id),
     (SELECT t.name FROM teachers t WHERE t.id=s.teacher_id),
     (SELECT l.title FROM lessons l WHERE l.id=s.lesson_id)";

fn occurrence_row(row: &Row<'_>) -> rusqlite::Result<ScheduleOccurrenceDto> {
    Ok(ScheduleOccurrenceDto {
        id: row.get(0)?,
        semester_id: row.get(1)?,
        class_id: row.get(2)?,
        subject_id: row.get(3)?,
        teacher_id: row.get(4)?,
        lesson_id: row.get(5)?,
        occurrence_date: row.get(6)?,
        slot: row.get(7)?,
        start_time: row.get(8)?,
        end_time: row.get(9)?,
        room: row.get(10)?,
        is_recurring: row.get::<_, i64>(11)? == 1,
        weekday: row.get(12)?,
        status: row.get(13)?,
        notes: row.get(14)?,
        row_version: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
        class_name: row.get(18)?,
        subject_name: row.get(19)?,
        teacher_name: row.get(20)?,
        lesson_title: row.get(21)?,
    })
}

fn occurrence_by_id(connection: &Connection, id: &str) -> DbResult<ScheduleOccurrenceDto> {
    connection
        .query_row(
            &format!("SELECT {SO_COLUMNS} FROM schedule_occurrences s WHERE s.id=?1 AND s.deleted_at IS NULL"),
            params![id],
            occurrence_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("课程安排不存在".into()),
            other => other.into(),
        })
}

/// 读取一个日期范围内的课程。
///
/// 课程表是教师个人的工作安排：只要是自己排的课全部可见，不按任教 / 班主任关系过滤。
/// （`only_my_classes` 字段保留在契约里以兼容旧调用方，现在不再影响结果。）
pub fn list_occurrences(
    connection: &Connection,
    teacher_id: &str,
    request: &ScheduleOccurrenceListRequest,
) -> DbResult<Vec<ScheduleOccurrenceDto>> {
    let scope_filter = "AND s.teacher_id=?1";
    let mut statement = connection.prepare(&format!(
        "SELECT {SO_COLUMNS}
           FROM schedule_occurrences s
          WHERE s.deleted_at IS NULL
            {scope_filter}
            AND (?2 IS NULL OR s.occurrence_date>=?2)
            AND (?3 IS NULL OR s.occurrence_date<=?3)
            AND (?4 IS NULL OR s.semester_id=?4)
            AND (?5 IS NULL OR s.class_id=?5)
            AND (?6 = 1 OR s.status<>'cancelled')
          ORDER BY s.occurrence_date, s.slot
          LIMIT 400"
    ))?;
    let rows = statement.query_map(
        params![
            teacher_id,
            request.from_date.as_deref().filter(|v| !v.trim().is_empty()),
            request.to_date.as_deref().filter(|v| !v.trim().is_empty()),
            request.semester_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.include_cancelled.unwrap_or(false) as i64,
        ],
        occurrence_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 单条排课（临时调课/补课直接建非 recurring 实例行）。
pub fn upsert_occurrence(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleUpsertRequest,
    now: &str,
) -> DbResult<ScheduleOccurrenceDto> {
    if !(1..=12).contains(&request.slot) {
        return Err(DbError::InvalidInput("节次必须在 1-12 之间".into()));
    }
    if request.occurrence_date.len() != 10 || request.occurrence_date.as_bytes().get(4) != Some(&b'-') {
        return Err(DbError::InvalidInput("上课日期必须是 YYYY-MM-DD".into()));
    }
    let semester_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM semesters WHERE id=?1)",
        params![request.semester_id],
        |row| row.get(0),
    )?;
    if !semester_exists {
        return Err(DbError::NotFound("所选学期不存在".into()));
    }
    if let Some(class_id) = request.class_id.as_deref().filter(|v| !v.trim().is_empty()) {
        ensure_class_usable(tx, class_id, &request.semester_id)?;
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
    let is_recurring = request.is_recurring.unwrap_or(false);
    let weekday: Option<i64> = if is_recurring {
        Some(
            request
                .weekday
                .filter(|w| (1..=7).contains(w))
                .ok_or_else(|| DbError::InvalidInput("固定周课必须指定星期（1=周一…7=周日）".to_string()))?,
        )
    } else {
        request.weekday.filter(|w| (1..=7).contains(w))
    };

    let Some(id) = request.id.as_deref().filter(|v| !v.trim().is_empty()) else {
        // 唯一槽位检查（cancelled 行除外）
        let conflict: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schedule_occurrences
                  WHERE semester_id=?1 AND occurrence_date=?2 AND slot=?3
                    AND deleted_at IS NULL AND status<>'cancelled')",
                params![request.semester_id, request.occurrence_date, request.slot],
                |row| row.get(0),
            )?;
        if conflict {
            return Err(DbError::Conflict(
                "该日期该节次已有课程安排；如需改动请使用调课，或先取消原课程".into(),
            ));
        }
        let new_id = random_id("sched");
        tx.execute(
            "INSERT INTO schedule_occurrences
               (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,
                start_time,end_time,room,is_recurring,weekday,status,notes,row_version,created_at,updated_at,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'scheduled',?14,1,?15,?15,NULL)",
            params![
                new_id,
                request.semester_id,
                request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.subject_id.as_deref().filter(|v| !v.trim().is_empty()),
                teacher_id,
                request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
                request.occurrence_date,
                request.slot,
                request.start_time.as_deref().filter(|v| !v.trim().is_empty()),
                request.end_time.as_deref().filter(|v| !v.trim().is_empty()),
                request.room.as_deref().filter(|v| !v.trim().is_empty()),
                is_recurring as i64,
                weekday,
                request.notes.as_deref().filter(|v| !v.trim().is_empty()),
                now
            ],
        )?;
        return occurrence_by_id(tx, &new_id);
    };

    let changed = tx.execute(
        "UPDATE schedule_occurrences
            SET class_id=?2, subject_id=?3, lesson_id=?4, start_time=?5, end_time=?6, room=?7,
                notes=?8, updated_at=?9, row_version=row_version+1
          WHERE id=?1 AND teacher_id=?10 AND deleted_at IS NULL AND status<>'done'",
        params![
            id,
            request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.subject_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.start_time.as_deref().filter(|v| !v.trim().is_empty()),
            request.end_time.as_deref().filter(|v| !v.trim().is_empty()),
            request.room.as_deref().filter(|v| !v.trim().is_empty()),
            request.notes.as_deref().filter(|v| !v.trim().is_empty()),
            now,
            teacher_id
        ],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("课程安排不存在、已完成或不是你安排的".into()));
    }
    occurrence_by_id(tx, id)
}

/// 调课/代课/停课/补课/换教室：登记 adjustment 审计行，并把原实例行同步到目标状态。
/// 原基础周课行永不删除——停课行保留（status='cancelled'），补课生成新行。
pub fn apply_adjustment(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleAdjustmentRequest,
    now: &str,
) -> DbResult<ScheduleAdjustmentDto> {
    if request.reason.trim().chars().count() < 2 {
        return Err(DbError::InvalidInput("调课原因至少 2 个字".into()));
    }
    let occurrence = request.occurrence_id.trim().to_owned();
    if occurrence.is_empty() {
        return Err(DbError::InvalidInput("请指定要调整的课程".into()));
    }
    let original = occurrence_by_id(tx, &occurrence)?;
    if !matches!(
        request.adjustment_kind.as_str(),
        "reschedule" | "substitute" | "cancel" | "makeup" | "room_change"
    ) {
        return Err(DbError::InvalidInput("调整类型不合法".into()));
    }

    match request.adjustment_kind.as_str() {
        "cancel" => {
            tx.execute(
                "UPDATE schedule_occurrences SET status='cancelled', notes=COALESCE(notes,'')||?2,
                        updated_at=?3, row_version=row_version+1 WHERE id=?1",
                params![occurrence, format!("；已停课：{}", request.reason.trim()), now],
            )?;
        }
        "room_change" => {
            let new_room = request
                .new_room
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| DbError::InvalidInput("换教室必须填写新教室".to_string()))?;
            tx.execute(
                "UPDATE schedule_occurrences SET room=?2, updated_at=?3, row_version=row_version+1 WHERE id=?1",
                params![occurrence, new_room, now],
            )?;
        }
        "substitute" => {
            let sub = request
                .substitute_teacher_id
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| DbError::InvalidInput("代课必须指定代课教师".to_string()))?;
            let teacher_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM teachers WHERE id=?1 AND deleted_at IS NULL)",
                params![sub],
                |row| row.get(0),
            )?;
            if !teacher_exists {
                return Err(DbError::NotFound("代课教师不存在".into()));
            }
            tx.execute(
                "UPDATE schedule_occurrences SET teacher_id=?2, updated_at=?3, row_version=row_version+1 WHERE id=?1",
                params![occurrence, sub, now],
            )?;
        }
        "reschedule" => {
            let target_date = request
                .target_date
                .as_deref()
                .filter(|v| v.len() == 10)
                .ok_or_else(|| DbError::InvalidInput("调课必须提供新日期 YYYY-MM-DD".to_string()))?;
            let target_slot = request.target_slot.filter(|s| (1..=12).contains(s)).unwrap_or(original.slot);
            // 调课目标时段不能压在别的课上（自身除外；停课行不占唯一槽）。
            let occupied: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM schedule_occurrences
                  WHERE semester_id=?1 AND occurrence_date=?2 AND slot=?3 AND id<>?4
                    AND deleted_at IS NULL AND status<>'cancelled')",
                params![original.semester_id, target_date, target_slot, occurrence],
                |row| row.get(0),
            )?;
            if occupied {
                return Err(DbError::Conflict("调课目标时段已有其他课程".into()));
            }
            tx.execute(
                "UPDATE schedule_occurrences SET occurrence_date=?2, slot=?3, status='scheduled',
                        updated_at=?4, row_version=row_version+1 WHERE id=?1",
                params![occurrence, target_date, target_slot, now],
            )?;
        }
        "makeup" => {
            let target_date = request
                .target_date
                .as_deref()
                .filter(|v| v.len() == 10)
                .ok_or_else(|| DbError::InvalidInput("补课必须提供新日期 YYYY-MM-DD".to_string()))?;
            let target_slot = request.target_slot.filter(|s| (1..=12).contains(s)).unwrap_or(original.slot);
            let conflict: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM schedule_occurrences
                      WHERE semester_id=?1 AND occurrence_date=?2 AND slot=?3
                        AND deleted_at IS NULL AND status<>'cancelled')",
                    params![original.semester_id, target_date, target_slot],
                    |row| row.get(0),
                )?;
            if conflict {
                return Err(DbError::Conflict("补课目标时段已有其他课程".into()));
            }
            let new_id = random_id("sched");
            tx.execute(
                "INSERT INTO schedule_occurrences
                   (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,
                    start_time,end_time,room,is_recurring,weekday,status,notes,row_version,created_at,updated_at,deleted_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,0,NULL,'scheduled',?12,1,?13,?13,NULL)",
                params![
                    new_id,
                    original.semester_id,
                    original.class_id,
                    original.subject_id,
                    original.teacher_id,
                    original.lesson_id,
                    target_date,
                    target_slot,
                    original.start_time,
                    original.end_time,
                    original.room,
                    format!("补课（原课 {}）：{}", occurrence, request.reason.trim()),
                    now
                ],
            )?;
        }
        _ => unreachable!(),
    }

    let id = random_id("sched-adj");
    tx.execute(
        "INSERT INTO schedule_adjustments
           (id,occurrence_id,adjustment_kind,target_date,target_slot,substitute_teacher_id,new_room,
            reason,applied_at,applied_by,reverted_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,NULL)",
        params![
            id,
            occurrence,
            request.adjustment_kind,
            request.target_date.as_deref().filter(|v| !v.trim().is_empty()),
            request.target_slot,
            request.substitute_teacher_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.new_room.as_deref().filter(|v| !v.trim().is_empty()),
            request.reason.trim(),
            now,
            teacher_id
        ],
    )?;
    let dto = tx
        .query_row(
            "SELECT id,occurrence_id,adjustment_kind,target_date,target_slot,substitute_teacher_id,new_room,reason,applied_at,applied_by
               FROM schedule_adjustments WHERE id=?1",
            params![id],
            |row| {
                Ok(ScheduleAdjustmentDto {
                    id: row.get(0)?,
                    occurrence_id: row.get(1)?,
                    adjustment_kind: row.get(2)?,
                    target_date: row.get(3)?,
                    target_slot: row.get(4)?,
                    substitute_teacher_id: row.get(5)?,
                    new_room: row.get(6)?,
                    reason: row.get(7)?,
                    applied_at: row.get(8)?,
                    applied_by: row.get(9)?,
                })
            },
        )
        .map_err(DbError::from)?;
    Ok(dto)
}

// ---------- 随手记录 ----------

const QN_COLUMNS: &str =
    "n.id,n.teacher_id,n.content,n.category,n.occurred_at,n.class_id,n.student_id,n.lesson_id,
     n.occurrence_id,n.task_id,n.row_version,n.created_at,n.updated_at,
     (SELECT c.name FROM classes c WHERE c.id=n.class_id)";

fn note_row(row: &Row<'_>) -> rusqlite::Result<QuickNoteDto> {
    Ok(QuickNoteDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        content: row.get(2)?,
        category: row.get(3)?,
        occurred_at: row.get(4)?,
        class_id: row.get(5)?,
        student_id: row.get(6)?,
        lesson_id: row.get(7)?,
        occurrence_id: row.get(8)?,
        task_id: row.get(9)?,
        row_version: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        class_name: row.get(13)?,
    })
}

pub fn list_quick_notes(
    connection: &Connection,
    teacher_id: &str,
    request: &QuickNoteListRequest,
) -> DbResult<Vec<QuickNoteDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {QN_COLUMNS} FROM quick_notes n
          WHERE n.teacher_id=?1 AND n.deleted_at IS NULL
            AND (?2 IS NULL OR n.category=?2)
            AND (?3 IS NULL OR n.lesson_id=?3)
            AND (?4 IS NULL OR n.occurrence_id=?4)
          ORDER BY n.occurred_at DESC LIMIT ?5"
    ))?;
    let limit = request.limit.unwrap_or(100).clamp(1, 500);
    let rows = statement.query_map(
        params![
            teacher_id,
            request.category.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.occurrence_id.as_deref().filter(|v| !v.trim().is_empty()),
            limit
        ],
        note_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn upsert_quick_note(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &QuickNoteUpsertRequest,
    now: &str,
) -> DbResult<QuickNoteDto> {
    if request.content.trim().is_empty() {
        return Err(DbError::InvalidInput("随手记内容不能为空".into()));
    }
    if request.content.chars().count() > 10_000 {
        return Err(DbError::InvalidInput("随手记内容过长（上限 1 万字）".to_string()));
    }
    let category = request
        .category
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("inbox");
    if !matches!(
        category,
        "inbox" | "class_observation" | "student_note" | "idea" | "todo" | "teaching"
    ) {
        return Err(DbError::InvalidInput("随手记分类不合法".into()));
    }
    let occurred_at = request
        .occurred_at
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(now);

    if let Some(id) = request.id.as_deref().filter(|v| !v.trim().is_empty()) {
        let changed = tx.execute(
            "UPDATE quick_notes SET content=?2, category=?3, updated_at=?4, row_version=row_version+1
              WHERE id=?1 AND teacher_id=?5 AND deleted_at IS NULL",
            params![id, request.content.trim(), category, now, teacher_id],
        )?;
        if changed != 1 {
            return Err(DbError::NotFound("随手记不存在".into()));
        }
        return tx
            .query_row(
                &format!("SELECT {QN_COLUMNS} FROM quick_notes n WHERE n.id=?1"),
                params![id],
                note_row,
            )
            .map_err(Into::into);
    }

    let new_id = random_id("note");
    tx.execute(
        "INSERT INTO quick_notes
           (id,teacher_id,content,category,occurred_at,class_id,student_id,lesson_id,occurrence_id,task_id,
            row_version,created_at,updated_at,deleted_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,?11,?11,NULL)",
        params![
            new_id,
            teacher_id,
            request.content.trim(),
            category,
            occurred_at,
            request.class_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.student_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.occurrence_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.task_id.as_deref().filter(|v| !v.trim().is_empty()),
            now
        ],
    )?;
    tx.query_row(
        &format!("SELECT {QN_COLUMNS} FROM quick_notes n WHERE n.id=?1"),
        params![new_id],
        note_row,
    )
    .map_err(Into::into)
}

/// 归属转换：inbox → 目标分类/课程/任务。不删除内容，只改归属。
pub fn categorize_quick_note(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    category: &str,
    lesson_id: Option<&str>,
    task_id: Option<&str>,
    now: &str,
) -> DbResult<QuickNoteDto> {
    if !matches!(
        category,
        "inbox" | "class_observation" | "student_note" | "idea" | "todo" | "teaching"
    ) {
        return Err(DbError::InvalidInput("随手记分类不合法".into()));
    }
    let changed = tx.execute(
        "UPDATE quick_notes SET category=?2, lesson_id=COALESCE(?3,lesson_id),
                task_id=COALESCE(?4,task_id), updated_at=?5, row_version=row_version+1
          WHERE id=?1 AND teacher_id=?6 AND deleted_at IS NULL",
        params![id, category, lesson_id, task_id, now, teacher_id],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("随手记不存在".into()));
    }
    tx.query_row(
        &format!("SELECT {QN_COLUMNS} FROM quick_notes n WHERE n.id=?1"),
        params![id],
        note_row,
    )
    .map_err(Into::into)
}

// ---------- 单节课工作流（快照式 append） ----------

const WF_COLUMNS: &str =
    "w.id,w.occurrence_id,w.lesson_id,w.stage,w.workflow_version,w.content_json,w.captured_at,w.captured_by";

fn workflow_row(row: &Row<'_>) -> rusqlite::Result<WorkflowDto> {
    let content_json: String = row.get(5)?;
    Ok(WorkflowDto {
        id: row.get(0)?,
        occurrence_id: row.get(1)?,
        lesson_id: row.get(2)?,
        stage: row.get(3)?,
        workflow_version: row.get(4)?,
        content: serde_json::from_str(&content_json)
            .map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    5,
                    rusqlite::types::Type::Text,
                    format!("工作流内容不是合法 JSON: {error}").into(),
                )
            })?,
        captured_at: row.get(6)?,
    })
}

/// 上一次课程工作流（教学连续性）：同一班级 + 同一学科，当前课程之前最近的 done 课程的工作流。
pub fn previous_workflow(
    connection: &Connection,
    occurrence_id: &str,
) -> DbResult<Option<WorkflowDto>> {
    let context: Option<(Option<String>, Option<String>)> = connection
        .query_row(
            "SELECT class_id, subject_id FROM schedule_occurrences WHERE id=?1",
            params![occurrence_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (class_id, subject_id) = match context {
        Some(pair) => pair,
        None => return Ok(None),
    };
    let Some(class_id) = class_id else {
        return Ok(None);
    };
    let previous = connection
        .query_row(
            "SELECT s.id FROM schedule_occurrences s
              WHERE s.class_id=?1 AND (?2 IS NULL OR s.subject_id=?2)
                AND s.status='done' AND s.deleted_at IS NULL
                AND (s.occurrence_date < (SELECT occurrence_date FROM schedule_occurrences WHERE id=?3)
                     OR (s.occurrence_date = (SELECT occurrence_date FROM schedule_occurrences WHERE id=?3)
                         AND s.slot < (SELECT slot FROM schedule_occurrences WHERE id=?3)))
              ORDER BY s.occurrence_date DESC, s.slot DESC LIMIT 1",
            params![class_id, subject_id, occurrence_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    let Some(previous_id) = previous else {
        return Ok(None);
    };
    connection
        .query_row(
            &format!("SELECT {WF_COLUMNS} FROM lesson_workflows w
                       WHERE w.occurrence_id=?1 AND w.stage='post'
                       ORDER BY w.workflow_version DESC LIMIT 1"),
            params![previous_id],
            workflow_row,
        )
        .optional()
        .map_err(Into::into)
}

pub fn list_workflows(
    connection: &Connection,
    occurrence_id: &str,
) -> DbResult<Vec<WorkflowDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {WF_COLUMNS} FROM lesson_workflows w
          WHERE w.occurrence_id=?1 ORDER BY w.stage, w.workflow_version DESC"
    ))?;
    let rows = statement.query_map(params![occurrence_id], workflow_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 保存工作流阶段内容。同一阶段重复保存 → 新版本（历史保留）。
pub fn save_workflow(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &WorkflowUpsertRequest,
    now: &str,
) -> DbResult<WorkflowDto> {
    if !matches!(request.stage.as_str(), "pre" | "during" | "post") {
        return Err(DbError::InvalidInput("工作流阶段只能是 pre/during/post".into()));
    }
    let content = request
        .content
        .as_object()
        .ok_or_else(|| DbError::InvalidInput("工作流内容必须是 JSON 对象".to_string()))?;
    let content_json = serde_json::to_string(content)
        .map_err(|error| DbError::Integrity(format!("工作流内容序列化失败: {error}")))?;
    if content_json.len() > 262_144 {
        return Err(DbError::InvalidInput("工作流内容超过 256KB 上限".to_string()));
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM schedule_occurrences WHERE id=?1 AND deleted_at IS NULL)",
        params![request.occurrence_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("课程安排不存在".into()));
    }
    let version_no: i64 = tx.query_row(
        "SELECT COALESCE(MAX(workflow_version),0)+1 FROM lesson_workflows
          WHERE occurrence_id=?1 AND stage=?2",
        params![request.occurrence_id, request.stage],
        |row| row.get(0),
    )?;
    let id = random_id("workflow");
    tx.execute(
        "INSERT INTO lesson_workflows
           (id,occurrence_id,lesson_id,stage,workflow_version,content_json,captured_at,captured_by)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            id,
            request.occurrence_id,
            request.lesson_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.stage,
            version_no,
            content_json,
            now,
            teacher_id
        ],
    )?;
    // 课后整理自动把课程标记为已完成。
    if request.stage == "post" {
        tx.execute(
            "UPDATE schedule_occurrences SET status='done', updated_at=?2, row_version=row_version+1
              WHERE id=?1 AND status IN ('scheduled','ready','ongoing')",
            params![request.occurrence_id, now],
        )?;
    }
    tx.query_row(
        &format!("SELECT {WF_COLUMNS} FROM lesson_workflows w WHERE w.id=?1"),
        params![id],
        workflow_row,
    )
    .map_err(Into::into)
}

// ---------- 今日概览 ----------

pub struct TodayOverview {
    pub today: String,
    pub weekday: i64,
    pub course_count: i64,
    pub unscheduled_preps: i64,
    pub overdue_tasks: i64,
    pub todo_today: i64,
}

pub fn today_overview(
    connection: &Connection,
    teacher_id: &str,
    today: &str,
) -> DbResult<TodayOverview> {
    let weekday: i64 = connection.query_row(
        "SELECT ((CAST(strftime('%w', ?1) AS INTEGER) + 6) % 7) + 1",
        params![today],
        |row| row.get(0),
    )?;
    let course_count: i64 = connection.query_row(
        "SELECT count(*) FROM schedule_occurrences s
          WHERE s.occurrence_date=?1 AND s.deleted_at IS NULL AND s.status<>'cancelled'
            AND s.teacher_id=?2",
        params![today, teacher_id],
        |row| row.get(0),
    )?;
    let unscheduled_preps: i64 = connection.query_row(
        "SELECT count(*) FROM schedule_occurrences s
          WHERE s.occurrence_date=?1 AND s.deleted_at IS NULL AND s.status IN ('scheduled','ongoing')
            AND s.teacher_id=?2 AND s.lesson_id IS NULL",
        params![today, teacher_id],
        |row| row.get(0),
    )?;
    let overdue_tasks: i64 = connection.query_row(
        "SELECT count(*) FROM admin_tasks t
          WHERE t.created_by=?1 AND t.deleted_at IS NULL AND t.archived_at IS NULL
            AND t.status IN ('todo','doing','blocked')
            AND t.due_at IS NOT NULL AND t.due_at < ?2",
        params![teacher_id, today],
        |row| row.get(0),
    )?;
    let todo_today: i64 = connection.query_row(
        "SELECT count(*) FROM admin_tasks t
          WHERE t.created_by=?1 AND t.deleted_at IS NULL AND t.archived_at IS NULL
            AND t.status IN ('todo','doing')
            AND (t.due_at=?2 OR t.due_at IS NULL)",
        params![teacher_id, today],
        |row| row.get(0),
    )?;
    Ok(TodayOverview {
        today: today.to_owned(),
        weekday,
        course_count,
        unscheduled_preps,
        overdue_tasks,
        todo_today,
    })
}

// 引用校验辅助（供 service 层建任务时确认 source_ref 有效）
pub fn occurrence_exists(connection: &Connection, id: &str) -> DbResult<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM schedule_occurrences WHERE id=?1 AND deleted_at IS NULL)",
        params![id],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

// ---------- 第二阶段：固定课程（系列）/ 删除 / 调整历史 / 同教案授课记录 ----------

/// YYYY-MM-DD → 自 1970-01-01 的天数；格式不合法返回 None。
pub(crate) fn ymd_to_days(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = value[0..4].parse().ok()?;
    let month: i64 = value[5..7].parse().ok()?;
    let day: i64 = value[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let adjusted = if month <= 2 { year - 1 } else { year };
    let era = adjusted.div_euclid(400);
    let year_of_era = adjusted - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

pub(crate) fn days_to_ymd(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

/// 1=周一 … 7=周日。
pub(crate) fn weekday_of_days(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 1
}

fn clean<'a>(value: &'a Option<String>) -> Option<&'a str> {
    value.as_deref().map(str::trim).filter(|text| !text.is_empty())
}

fn semester_range(tx: &Connection, semester_id: &str) -> DbResult<(String, String)> {
    tx.query_row(
        "SELECT start_date,end_date FROM semesters WHERE id=?1",
        params![semester_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| DbError::NotFound("所选学期不存在".into()))
}

/// 班级须属于该学期所在学年且本人有任教/管理关系；教案须存在。
/// 班级数据校验（不是权限校验）：班级档案必须存在、未删除、在读，且与学期属于同一学年。
/// 教师是否为该班班主任、是否有任教关系，不影响排课。
fn ensure_class_usable(tx: &Connection, class_id: &str, semester_id: &str) -> DbResult<()> {
    let class: Option<(String, String)> = tx
        .query_row(
            "SELECT academic_year_id,status FROM classes WHERE id=?1 AND deleted_at IS NULL",
            params![class_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((academic_year_id, status)) = class else {
        return Err(DbError::NotFound(
            "班级档案不存在，请先在「教师与班级」建立班级".into(),
        ));
    };
    if status != "active" {
        return Err(DbError::InvalidInput(
            "该班级已毕业或停用，不能再排课".into(),
        ));
    }
    let same_year: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM semesters WHERE id=?1 AND academic_year_id=?2)",
        params![semester_id, academic_year_id],
        |row| row.get(0),
    )?;
    if !same_year {
        return Err(DbError::InvalidInput("班级与学期不属于同一学年".into()));
    }
    Ok(())
}

fn validate_references(
    tx: &Connection,
    semester_id: &str,
    class_id: Option<&str>,
    lesson_id: Option<&str>,
) -> DbResult<()> {
    if let Some(class_id) = class_id {
        ensure_class_usable(tx, class_id, semester_id)?;
    }
    if let Some(lesson_id) = lesson_id {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM lessons WHERE id=?1 AND deleted_at IS NULL)",
            params![lesson_id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(DbError::NotFound("关联教案不存在".into()));
        }
    }
    Ok(())
}

fn slot_taken(tx: &Connection, semester_id: &str, date: &str, slot: i64, except_id: Option<&str>) -> DbResult<bool> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM schedule_occurrences
          WHERE semester_id=?1 AND occurrence_date=?2 AND slot=?3
            AND (?4 IS NULL OR id<>?4) AND deleted_at IS NULL AND status<>'cancelled')",
        params![semester_id, date, slot, except_id],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

/// 把 HH:MM 整体平移若干分钟。
fn shift_time(value: Option<&str>, minutes: i64) -> Option<String> {
    let text = value?;
    let (hour, minute) = text.split_once(':')?;
    let total = hour.parse::<i64>().ok()? * 60 + minute.parse::<i64>().ok()? + minutes;
    if !(0..24 * 60).contains(&total) {
        return None;
    }
    Some(format!("{:02}:{:02}", total / 60, total % 60))
}

fn minutes_between(start: Option<&str>, end: Option<&str>) -> Option<i64> {
    let parse = |text: &str| -> Option<i64> {
        let (hour, minute) = text.split_once(':')?;
        Some(hour.parse::<i64>().ok()? * 60 + minute.parse::<i64>().ok()?)
    };
    Some(parse(end?)? - parse(start?)?).filter(|value| *value > 0)
}

/// 新增固定课程：学期范围内每个匹配的上课日（含单双周筛选）各插一行 is_recurring=1 的实例。
pub fn create_series(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleSeriesCreateRequest,
    now: &str,
) -> DbResult<ScheduleBulkResultDto> {
    if !(1..=7).contains(&request.weekday) {
        return Err(DbError::InvalidInput("星期必须在 1-7 之间（1=周一…7=周日）".into()));
    }
    let periods = request.periods.unwrap_or(1).clamp(1, 3);
    if !(1..=12).contains(&request.slot) || request.slot + periods - 1 > 12 {
        return Err(DbError::InvalidInput("节次必须在 1-12 之间，连堂后不能超出第 12 节".into()));
    }
    let parity = request.week_parity.as_deref().unwrap_or("all");
    if !matches!(parity, "all" | "odd" | "even") {
        return Err(DbError::InvalidInput("单双周设置不合法".into()));
    }
    let class_id = clean(&request.class_id);
    let lesson_id = clean(&request.lesson_id);
    validate_references(tx, &request.semester_id, class_id, lesson_id)?;
    let (semester_start, semester_end) = semester_range(tx, &request.semester_id)?;
    let from = clean(&request.from_date).unwrap_or(&semester_start).to_owned();
    let to = clean(&request.to_date).unwrap_or(&semester_end).to_owned();
    let (Some(from_days), Some(to_days)) = (ymd_to_days(&from), ymd_to_days(&to)) else {
        return Err(DbError::InvalidInput("课程起止日期必须是 YYYY-MM-DD".into()));
    };
    let (Some(start_days), Some(end_days)) = (ymd_to_days(&semester_start), ymd_to_days(&semester_end))
    else {
        return Err(DbError::Integrity("学期起止日期无法解析".into()));
    };
    if from_days < start_days || to_days > end_days || from_days > to_days {
        return Err(DbError::InvalidInput(
            "课程起止日期必须落在学期范围内，且开始日期不晚于结束日期".into(),
        ));
    }
    let semester_first_monday = start_days - (weekday_of_days(start_days) - 1);
    let start_time = clean(&request.start_time);
    let end_time = clean(&request.end_time);
    let mut affected = 0usize;
    let mut skipped = 0usize;
    let mut skipped_dates = Vec::new();
    for days in from_days..=to_days {
        if weekday_of_days(days) != request.weekday {
            continue;
        }
        let week_index = (days - (weekday_of_days(days) - 1) - semester_first_monday) / 7 + 1;
        let parity_matches = match parity {
            "odd" => week_index % 2 == 1,
            "even" => week_index % 2 == 0,
            _ => true,
        };
        if !parity_matches {
            continue;
        }
        let date = days_to_ymd(days);
        let mut blocked = false;
        for offset in 0..periods {
            if slot_taken(tx, &request.semester_id, &date, request.slot + offset, None)? {
                blocked = true;
            }
        }
        if blocked {
            skipped += 1;
            skipped_dates.push(date.clone());
            continue;
        }
        let length = minutes_between(start_time, end_time).unwrap_or(45);
        for offset in 0..periods {
            let shift = length * offset;
            let id = random_id("sched");
            tx.execute(
                "INSERT INTO schedule_occurrences
                   (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,
                    start_time,end_time,room,is_recurring,weekday,status,notes,row_version,created_at,updated_at,deleted_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,1,?12,'scheduled',?13,1,?14,?14,NULL)",
                params![
                    id,
                    request.semester_id,
                    class_id,
                    clean(&request.subject_id),
                    teacher_id,
                    lesson_id,
                    date,
                    request.slot + offset,
                    shift_time(start_time, shift).or_else(|| start_time.map(str::to_owned)),
                    shift_time(end_time, shift).or_else(|| end_time.map(str::to_owned)),
                    clean(&request.room),
                    request.weekday,
                    clean(&request.notes),
                    now
                ],
            )?;
            affected += 1;
        }
    }
    Ok(ScheduleBulkResultDto { affected, skipped, skipped_dates })
}

/// 修改整个学期的固定课程：命中行逐条改；换星期/节次时目标时段被占用的那一行保持不动并计入 skipped。
pub fn update_series(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleSeriesUpdateRequest,
    now: &str,
) -> DbResult<ScheduleBulkResultDto> {
    if !(1..=7).contains(&request.weekday) || !(1..=12).contains(&request.slot) {
        return Err(DbError::InvalidInput("现有课程的星期或节次不合法".into()));
    }
    if let Some(value) = request.new_weekday {
        if !(1..=7).contains(&value) {
            return Err(DbError::InvalidInput("新星期必须在 1-7 之间".into()));
        }
    }
    if let Some(value) = request.new_slot {
        if !(1..=12).contains(&value) {
            return Err(DbError::InvalidInput("新节次必须在 1-12 之间".into()));
        }
    }
    let class_new = clean(&request.class_id_new);
    let lesson_new = clean(&request.lesson_id_new);
    validate_references(tx, &request.semester_id, class_new, lesson_new)?;
    let from_date = clean(&request.from_date).map(str::to_owned).unwrap_or_else(|| now[..10].to_owned());
    let rows: Vec<(String, String, i64)> = {
        let mut statement = tx.prepare(
            "SELECT id,occurrence_date,slot FROM schedule_occurrences
              WHERE semester_id=?1 AND is_recurring=1 AND weekday=?2 AND slot=?3
                AND deleted_at IS NULL AND status NOT IN ('done','cancelled')
                AND occurrence_date>=?4
                AND (?5 IS NULL OR class_id IS ?5)
                AND (?6 IS NULL OR subject_id IS ?6)
                AND teacher_id=?7
              ORDER BY occurrence_date,id",
        )?;
        let mapped = statement.query_map(
            params![
                request.semester_id,
                request.weekday,
                request.slot,
                from_date,
                clean(&request.class_id),
                clean(&request.subject_id),
                teacher_id,
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)?)),
        )?;
        mapped.collect::<std::result::Result<Vec<_>, _>>()?
    };
    let new_weekday = request.new_weekday.unwrap_or(request.weekday);
    let new_slot = request.new_slot.unwrap_or(request.slot);
    let date_shift = new_weekday - request.weekday;
    let mut affected = 0usize;
    let mut skipped = 0usize;
    let mut skipped_dates = Vec::new();
    for (id, date, slot) in rows {
        let target_date = ymd_to_days(&date)
            .map(|days| days_to_ymd(days + date_shift))
            .unwrap_or(date.clone());
        let moved = target_date != date || new_slot != slot;
        if moved && slot_taken(tx, &request.semester_id, &target_date, new_slot, Some(&id))? {
            skipped += 1;
            skipped_dates.push(date);
            continue;
        }
        let changed = tx.execute(
            "UPDATE schedule_occurrences
                SET occurrence_date=?2, slot=?3, weekday=?4,
                    class_id=COALESCE(?5,class_id), subject_id=COALESCE(?6,subject_id),
                    lesson_id=CASE WHEN ?7=1 THEN NULL ELSE COALESCE(?8,lesson_id) END,
                    start_time=COALESCE(?9,start_time), end_time=COALESCE(?10,end_time),
                    room=COALESCE(?11,room), notes=COALESCE(?12,notes),
                    updated_at=?13, row_version=row_version+1
              WHERE id=?1 AND deleted_at IS NULL",
            params![
                id,
                target_date,
                new_slot,
                new_weekday,
                class_new,
                clean(&request.subject_id_new),
                request.clear_lesson.unwrap_or(false) as i64,
                lesson_new,
                clean(&request.start_time),
                clean(&request.end_time),
                clean(&request.room),
                clean(&request.notes),
                now
            ],
        )?;
        affected += changed;
    }
    Ok(ScheduleBulkResultDto { affected, skipped, skipped_dates })
}

/// 删除课节（软删除，是教师自己的课表，教师有权删）。
///
/// 已完成或已有课前 / 课中记录的课节，先返回风险说明；教师确认后带 force 再删。
/// 删除只是把课节从课表移除，授课记录仍留在本机数据库里，不做级联清除。
pub fn delete_occurrence(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    now: &str,
    force: bool,
) -> DbResult<usize> {
    let row: Option<(Option<String>, String, i64)> = tx
        .query_row(
            "SELECT teacher_id,status,
                    (SELECT count(*) FROM lesson_workflows w WHERE w.occurrence_id=s.id)
               FROM schedule_occurrences s WHERE s.id=?1 AND s.deleted_at IS NULL",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)?)),
        )
        .optional()?;
    let Some((owner, status, workflow_count)) = row else {
        return Err(DbError::NotFound(
            "课程安排不存在，可能已经被删除".into(),
        ));
    };
    if owner.as_deref() != Some(teacher_id) {
        return Err(DbError::NotFound(
            "课程安排不存在，可能已经被删除".into(),
        ));
    }
    if (status == "done" || workflow_count > 0) && !force {
        let mut risk = RiskInfo::new("这节课留有授课记录，删除前请确认");
        if status == "done" {
            risk = risk.impact("这节课已标记为“已完成”");
        }
        if workflow_count > 0 {
            risk = risk.impact(format!("这节课有 {workflow_count} 条课前 / 课中 / 课后记录"));
        }
        return Err(DbError::Risk(
            risk
                .impact("删除后这节课从课表移除，记录不再显示（数据库里仍保留，不会被清除）")
                .reversible(false)
                .advice("如果只是这周不上，建议改用“停课”：课表保留，记录也保留"),
        ));
    }
    let deleted = tx.execute(
        "UPDATE schedule_occurrences SET deleted_at=?2, updated_at=?2, row_version=row_version+1
          WHERE id=?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(deleted)
}

pub fn list_adjustments(
    connection: &Connection,
    request: &ScheduleAdjustmentListRequest,
) -> DbResult<Vec<ScheduleAdjustmentHistoryDto>> {
    let mut statement = connection.prepare(
        "SELECT a.id,a.occurrence_id,a.adjustment_kind,a.target_date,a.target_slot,a.new_room,a.reason,a.applied_at,
                s.occurrence_date,s.slot,
                (SELECT c.name FROM classes c WHERE c.id=s.class_id),
                (SELECT sub.name FROM subjects sub WHERE sub.id=s.subject_id)
           FROM schedule_adjustments a
           LEFT JOIN schedule_occurrences s ON s.id=a.occurrence_id
          WHERE (?1 IS NULL OR a.applied_at>=?1)
            AND (?2 IS NULL OR a.applied_at<date(?2,'+1 day'))
          ORDER BY a.applied_at DESC, a.id LIMIT ?3",
    )?;
    let rows = statement.query_map(
        params![
            clean(&request.from_date),
            clean(&request.to_date),
            request.limit.unwrap_or(200).clamp(1, 1000),
        ],
        |row| {
            Ok(ScheduleAdjustmentHistoryDto {
                id: row.get(0)?,
                occurrence_id: row.get(1)?,
                adjustment_kind: row.get(2)?,
                target_date: row.get(3)?,
                target_slot: row.get(4)?,
                new_room: row.get(5)?,
                reason: row.get(6)?,
                applied_at: row.get(7)?,
                occurrence_date: row.get(8)?,
                slot: row.get(9)?,
                class_name: row.get(10)?,
                subject_name: row.get(11)?,
            })
        },
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 同一份教案的历次授课记录（按课节日期倒序）。
pub fn lesson_workflow_history(
    connection: &Connection,
    lesson_id: &str,
    limit: i64,
) -> DbResult<Vec<WorkflowHistoryDto>> {
    let mut statement = connection.prepare(
        "SELECT w.id,w.occurrence_id,s.occurrence_date,s.slot,
                (SELECT c.name FROM classes c WHERE c.id=s.class_id),
                (SELECT sub.name FROM subjects sub WHERE sub.id=s.subject_id),
                w.stage,w.workflow_version,w.content_json,w.captured_at
           FROM lesson_workflows w
           JOIN schedule_occurrences s ON s.id=w.occurrence_id
          WHERE (s.lesson_id=?1 OR w.lesson_id=?1)
          ORDER BY s.occurrence_date DESC, s.slot DESC,
                   CASE w.stage WHEN 'pre' THEN 0 WHEN 'during' THEN 1 ELSE 2 END,
                   w.workflow_version DESC
          LIMIT ?2",
    )?;
    let rows = statement.query_map(params![lesson_id, limit.clamp(1, 500)], |row| {
        let content_json: String = row.get(8)?;
        let content = serde_json::from_str(&content_json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                8,
                rusqlite::types::Type::Text,
                format!("工作流内容不是合法 JSON: {error}").into(),
            )
        })?;
        Ok(WorkflowHistoryDto {
            id: row.get(0)?,
            occurrence_id: row.get(1)?,
            occurrence_date: row.get(2)?,
            slot: row.get(3)?,
            class_name: row.get(4)?,
            subject_name: row.get(5)?,
            stage: row.get(6)?,
            workflow_version: row.get(7)?,
            content,
            captured_at: row.get(9)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
