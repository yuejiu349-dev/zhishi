use crate::db::{DbError, DbResult};
use crate::services::contracts::{
    MaterialCreateRequest, MaterialDto, MaterialListRequest, QuickNoteDto, ScheduleOverrideDto,
    ScheduleRuleDto, SessionDto, SessionLeftoversDto, WorkTaskDto,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

/// 迁移 003：课程表规则 / 特殊日期调整 / 授课实例 / 通用工作任务 / 随手记录。
/// 权威 DDL：db/v1.2.1/003_schedule_tasks_notes.sql。
/// 物化策略：列表读取前先在写事务里 ensure_sessions（INSERT OR IGNORE），
/// 已落库的实例永不被物化覆盖；调整的创建/删除会同步修正已物化实例。

// ---------- 日期工具（YYYY-MM-DD，ISO 星期 1=周一 … 7=周日） ----------

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn parse_date(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = value.get(0..4)?.parse().ok()?;
    let month: i64 = value.get(5..7)?.parse().ok()?;
    let day: i64 = value.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // 往返校验，拒绝 2026-02-30 这类不存在的日期
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some(days)
}

pub fn format_date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// ISO 星期：1=周一 … 7=周日（纪元日 1970-01-01 为周四）
pub fn weekday_of(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 1
}

// ---------- 规则 ----------

const RULE_COLUMNS: &str = "r.id,r.teacher_id,r.teaching_assignment_id,r.semester_id,
    ta.class_id,c.name,ta.subject_id,sub.name,r.weekday,r.period_no,r.start_time,r.end_time,
    r.room,r.default_lesson_id,r.default_chapter_id,r.note,r.created_at,r.updated_at";

fn rule_row(row: &Row<'_>) -> rusqlite::Result<ScheduleRuleDto> {
    Ok(ScheduleRuleDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        teaching_assignment_id: row.get(2)?,
        semester_id: row.get(3)?,
        class_id: row.get(4)?,
        class_name: row.get(5)?,
        subject_id: row.get(6)?,
        subject_name: row.get(7)?,
        weekday: row.get(8)?,
        period_no: row.get(9)?,
        start_time: row.get(10)?,
        end_time: row.get(11)?,
        room: row.get(12)?,
        default_lesson_id: row.get(13)?,
        default_chapter_id: row.get(14)?,
        note: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
    })
}

const RULE_FROM: &str = " FROM schedule_rules r
    JOIN teaching_assignments ta ON ta.id = r.teaching_assignment_id
    JOIN classes c ON c.id = ta.class_id
    JOIN subjects sub ON sub.id = ta.subject_id";

pub fn list_rules(
    connection: &Connection,
    teacher_id: &str,
    semester_id: Option<&str>,
) -> DbResult<Vec<ScheduleRuleDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {RULE_COLUMNS}{RULE_FROM}
          WHERE r.teacher_id=?1 AND r.deleted_at IS NULL
            AND (?2 IS NULL OR r.semester_id=?2)
          ORDER BY r.weekday, r.period_no, r.start_time"
    ))?;
    let rows = statement.query_map(params![teacher_id, semester_id], rule_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn rule_by_id(
    connection: &Connection,
    teacher_id: &str,
    id: &str,
) -> DbResult<ScheduleRuleDto> {
    connection
        .query_row(
            &format!(
                "SELECT {RULE_COLUMNS}{RULE_FROM}
                  WHERE r.id=?1 AND r.teacher_id=?2 AND r.deleted_at IS NULL"
            ),
            params![id, teacher_id],
            rule_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("课表规则不存在或已删除".into())
            }
            other => other.into(),
        })
}

// ---------- 调整 ----------

const OVERRIDE_COLUMNS: &str = "o.id,o.rule_id,o.teacher_id,o.teaching_assignment_id,
    o.class_id,c.name,o.subject_id,o.semester_id,o.session_date,o.override_type,o.new_date,
    o.new_period_no,o.new_start_time,o.new_end_time,o.substitute_teacher_id,o.substitute_name,
    o.room,o.note,o.created_at,o.updated_at";

fn override_row(row: &Row<'_>) -> rusqlite::Result<ScheduleOverrideDto> {
    Ok(ScheduleOverrideDto {
        id: row.get(0)?,
        rule_id: row.get(1)?,
        teacher_id: row.get(2)?,
        teaching_assignment_id: row.get(3)?,
        class_id: row.get(4)?,
        class_name: row.get(5)?,
        subject_id: row.get(6)?,
        semester_id: row.get(7)?,
        session_date: row.get(8)?,
        override_type: row.get(9)?,
        new_date: row.get(10)?,
        new_period_no: row.get(11)?,
        new_start_time: row.get(12)?,
        new_end_time: row.get(13)?,
        substitute_teacher_id: row.get(14)?,
        substitute_name: row.get(15)?,
        room: row.get(16)?,
        note: row.get(17)?,
        created_at: row.get(18)?,
        updated_at: row.get(19)?,
    })
}

const OVERRIDE_FROM: &str = " FROM schedule_overrides o
    LEFT JOIN classes c ON c.id = o.class_id";

pub fn list_overrides(
    connection: &Connection,
    teacher_id: &str,
    semester_id: Option<&str>,
    from_date: Option<&str>,
    to_date: Option<&str>,
) -> DbResult<Vec<ScheduleOverrideDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OVERRIDE_COLUMNS}{OVERRIDE_FROM}
          WHERE o.teacher_id=?1 AND o.deleted_at IS NULL
            AND (?2 IS NULL OR o.semester_id=?2)
            AND (?3 IS NULL OR (o.session_date>=?3 OR o.new_date>=?3))
            AND (?4 IS NULL OR (o.session_date<=?4 OR o.new_date<=?4))
          ORDER BY o.session_date, o.created_at"
    ))?;
    let rows = statement.query_map(
        params![teacher_id, semester_id, from_date, to_date],
        override_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn override_by_id(
    connection: &Connection,
    teacher_id: &str,
    id: &str,
) -> DbResult<ScheduleOverrideDto> {
    connection
        .query_row(
            &format!(
                "SELECT {OVERRIDE_COLUMNS}{OVERRIDE_FROM}
                  WHERE o.id=?1 AND o.teacher_id=?2 AND o.deleted_at IS NULL"
            ),
            params![id, teacher_id],
            override_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("课表调整不存在或已删除".into())
            }
            other => other.into(),
        })
}

// ---------- 实例物化 ----------

struct RuleForMaterialize {
    id: String,
    assignment_id: String,
    semester_id: String,
    class_id: String,
    subject_id: String,
    weekday: i64,
    period_no: i64,
    start_time: String,
    end_time: String,
    room: Option<String>,
    default_lesson_id: Option<String>,
    default_chapter_id: Option<String>,
    semester_start: i64,
    semester_end: i64,
    assign_start: i64,
    assign_end: Option<i64>,
}

struct OverrideForMaterialize {
    id: String,
    rule_id: Option<String>,
    assignment_id: Option<String>,
    class_id: Option<String>,
    subject_id: Option<String>,
    semester_id: String,
    session_date: String,
    override_type: String,
    new_date: Option<String>,
    new_period_no: Option<i64>,
    new_start_time: Option<String>,
    new_end_time: Option<String>,
    substitute_name: Option<String>,
    room: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn insert_session(
    tx: &Transaction<'_>,
    now: &str,
    date: &str,
    semester_id: &str,
    assignment_id: Option<&str>,
    class_id: &str,
    subject_id: Option<&str>,
    teacher_id: &str,
    rule_id: Option<&str>,
    override_id: Option<&str>,
    period_no: Option<i64>,
    start_time: Option<&str>,
    end_time: Option<&str>,
    room: Option<&str>,
    substitute_name: Option<&str>,
    kind: &str,
    status: &str,
    default_lesson_id: Option<&str>,
    default_chapter_id: Option<&str>,
) -> DbResult<()> {
    let (lesson_id, lesson_version_id) = match default_lesson_id {
        Some(lesson_id) => {
            let version: Option<String> = tx
                .query_row(
                    "SELECT current_version_id FROM lessons WHERE id=?1 AND deleted_at IS NULL",
                    params![lesson_id],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            (Some(lesson_id.to_string()), version)
        }
        None => (None, None),
    };
    tx.execute(
        "INSERT OR IGNORE INTO class_sessions
           (id,session_date,semester_id,teaching_assignment_id,class_id,subject_id,teacher_id,
            rule_id,override_id,period_no,start_time,end_time,room,substitute_name,session_kind,
            status,lesson_id,lesson_version_id,chapter_id,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?20)",
        params![
            random_id("session"),
            date,
            semester_id,
            assignment_id,
            class_id,
            subject_id,
            teacher_id,
            rule_id,
            override_id,
            period_no,
            start_time,
            end_time,
            room,
            substitute_name,
            kind,
            status,
            lesson_id,
            lesson_version_id,
            default_chapter_id,
            now,
        ],
    )?;
    Ok(())
}

/// 在 [from, to] 日期范围内把规则 × 日期物化为 class_sessions 行（幂等）。
pub fn ensure_sessions(
    tx: &Transaction<'_>,
    teacher_id: &str,
    from: &str,
    to: &str,
    now: &str,
) -> DbResult<()> {
    let from_days = parse_date(from)
        .ok_or_else(|| DbError::InvalidInput(format!("起始日期不合法：{from}")))?;
    let to_days = parse_date(to).ok_or_else(|| DbError::InvalidInput(format!("结束日期不合法：{to}")))?;
    if to_days < from_days || to_days - from_days > 62 {
        return Err(DbError::InvalidInput(
            "课程实例物化范围必须在 62 天以内".into(),
        ));
    }

    let rules: Vec<RuleForMaterialize> = {
        let mut statement = tx.prepare(
            "SELECT r.id,r.teaching_assignment_id,r.semester_id,ta.class_id,ta.subject_id,
                    r.weekday,r.period_no,r.start_time,r.end_time,r.room,
                    r.default_lesson_id,r.default_chapter_id,s.start_date,s.end_date,
                    ta.start_date,ta.end_date
               FROM schedule_rules r
               JOIN teaching_assignments ta ON ta.id=r.teaching_assignment_id
               JOIN semesters s ON s.id=r.semester_id
              WHERE r.teacher_id=?1 AND r.deleted_at IS NULL
                AND ta.voided_at IS NULL AND ta.status<>'ended'",
        )?;
        let rows = statement.query_map(params![teacher_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, String>(14)?,
                row.get::<_, Option<String>>(15)?,
            ))
        })?;
        let mut collected = Vec::new();
        for row in rows {
            let (id, assignment_id, semester_id, class_id, subject_id, weekday, period_no,
                 start_time, end_time, room, default_lesson_id, default_chapter_id,
                 sem_start, sem_end, assign_start, assign_end) = row?;
            collected.push(RuleForMaterialize {
                id,
                assignment_id,
                semester_id,
                class_id,
                subject_id,
                weekday,
                period_no,
                start_time,
                end_time,
                room,
                default_lesson_id,
                default_chapter_id,
                semester_start: parse_date(&sem_start).unwrap_or(i64::MIN),
                semester_end: parse_date(&sem_end).unwrap_or(i64::MAX),
                assign_start: parse_date(&assign_start).unwrap_or(i64::MIN),
                assign_end: assign_end.as_deref().and_then(parse_date),
            });
        }
        collected
    };

    let overrides: Vec<OverrideForMaterialize> = {
        let mut statement = tx.prepare(
            "SELECT id,rule_id,teaching_assignment_id,class_id,subject_id,semester_id,
                    session_date,override_type,new_date,new_period_no,new_start_time,
                    new_end_time,substitute_name,room
               FROM schedule_overrides
              WHERE teacher_id=?1 AND deleted_at IS NULL
                AND (session_date BETWEEN ?2 AND ?3 OR new_date BETWEEN ?2 AND ?3)",
        )?;
        let rows = statement.query_map(params![teacher_id, from, to], |row| {
            Ok(OverrideForMaterialize {
                id: row.get(0)?,
                rule_id: row.get(1)?,
                assignment_id: row.get(2)?,
                class_id: row.get(3)?,
                subject_id: row.get(4)?,
                semester_id: row.get(5)?,
                session_date: row.get(6)?,
                override_type: row.get(7)?,
                new_date: row.get(8)?,
                new_period_no: row.get(9)?,
                new_start_time: row.get(10)?,
                new_end_time: row.get(11)?,
                substitute_name: row.get(12)?,
                room: row.get(13)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };

    for day in from_days..=to_days {
        let date = format_date(day);
        let weekday = weekday_of(day);

        // 1) 规则在当天的落点（reschedule 不在原日期落点）
        for rule in &rules {
            if rule.weekday != weekday
                || day < rule.semester_start
                || day > rule.semester_end
                || day < rule.assign_start
                || rule.assign_end.is_some_and(|end| day > end)
            {
                continue;
            }
            let ovr = overrides
                .iter()
                .find(|item| item.rule_id.as_deref() == Some(rule.id.as_str())
                    && item.session_date == date);
            match ovr.map(|item| item.override_type.as_str()) {
                None => insert_session(
                    tx, now, &date, &rule.semester_id, Some(&rule.assignment_id),
                    &rule.class_id, Some(&rule.subject_id), teacher_id, Some(&rule.id), None,
                    Some(rule.period_no), Some(&rule.start_time), Some(&rule.end_time),
                    rule.room.as_deref(), None, "regular", "planned",
                    rule.default_lesson_id.as_deref(), rule.default_chapter_id.as_deref(),
                )?,
                Some("cancelled") => insert_session(
                    tx, now, &date, &rule.semester_id, Some(&rule.assignment_id),
                    &rule.class_id, Some(&rule.subject_id), teacher_id, Some(&rule.id),
                    ovr.map(|item| item.id.as_str()), Some(rule.period_no),
                    Some(&rule.start_time), Some(&rule.end_time), rule.room.as_deref(), None,
                    "regular", "cancelled", None, None,
                )?,
                Some(kind @ ("exam" | "activity")) => insert_session(
                    tx, now, &date, &rule.semester_id, Some(&rule.assignment_id),
                    &rule.class_id, Some(&rule.subject_id), teacher_id, Some(&rule.id),
                    ovr.map(|item| item.id.as_str()), Some(rule.period_no),
                    Some(&rule.start_time), Some(&rule.end_time), rule.room.as_deref(), None,
                    kind, "planned", None, None,
                )?,
                Some("room_change") => insert_session(
                    tx, now, &date, &rule.semester_id, Some(&rule.assignment_id),
                    &rule.class_id, Some(&rule.subject_id), teacher_id, Some(&rule.id),
                    ovr.map(|item| item.id.as_str()), Some(rule.period_no),
                    Some(&rule.start_time), Some(&rule.end_time),
                    ovr.and_then(|item| item.room.as_deref()).or(rule.room.as_deref()), None,
                    "regular", "planned",
                    rule.default_lesson_id.as_deref(), rule.default_chapter_id.as_deref(),
                )?,
                Some("substitute") => insert_session(
                    tx, now, &date, &rule.semester_id, Some(&rule.assignment_id),
                    &rule.class_id, Some(&rule.subject_id), teacher_id, Some(&rule.id),
                    ovr.map(|item| item.id.as_str()), Some(rule.period_no),
                    Some(&rule.start_time), Some(&rule.end_time), rule.room.as_deref(),
                    ovr.and_then(|item| item.substitute_name.as_deref()), "regular", "planned",
                    rule.default_lesson_id.as_deref(), rule.default_chapter_id.as_deref(),
                )?,
                Some("reschedule") => { /* 落点在新日期，见下方第 2 步 */ }
                Some(_) => {}
            }
        }

        // 2) 落在当天的调整目标（调课新日期 / 独立补课 / 独立考试活动）
        for ovr in overrides.iter().filter(|item| item.new_date.as_deref() == Some(date.as_str())) {
            match ovr.override_type.as_str() {
                "reschedule" => {
                    let rule = ovr
                        .rule_id
                        .as_ref()
                        .and_then(|rule_id| rules.iter().find(|item| &item.id == rule_id));
                    let (assignment_id, class_id, subject_id, semester_id) = match rule {
                        Some(rule) => (
                            Some(rule.assignment_id.clone()),
                            rule.class_id.clone(),
                            Some(rule.subject_id.clone()),
                            rule.semester_id.clone(),
                        ),
                        None => (
                            ovr.assignment_id.clone(),
                            ovr.class_id.clone().unwrap_or_default(),
                            ovr.subject_id.clone(),
                            ovr.semester_id.clone(),
                        ),
                    };
                    if class_id.is_empty() {
                        continue;
                    }
                    insert_session(
                        tx, now, &date, &semester_id, assignment_id.as_deref(), &class_id,
                        subject_id.as_deref(), teacher_id,
                        ovr.rule_id.as_deref(), Some(&ovr.id),
                        ovr.new_period_no.or(rule.map(|item| item.period_no)),
                        ovr.new_start_time.as_deref()
                            .or(rule.map(|item| item.start_time.as_str())),
                        ovr.new_end_time.as_deref()
                            .or(rule.map(|item| item.end_time.as_str())),
                        ovr.room.as_deref()
                            .or(rule.and_then(|item| item.room.as_deref())),
                        ovr.substitute_name.as_deref(), "regular", "planned",
                        rule.and_then(|item| item.default_lesson_id.as_deref()),
                        rule.and_then(|item| item.default_chapter_id.as_deref()),
                    )?;
                }
                kind @ ("makeup" | "exam" | "activity") => {
                    let Some(class_id) = ovr.class_id.clone() else {
                        continue;
                    };
                    insert_session(
                        tx, now, &date, &ovr.semester_id, ovr.assignment_id.as_deref(),
                        &class_id, ovr.subject_id.as_deref(), teacher_id, None, Some(&ovr.id),
                        ovr.new_period_no, ovr.new_start_time.as_deref(),
                        ovr.new_end_time.as_deref(), ovr.room.as_deref(),
                        ovr.substitute_name.as_deref(), kind, "planned", None, None,
                    )?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

// ---------- 实例读取 ----------

const SESSION_COLUMNS: &str = "cs.id,cs.session_date,cs.semester_id,cs.teaching_assignment_id,
    cs.class_id,c.name,cs.subject_id,sub.name,cs.teacher_id,cs.rule_id,cs.override_id,
    cs.period_no,cs.start_time,cs.end_time,cs.room,cs.substitute_name,cs.session_kind,cs.status,
    cs.lesson_id,l.title,cs.lesson_version_id,lv.version_no,cs.chapter_id,ch.title,
    cs.prep_status,cs.prep_note,cs.actual_progress,cs.unfinished,cs.reflection,
    cs.next_adjustments,cs.observations,cs.homework,cs.class_adjustments,cs.created_at,cs.updated_at";

const SESSION_FROM: &str = " FROM class_sessions cs
    JOIN classes c ON c.id = cs.class_id
    LEFT JOIN subjects sub ON sub.id = cs.subject_id
    LEFT JOIN lessons l ON l.id = cs.lesson_id
    LEFT JOIN lesson_versions lv ON lv.id = cs.lesson_version_id
    LEFT JOIN chapters ch ON ch.id = cs.chapter_id";

fn session_row(row: &Row<'_>) -> rusqlite::Result<SessionDto> {
    Ok(SessionDto {
        id: row.get(0)?,
        session_date: row.get(1)?,
        semester_id: row.get(2)?,
        teaching_assignment_id: row.get(3)?,
        class_id: row.get(4)?,
        class_name: row.get(5)?,
        subject_id: row.get(6)?,
        subject_name: row.get(7)?,
        teacher_id: row.get(8)?,
        rule_id: row.get(9)?,
        override_id: row.get(10)?,
        period_no: row.get(11)?,
        start_time: row.get(12)?,
        end_time: row.get(13)?,
        room: row.get(14)?,
        substitute_name: row.get(15)?,
        session_kind: row.get(16)?,
        status: row.get(17)?,
        lesson_id: row.get(18)?,
        lesson_title: row.get(19)?,
        lesson_version_id: row.get(20)?,
        lesson_version_no: row.get(21)?,
        chapter_id: row.get(22)?,
        chapter_title: row.get(23)?,
        prep_status: row.get(24)?,
        prep_note: row.get(25)?,
        actual_progress: row.get(26)?,
        unfinished: row.get(27)?,
        reflection: row.get(28)?,
        next_adjustments: row.get(29)?,
        observations: row.get(30)?,
        homework: row.get(31)?,
        class_adjustments: row.get(32)?,
        created_at: row.get(33)?,
        updated_at: row.get(34)?,
    })
}

pub fn list_sessions(
    connection: &Connection,
    teacher_id: &str,
    from: &str,
    to: &str,
) -> DbResult<Vec<SessionDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {SESSION_COLUMNS}{SESSION_FROM}
          WHERE cs.teacher_id=?1 AND cs.session_date BETWEEN ?2 AND ?3
          ORDER BY cs.session_date, cs.start_time IS NULL, cs.start_time, cs.period_no, cs.id"
    ))?;
    let rows = statement.query_map(params![teacher_id, from, to], session_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn session_by_id(
    connection: &Connection,
    teacher_id: &str,
    id: &str,
) -> DbResult<SessionDto> {
    connection
        .query_row(
            &format!(
                "SELECT {SESSION_COLUMNS}{SESSION_FROM}
                  WHERE cs.id=?1 AND cs.teacher_id=?2"
            ),
            params![id, teacher_id],
            session_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("课程实例不存在".into())
            }
            other => other.into(),
        })
}

/// 教学连续性：同班同学科、日期更早、最近一节已完成实例的遗留信息。
pub fn previous_leftovers(
    connection: &Connection,
    teacher_id: &str,
    session: &SessionDto,
) -> DbResult<SessionLeftoversDto> {
    let found = connection
        .query_row(
            "SELECT cs.id,cs.session_date,l.title,cs.actual_progress,cs.unfinished,
                    cs.next_adjustments,cs.observations
               FROM class_sessions cs
               LEFT JOIN lessons l ON l.id = cs.lesson_id
              WHERE cs.teacher_id=?1 AND cs.class_id=?2 AND cs.subject_id IS ?3
                AND cs.id<>?4 AND cs.status='done'
                AND (cs.session_date<?5 OR (cs.session_date=?5 AND coalesce(cs.period_no,0)<coalesce(?6,0)))
              ORDER BY cs.session_date DESC, cs.period_no DESC
              LIMIT 1",
            params![
                teacher_id,
                session.class_id,
                session.subject_id,
                session.id,
                session.session_date,
                session.period_no,
            ],
            |row| {
                Ok(SessionLeftoversDto {
                    previous_session_id: row.get(0)?,
                    previous_date: row.get(1)?,
                    lesson_title: row.get(2)?,
                    actual_progress: row.get(3)?,
                    unfinished: row.get(4)?,
                    next_adjustments: row.get(5)?,
                    observations: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(found.unwrap_or(SessionLeftoversDto {
        previous_session_id: None,
        previous_date: None,
        lesson_title: None,
        actual_progress: None,
        unfinished: None,
        next_adjustments: None,
        observations: None,
    }))
}

// ---------- 实例 ↔ 材料 ----------

pub fn list_session_materials(
    connection: &Connection,
    teacher_id: &str,
    session_id: &str,
) -> DbResult<Vec<MaterialDto>> {
    let _ = session_by_id(connection, teacher_id, session_id)?;
    let mut statement = connection.prepare(
        "SELECT m.id,m.title,m.kind,m.attachment_id,m.url,m.subject_id,m.grade,m.tags,m.note,
                m.created_at,m.updated_at
           FROM session_materials sm
           JOIN teaching_materials m ON m.id = sm.material_id
          WHERE sm.session_id=?1 AND m.deleted_at IS NULL
          ORDER BY sm.created_at, sm.id",
    )?;
    let rows = statement.query_map(params![session_id], |row| {
        Ok(MaterialDto {
            id: row.get(0)?,
            title: row.get(1)?,
            kind: row.get(2)?,
            attachment_id: row.get(3)?,
            url: row.get(4)?,
            subject_id: row.get(5)?,
            grade: row.get(6)?,
            tags: row.get(7)?,
            note: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

// ---------- 教学材料（个人空间） ----------

pub fn list_materials(
    connection: &Connection,
    teacher_id: &str,
    request: &MaterialListRequest,
) -> DbResult<Vec<MaterialDto>> {
    let keyword = request
        .keyword
        .as_deref()
        .map(|value| format!("%{}%", value.trim()));
    let mut statement = connection.prepare(
        "SELECT id,title,kind,attachment_id,url,subject_id,grade,tags,note,created_at,updated_at
           FROM teaching_materials
          WHERE author_teacher_id=?1 AND deleted_at IS NULL
            AND (?2 IS NULL OR subject_id=?2)
            AND (?3 IS NULL OR title LIKE ?3)
          ORDER BY created_at DESC, id
          LIMIT 200",
    )?;
    let rows = statement.query_map(
        params![teacher_id, request.subject_id, keyword],
        |row| {
            Ok(MaterialDto {
                id: row.get(0)?,
                title: row.get(1)?,
                kind: row.get(2)?,
                attachment_id: row.get(3)?,
                url: row.get(4)?,
                subject_id: row.get(5)?,
                grade: row.get(6)?,
                tags: row.get(7)?,
                note: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        },
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn create_material(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &MaterialCreateRequest,
    now: &str,
) -> DbResult<MaterialDto> {
    let id = random_id("material");
    tx.execute(
        "INSERT INTO teaching_materials
           (id,author_teacher_id,scope_type,scope_id,created_by,title,kind,attachment_id,url,
            subject_id,grade,tags,note,row_version,created_at,updated_at,deleted_at)
         VALUES (?1,?2,'personal',?2,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,?11,?11,NULL)",
        params![
            id,
            teacher_id,
            request.title.trim(),
            request.kind,
            request.attachment_id,
            request.url,
            request.subject_id,
            request.grade,
            request.tags,
            request.note,
            now,
        ],
    )?;
    let mut statement = tx.prepare(
        "SELECT id,title,kind,attachment_id,url,subject_id,grade,tags,note,created_at,updated_at
           FROM teaching_materials WHERE id=?1",
    )?;
    let dto = statement.query_row(params![id], |row| {
        Ok(MaterialDto {
            id: row.get(0)?,
            title: row.get(1)?,
            kind: row.get(2)?,
            attachment_id: row.get(3)?,
            url: row.get(4)?,
            subject_id: row.get(5)?,
            grade: row.get(6)?,
            tags: row.get(7)?,
            note: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    })?;
    Ok(dto)
}

// ---------- 工作任务 ----------

const TASK_COLUMNS: &str = "t.id,t.teacher_id,t.category,t.title,t.detail,t.source,t.source_ref_id,
    t.session_id,cs.session_date,t.class_id,c.name,t.priority,t.status,t.due_at,t.completed_at,
    t.created_at,t.updated_at";

const TASK_FROM: &str = " FROM work_tasks t
    LEFT JOIN class_sessions cs ON cs.id = t.session_id
    LEFT JOIN classes c ON c.id = t.class_id";

fn task_row(row: &Row<'_>) -> rusqlite::Result<WorkTaskDto> {
    Ok(WorkTaskDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        category: row.get(2)?,
        title: row.get(3)?,
        detail: row.get(4)?,
        source: row.get(5)?,
        source_ref_id: row.get(6)?,
        session_id: row.get(7)?,
        session_date: row.get(8)?,
        class_id: row.get(9)?,
        class_name: row.get(10)?,
        priority: row.get(11)?,
        status: row.get(12)?,
        due_at: row.get(13)?,
        completed_at: row.get(14)?,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
    })
}

pub fn task_by_id(connection: &Connection, teacher_id: &str, id: &str) -> DbResult<WorkTaskDto> {
    connection
        .query_row(
            &format!(
                "SELECT {TASK_COLUMNS}{TASK_FROM}
                  WHERE t.id=?1 AND t.teacher_id=?2 AND t.deleted_at IS NULL"
            ),
            params![id, teacher_id],
            task_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("工作任务不存在或已删除".into())
            }
            other => other.into(),
        })
}

// ---------- 随手记录 ----------

pub fn note_row(row: &Row<'_>) -> rusqlite::Result<QuickNoteDto> {
    Ok(QuickNoteDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        content: row.get(2)?,
        filed_kind: row.get(3)?,
        filed_ref_id: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

pub fn note_by_id(connection: &Connection, teacher_id: &str, id: &str) -> DbResult<QuickNoteDto> {
    connection
        .query_row(
            "SELECT id,teacher_id,content,filed_kind,filed_ref_id,created_at,updated_at
               FROM quick_notes WHERE id=?1 AND teacher_id=?2 AND deleted_at IS NULL",
            params![id, teacher_id],
            note_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("随手记录不存在或已删除".into())
            }
            other => other.into(),
        })
}

// ---------- 写操作 ----------

use crate::services::contracts::{
    QuickNoteCreateRequest, ScheduleOverrideCreateRequest, ScheduleRuleUpsertRequest,
    SessionLinkLessonRequest, SessionUpdatePrepRequest, SessionUpdateRecordRequest,
    WorkTaskCreateRequest, WorkTaskListRequest, WorkTaskUpdateRequest,
};

pub fn upsert_rule(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleRuleUpsertRequest,
    now: &str,
) -> DbResult<ScheduleRuleDto> {
    // 任教关系必须属于当前教师且未结束/未作废
    let assignment_ok: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM teaching_assignments
          WHERE id=?1 AND teacher_id=?2 AND voided_at IS NULL AND status<>'ended')",
        params![request.teaching_assignment_id, teacher_id],
        |row| row.get(0),
    )?;
    if !assignment_ok {
        return Err(DbError::NotFound(
            "任教关系不存在、已结束或不属于当前教师".into(),
        ));
    }
    let id = match &request.id {
        Some(id) => {
            let changed = tx.execute(
                "UPDATE schedule_rules
                    SET teaching_assignment_id=?2, semester_id=?3, weekday=?4, period_no=?5,
                        start_time=?6, end_time=?7, room=?8, default_lesson_id=?9,
                        default_chapter_id=?10, note=?11, updated_at=?12
                  WHERE id=?1 AND teacher_id=?13 AND deleted_at IS NULL",
                params![
                    id,
                    request.teaching_assignment_id,
                    request.semester_id,
                    request.weekday,
                    request.period_no,
                    request.start_time,
                    request.end_time,
                    request.room,
                    request.default_lesson_id,
                    request.default_chapter_id,
                    request.note,
                    now,
                    teacher_id,
                ],
            )?;
            if changed != 1 {
                return Err(DbError::NotFound("课表规则不存在或已删除".into()));
            }
            id.clone()
        }
        None => {
            let id = random_id("rule");
            tx.execute(
                "INSERT INTO schedule_rules
                   (id,teacher_id,teaching_assignment_id,semester_id,weekday,period_no,start_time,
                    end_time,room,default_lesson_id,default_chapter_id,note,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13)",
                params![
                    id,
                    teacher_id,
                    request.teaching_assignment_id,
                    request.semester_id,
                    request.weekday,
                    request.period_no,
                    request.start_time,
                    request.end_time,
                    request.room,
                    request.default_lesson_id,
                    request.default_chapter_id,
                    request.note,
                    now,
                ],
            )?;
            id
        }
    };
    rule_by_id(tx, teacher_id, &id)
}

/// 删除规则（软删）。未产生任何记录的未来/历史物化实例一并清理；已有教案或记录的实例保留为历史。
pub fn delete_rule(tx: &Transaction<'_>, teacher_id: &str, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE schedule_rules SET deleted_at=?2, updated_at=?2
          WHERE id=?1 AND teacher_id=?3 AND deleted_at IS NULL",
        params![id, now, teacher_id],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("课表规则不存在或已删除".into()));
    }
    tx.execute(
        "DELETE FROM class_sessions
          WHERE rule_id=?1 AND lesson_id IS NULL AND actual_progress IS NULL
            AND unfinished IS NULL AND reflection IS NULL AND observations IS NULL",
        params![id],
    )?;
    Ok(())
}

fn session_is_untouched(tx: &Transaction<'_>, session_id: &str) -> DbResult<bool> {
    let untouched: bool = tx.query_row(
        "SELECT lesson_id IS NULL AND actual_progress IS NULL AND unfinished IS NULL
              AND reflection IS NULL AND observations IS NULL AND prep_status='todo'
           FROM class_sessions WHERE id=?1",
        params![session_id],
        |row| row.get(0),
    )?;
    Ok(untouched)
}

pub fn create_override(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &ScheduleOverrideCreateRequest,
    now: &str,
) -> DbResult<ScheduleOverrideDto> {
    let id = random_id("override");
    // 带规则的调整从规则派生任教/班级/学科，避免前端拼错
    let (assignment_id, class_id, subject_id) = match &request.rule_id {
        Some(rule_id) => {
            let row = tx
                .query_row(
                    "SELECT ta.id,ta.class_id,ta.subject_id FROM schedule_rules r
                       JOIN teaching_assignments ta ON ta.id=r.teaching_assignment_id
                      WHERE r.id=?1 AND r.teacher_id=?2 AND r.deleted_at IS NULL",
                    params![rule_id, teacher_id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    },
                )
                .map_err(|error| match error {
                    rusqlite::Error::QueryReturnedNoRows => {
                        DbError::NotFound("课表规则不存在或已删除".into())
                    }
                    other => other.into(),
                })?;
            (Some(row.0), Some(row.1), Some(row.2))
        }
        None => (
            request.teaching_assignment_id.clone(),
            request.class_id.clone(),
            request.subject_id.clone(),
        ),
    };
    tx.execute(
        "INSERT INTO schedule_overrides
           (id,rule_id,teacher_id,teaching_assignment_id,class_id,subject_id,semester_id,
            session_date,override_type,new_date,new_period_no,new_start_time,new_end_time,
            substitute_teacher_id,substitute_name,room,note,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?18)",
        params![
            id,
            request.rule_id,
            teacher_id,
            assignment_id,
            class_id,
            subject_id,
            request.semester_id,
            request.session_date,
            request.override_type,
            request.new_date,
            request.new_period_no,
            request.new_start_time,
            request.new_end_time,
            request.substitute_teacher_id,
            request.substitute_name,
            request.room,
            request.note,
            now,
        ],
    )?;

    // 修正已物化的实例（若有）
    if let Some(rule_id) = &request.rule_id {
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM class_sessions WHERE rule_id=?1 AND session_date=?2",
                params![rule_id, request.session_date],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(session_id) = existing {
            match request.override_type.as_str() {
                "cancelled" => {
                    tx.execute(
                        "UPDATE class_sessions SET status='cancelled', override_id=?2, updated_at=?3 WHERE id=?1",
                        params![session_id, id, now],
                    )?;
                }
                "exam" | "activity" => {
                    tx.execute(
                        "UPDATE class_sessions SET session_kind=?2, override_id=?3, updated_at=?4 WHERE id=?1",
                        params![session_id, request.override_type, id, now],
                    )?;
                }
                "room_change" => {
                    tx.execute(
                        "UPDATE class_sessions SET room=coalesce(?2,room), override_id=?3, updated_at=?4 WHERE id=?1",
                        params![session_id, request.room, id, now],
                    )?;
                }
                "substitute" => {
                    tx.execute(
                        "UPDATE class_sessions SET substitute_name=?2, override_id=?3, updated_at=?4 WHERE id=?1",
                        params![session_id, request.substitute_name, id, now],
                    )?;
                }
                "reschedule" => {
                    let new_date = request.new_date.clone().unwrap_or_default();
                    let moved = tx.execute(
                        "UPDATE class_sessions
                            SET session_date=?2,
                                period_no=coalesce(?3,period_no),
                                start_time=coalesce(?4,start_time),
                                end_time=coalesce(?5,end_time),
                                room=coalesce(?6,room),
                                override_id=?7, updated_at=?8
                          WHERE id=?1",
                        params![
                            session_id,
                            new_date,
                            request.new_period_no,
                            request.new_start_time,
                            request.new_end_time,
                            request.room,
                            id,
                            now,
                        ],
                    );
                    if moved.is_err() {
                        // 目标日期已有同规则实例：若对方是未触碰的自动实例则让位
                        let target: Option<String> = tx
                            .query_row(
                                "SELECT id FROM class_sessions WHERE rule_id=?1 AND session_date=?2",
                                params![rule_id, new_date],
                                |row| row.get(0),
                            )
                            .optional()?;
                        match target {
                            Some(target_id) if session_is_untouched(tx, &target_id)? => {
                                tx.execute(
                                    "DELETE FROM class_sessions WHERE id=?1",
                                    params![target_id],
                                )?;
                                tx.execute(
                                    "UPDATE class_sessions
                                        SET session_date=?2,
                                            period_no=coalesce(?3,period_no),
                                            start_time=coalesce(?4,start_time),
                                            end_time=coalesce(?5,end_time),
                                            room=coalesce(?6,room),
                                            override_id=?7, updated_at=?8
                                      WHERE id=?1",
                                    params![
                                        session_id,
                                        new_date,
                                        request.new_period_no,
                                        request.new_start_time,
                                        request.new_end_time,
                                        request.room,
                                        id,
                                        now,
                                    ],
                                )?;
                            }
                            _ => {
                                return Err(DbError::Conflict(
                                    "调课目标日期已有带记录的课程实例，无法移动".into(),
                                ))
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // 独立调整（补课/考试/活动）立即物化到目标日期
    if request.rule_id.is_none() {
        if let Some(new_date) = &request.new_date {
            ensure_sessions(tx, teacher_id, new_date, new_date, now)?;
        }
    }
    override_by_id(tx, teacher_id, &id)
}

pub fn delete_override(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    now: &str,
) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE schedule_overrides SET deleted_at=?2, updated_at=?2
          WHERE id=?1 AND teacher_id=?3 AND deleted_at IS NULL",
        params![id, now, teacher_id],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("课表调整不存在或已删除".into()));
    }
    // 已物化实例的回滚：未触碰的直接删除（下次物化会按规则重建），已触碰的只解除调整标记
    let session_ids: Vec<String> = {
        let mut statement = tx.prepare(
            "SELECT id FROM class_sessions WHERE override_id=?1",
        )?;
        let rows = statement.query_map(params![id], |row| row.get::<_, String>(0))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };
    for session_id in session_ids {
        if session_is_untouched(tx, &session_id)? {
            tx.execute(
                "UPDATE work_tasks SET deleted_at=?2, updated_at=?2
                  WHERE session_id=?1 AND source='schedule' AND deleted_at IS NULL",
                params![session_id, now],
            )?;
            tx.execute("DELETE FROM class_sessions WHERE id=?1", params![session_id])?;
        } else {
            tx.execute(
                "UPDATE class_sessions
                    SET override_id=NULL,
                        status=CASE WHEN status='cancelled' THEN 'planned' ELSE status END,
                        session_kind=CASE WHEN session_kind IN ('exam','activity') AND rule_id IS NOT NULL
                                          THEN 'regular' ELSE session_kind END,
                        updated_at=?2
                  WHERE id=?1",
                params![session_id, now],
            )?;
        }
    }
    Ok(())
}

pub fn link_session_lesson(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &SessionLinkLessonRequest,
    now: &str,
) -> DbResult<SessionDto> {
    let session = session_by_id(tx, teacher_id, &request.session_id)?;
    if session.status == "cancelled" {
        return Err(DbError::InvalidInput("已停课的课程实例不能关联教案".into()));
    }
    let (current_version_id, lesson_chapter_id): (Option<String>, Option<String>) = tx
        .query_row(
            "SELECT current_version_id, chapter_id FROM lessons
              WHERE id=?1 AND deleted_at IS NULL
                AND (author_teacher_id=?2 OR scope_type='school')",
            params![request.lesson_id, teacher_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("教案不存在或不属于当前教师".into())
            }
            other => other.into(),
        })?;
    let version_id = current_version_id.ok_or_else(|| {
        DbError::InvalidInput("该教案尚无任何版本，请先保存一个版本再关联".into())
    })?;
    let chapter_id = request
        .chapter_id
        .clone()
        .or(lesson_chapter_id);
    tx.execute(
        "UPDATE class_sessions
            SET lesson_id=?2, lesson_version_id=?3, chapter_id=?4, updated_at=?5, row_version=row_version+1
          WHERE id=?1",
        params![request.session_id, request.lesson_id, version_id, chapter_id, now],
    )?;
    session_by_id(tx, teacher_id, &request.session_id)
}

pub fn update_session_prep(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &SessionUpdatePrepRequest,
    now: &str,
) -> DbResult<SessionDto> {
    let _ = session_by_id(tx, teacher_id, &request.session_id)?;
    tx.execute(
        "UPDATE class_sessions
            SET prep_status=coalesce(?2,prep_status),
                prep_note=CASE WHEN ?3 IS NULL THEN prep_note ELSE nullif(?3,'') END,
                updated_at=?4, row_version=row_version+1
          WHERE id=?1",
        params![request.session_id, request.prep_status, request.prep_note, now],
    )?;
    if request.prep_status.as_deref() == Some("done") {
        complete_prep_task(tx, &request.session_id, now)?;
    }
    session_by_id(tx, teacher_id, &request.session_id)
}

pub fn update_session_record(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &SessionUpdateRecordRequest,
    now: &str,
) -> DbResult<SessionDto> {
    let _ = session_by_id(tx, teacher_id, &request.session_id)?;
    tx.execute(
        "UPDATE class_sessions
            SET actual_progress=CASE WHEN ?2 IS NULL THEN actual_progress ELSE nullif(?2,'') END,
                unfinished=CASE WHEN ?3 IS NULL THEN unfinished ELSE nullif(?3,'') END,
                reflection=CASE WHEN ?4 IS NULL THEN reflection ELSE nullif(?4,'') END,
                next_adjustments=CASE WHEN ?5 IS NULL THEN next_adjustments ELSE nullif(?5,'') END,
                observations=CASE WHEN ?6 IS NULL THEN observations ELSE nullif(?6,'') END,
                homework=CASE WHEN ?7 IS NULL THEN homework ELSE nullif(?7,'') END,
                class_adjustments=CASE WHEN ?8 IS NULL THEN class_adjustments ELSE nullif(?8,'') END,
                updated_at=?9, row_version=row_version+1
          WHERE id=?1",
        params![
            request.session_id,
            request.actual_progress,
            request.unfinished,
            request.reflection,
            request.next_adjustments,
            request.observations,
            request.homework,
            request.class_adjustments,
            now,
        ],
    )?;
    session_by_id(tx, teacher_id, &request.session_id)
}

pub fn complete_session(
    tx: &Transaction<'_>,
    teacher_id: &str,
    session_id: &str,
    now: &str,
) -> DbResult<SessionDto> {
    let session = session_by_id(tx, teacher_id, session_id)?;
    if session.status == "cancelled" {
        return Err(DbError::InvalidInput("已停课的课程实例不能标记完成".into()));
    }
    tx.execute(
        "UPDATE class_sessions SET status='done', updated_at=?2, row_version=row_version+1 WHERE id=?1",
        params![session_id, now],
    )?;
    complete_prep_task(tx, session_id, now)?;
    session_by_id(tx, teacher_id, session_id)
}

fn complete_prep_task(tx: &Transaction<'_>, session_id: &str, now: &str) -> DbResult<()> {
    tx.execute(
        "UPDATE work_tasks SET status='done', completed_at=?2, updated_at=?2
          WHERE session_id=?1 AND source='schedule' AND category='prep'
            AND status<>'done' AND deleted_at IS NULL",
        params![session_id, now],
    )?;
    Ok(())
}

pub fn link_session_material(
    tx: &Transaction<'_>,
    teacher_id: &str,
    session_id: &str,
    material_id: &str,
    now: &str,
) -> DbResult<()> {
    let _ = session_by_id(tx, teacher_id, session_id)?;
    let material_ok: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM teaching_materials WHERE id=?1 AND deleted_at IS NULL)",
        params![material_id],
        |row| row.get(0),
    )?;
    if !material_ok {
        return Err(DbError::NotFound("教学材料不存在或已删除".into()));
    }
    tx.execute(
        "INSERT OR IGNORE INTO session_materials (id,session_id,material_id,created_at)
         VALUES (?1,?2,?3,?4)",
        params![random_id("sesmat"), session_id, material_id, now],
    )?;
    Ok(())
}

pub fn unlink_session_material(
    tx: &Transaction<'_>,
    teacher_id: &str,
    session_id: &str,
    material_id: &str,
) -> DbResult<()> {
    let _ = session_by_id(tx, teacher_id, session_id)?;
    tx.execute(
        "DELETE FROM session_materials WHERE session_id=?1 AND material_id=?2",
        params![session_id, material_id],
    )?;
    Ok(())
}

// ---------- 工作任务写操作 ----------

pub fn create_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &WorkTaskCreateRequest,
    now: &str,
) -> DbResult<WorkTaskDto> {
    let id = random_id("wtask");
    tx.execute(
        "INSERT INTO work_tasks
           (id,teacher_id,category,title,detail,source,source_ref_id,session_id,class_id,
            priority,status,due_at,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'todo',?11,?12,?12)",
        params![
            id,
            teacher_id,
            request.category,
            request.title.trim(),
            request.detail,
            request.source.as_deref().unwrap_or("manual"),
            request.source_ref_id,
            request.session_id,
            request.class_id,
            request.priority.as_deref().unwrap_or("normal"),
            request.due_at,
            now,
        ],
    )?;
    task_by_id(tx, teacher_id, &id)
}

pub fn update_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &WorkTaskUpdateRequest,
    now: &str,
) -> DbResult<WorkTaskDto> {
    let _ = task_by_id(tx, teacher_id, &request.id)?;
    tx.execute(
        "UPDATE work_tasks
            SET title=coalesce(?2,title),
                detail=CASE WHEN ?3 IS NULL THEN detail ELSE nullif(?3,'') END,
                category=coalesce(?4,category),
                priority=coalesce(?5,priority),
                due_at=CASE WHEN ?6 IS NULL THEN due_at ELSE nullif(?6,'') END,
                session_id=coalesce(?7,session_id),
                class_id=coalesce(?8,class_id),
                updated_at=?9, row_version=row_version+1
          WHERE id=?1 AND teacher_id=?10 AND deleted_at IS NULL",
        params![
            request.id,
            request.title.as_deref().map(str::trim),
            request.detail,
            request.category,
            request.priority,
            request.due_at,
            request.session_id,
            request.class_id,
            now,
            teacher_id,
        ],
    )?;
    task_by_id(tx, teacher_id, &request.id)
}

pub fn complete_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    now: &str,
) -> DbResult<WorkTaskDto> {
    let _ = task_by_id(tx, teacher_id, id)?;
    tx.execute(
        "UPDATE work_tasks SET status='done', completed_at=?2, updated_at=?2, row_version=row_version+1
          WHERE id=?1",
        params![id, now],
    )?;
    task_by_id(tx, teacher_id, id)
}

pub fn postpone_task(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    due_at: &str,
    now: &str,
) -> DbResult<WorkTaskDto> {
    let _ = task_by_id(tx, teacher_id, id)?;
    tx.execute(
        "UPDATE work_tasks
            SET due_at=?2, status=CASE WHEN status='done' THEN 'todo' ELSE status END,
                completed_at=CASE WHEN status='done' THEN NULL ELSE completed_at END,
                updated_at=?3, row_version=row_version+1
          WHERE id=?1",
        params![id, due_at, now],
    )?;
    task_by_id(tx, teacher_id, id)
}

pub fn list_tasks(
    connection: &Connection,
    teacher_id: &str,
    request: &WorkTaskListRequest,
) -> DbResult<Vec<WorkTaskDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {TASK_COLUMNS}{TASK_FROM}
          WHERE t.teacher_id=?1 AND t.deleted_at IS NULL
            AND (?2 IS NULL OR t.status=?2)
            AND (?3 IS NULL OR t.category=?3)
            AND (?4 IS NULL OR (
                  (t.status<>'done' AND t.due_at IS NOT NULL AND substr(t.due_at,1,10)<=?4)
                  OR (t.status='done' AND substr(t.completed_at,1,10)=?4)
                  OR (t.due_at IS NULL AND t.status<>'done')
                ))
          ORDER BY (t.status='done'), (t.due_at IS NULL), t.due_at, t.created_at DESC
          LIMIT 300"
    ))?;
    let rows = statement.query_map(
        params![teacher_id, request.status, request.category, request.date],
        task_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 幂等生成课前准备任务：先物化 [from,to] 的实例，再为每个待上实例补一条备课任务，
/// 并清理已停课实例遗留的自动任务。返回 (created, removed)。
pub fn sync_prep_tasks(
    tx: &Transaction<'_>,
    teacher_id: &str,
    from: &str,
    to: &str,
    now: &str,
) -> DbResult<(usize, usize)> {
    ensure_sessions(tx, teacher_id, from, to, now)?;
    let created = tx.execute(
        "INSERT OR IGNORE INTO work_tasks
           (id,teacher_id,category,title,detail,source,session_id,class_id,priority,status,
            due_at,created_at,updated_at)
         SELECT 'wtask-' || lower(hex(randomblob(16))), cs.teacher_id, 'prep',
                '备课：' || c.name || coalesce(' ' || sub.name, '')
                  || CASE WHEN cs.period_no IS NOT NULL THEN ' 第' || cs.period_no || '节' ELSE '' END,
                CASE WHEN cs.lesson_id IS NOT NULL THEN '已关联教案' ELSE '尚未关联教案' END,
                'schedule', cs.id, cs.class_id, 'normal', 'todo',
                CASE WHEN cs.start_time IS NOT NULL
                     THEN cs.session_date || 'T' || cs.start_time
                     ELSE cs.session_date END,
                ?3, ?3
           FROM class_sessions cs
           JOIN classes c ON c.id = cs.class_id
           LEFT JOIN subjects sub ON sub.id = cs.subject_id
          WHERE cs.teacher_id=?1 AND cs.session_date BETWEEN ?2 AND ?4
            AND cs.status='planned' AND cs.session_kind IN ('regular','makeup')
            AND cs.prep_status<>'done'",
        params![teacher_id, from, now, to],
    )?;
    let removed = tx.execute(
        "UPDATE work_tasks SET deleted_at=?2, updated_at=?2
          WHERE teacher_id=?1 AND source='schedule' AND category='prep' AND deleted_at IS NULL
            AND session_id IN (SELECT id FROM class_sessions WHERE status='cancelled')",
        params![teacher_id, now],
    )?;
    Ok((created, removed))
}

// ---------- 随手记录写操作 ----------

pub fn create_note(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &QuickNoteCreateRequest,
    now: &str,
) -> DbResult<QuickNoteDto> {
    let id = random_id("note");
    tx.execute(
        "INSERT INTO quick_notes (id,teacher_id,content,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?4)",
        params![id, teacher_id, request.content.trim(), now],
    )?;
    note_by_id(tx, teacher_id, &id)
}

pub fn list_notes(
    connection: &Connection,
    teacher_id: &str,
    include_filed: bool,
    limit: i64,
) -> DbResult<Vec<QuickNoteDto>> {
    let mut statement = connection.prepare(
        "SELECT id,teacher_id,content,filed_kind,filed_ref_id,created_at,updated_at
           FROM quick_notes
          WHERE teacher_id=?1 AND deleted_at IS NULL
            AND (?2 OR filed_kind IS NULL)
          ORDER BY created_at DESC, id DESC
          LIMIT ?3",
    )?;
    let rows = statement.query_map(params![teacher_id, include_filed, limit], note_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn delete_note(tx: &Transaction<'_>, teacher_id: &str, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE quick_notes SET deleted_at=?2, updated_at=?2
          WHERE id=?1 AND teacher_id=?3 AND deleted_at IS NULL",
        params![id, now, teacher_id],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("随手记录不存在或已删除".into()));
    }
    Ok(())
}

pub fn mark_note_filed(
    tx: &Transaction<'_>,
    teacher_id: &str,
    note_id: &str,
    filed_kind: &str,
    filed_ref_id: &str,
    now: &str,
) -> DbResult<QuickNoteDto> {
    tx.execute(
        "UPDATE quick_notes SET filed_kind=?2, filed_ref_id=?3, updated_at=?4
          WHERE id=?1 AND teacher_id=?5 AND deleted_at IS NULL",
        params![note_id, filed_kind, filed_ref_id, now, teacher_id],
    )?;
    note_by_id(tx, teacher_id, note_id)
}
