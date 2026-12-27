//! 课程表与课程工作区：基础课表规则 + 特殊日期调整 + 课程实例 + 工作任务 + 随手记录
use crate::{new_id, now_ts, Core, CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

// ---------- 日期工具（无外部依赖） ----------
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn parse_date(s: &str) -> Result<(i64, i64, i64)> {
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 {
        return Err(CoreError::validation(format!("日期格式应为 YYYY-MM-DD：{s}")));
    }
    Ok((
        p[0].parse().map_err(|_| CoreError::validation("日期年份不对"))?,
        p[1].parse().map_err(|_| CoreError::validation("日期月份不对"))?,
        p[2].parse().map_err(|_| CoreError::validation("日期日不对"))?,
    ))
}

pub fn fmt_date(y: i64, m: i64, d: i64) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn add_days(date: &str, n: i64) -> Result<String> {
    let (y, m, d) = parse_date(date)?;
    let (yy, mm, dd) = civil_from_days(days_from_civil(y, m, d) + n);
    Ok(fmt_date(yy, mm, dd))
}

/// ISO 星期：周一=1 … 周日=7
pub fn iso_weekday(date: &str) -> Result<i64> {
    let (y, m, d) = parse_date(date)?;
    let z = days_from_civil(y, m, d);
    let sun0 = (z + 4).rem_euclid(7); // 1970-01-01 是周四
    Ok((sun0 + 6) % 7 + 1)
}

// ---------- DTO ----------
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRule {
    pub id: String,
    pub semester_id: String,
    pub assignment_id: String,
    pub class_name: Option<String>,
    pub subject_name: Option<String>,
    pub weekday: i64,
    pub period_no: i64,
    pub start_time: String,
    pub end_time: String,
    pub room: Option<String>,
    pub lesson_id: Option<String>,
    pub chapter_id: Option<String>,
    pub span_periods: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverride {
    pub id: String,
    pub rule_id: Option<String>,
    pub date: String,
    pub kind: String,
    pub new_date: Option<String>,
    pub new_start_time: Option<String>,
    pub new_end_time: Option<String>,
    pub substitute_assignment_id: Option<String>,
    pub room: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub rule_id: Option<String>,
    pub override_id: Option<String>,
    pub assignment_id: String,
    pub class_id: String,
    pub class_name: Option<String>,
    pub subject_id: Option<String>,
    pub subject_name: Option<String>,
    pub date: String,
    pub period_no: i64,
    pub start_time: String,
    pub end_time: String,
    pub room: Option<String>,
    pub lesson_id: Option<String>,
    pub lesson_title: Option<String>,
    pub lesson_version_id: Option<String>,
    pub status: String,
    pub prep_status: String,
    pub prep_note: Option<String>,
    pub taught_content: Option<String>,
    pub unfinished: Option<String>,
    pub reflection: Option<String>,
    pub next_adjustments: Option<String>,
    pub observation: Option<String>,
    pub homework: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTask {
    pub id: String,
    pub category: String,
    pub title: String,
    pub detail: Option<String>,
    pub source: String,
    pub session_id: Option<String>,
    pub lesson_id: Option<String>,
    pub due_at: Option<String>,
    pub priority: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNote {
    pub id: String,
    pub content: String,
    pub status: String,
    pub filed_task_id: Option<String>,
    pub created_at: i64,
}

const SESSION_SQL: &str = "SELECT s.id, s.rule_id, s.override_id, s.assignment_id, s.class_id, c.name, s.subject_id, sub.name,
    s.date, s.period_no, s.start_time, s.end_time, s.room, s.lesson_id, l.title, s.lesson_version_id,
    s.status, s.prep_status, s.prep_note, s.taught_content, s.unfinished, s.reflection, s.next_adjustments, s.observation, s.homework
 FROM class_sessions s
 LEFT JOIN classes c ON c.id = s.class_id
 LEFT JOIN subjects sub ON sub.id = s.subject_id
 LEFT JOIN lessons l ON l.id = s.lesson_id";

fn parse_session(row: &rusqlite::Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?, rule_id: row.get(1)?, override_id: row.get(2)?, assignment_id: row.get(3)?,
        class_id: row.get(4)?, class_name: row.get(5)?, subject_id: row.get(6)?, subject_name: row.get(7)?,
        date: row.get(8)?, period_no: row.get(9)?, start_time: row.get(10)?, end_time: row.get(11)?,
        room: row.get(12)?, lesson_id: row.get(13)?, lesson_title: row.get(14)?, lesson_version_id: row.get(15)?,
        status: row.get(16)?, prep_status: row.get(17)?, prep_note: row.get(18)?, taught_content: row.get(19)?,
        unfinished: row.get(20)?, reflection: row.get(21)?, next_adjustments: row.get(22)?,
        observation: row.get(23)?, homework: row.get(24)?,
    })
}

impl Core {
    // ---------- 课表规则 ----------
    pub fn create_rule(&self, semester_id: &str, assignment_id: &str, weekday: i64, period_no: i64, start_time: &str, end_time: &str, room: Option<&str>, lesson_id: Option<&str>, span_periods: i64) -> Result<ScheduleRule> {
        if !(1..=7).contains(&weekday) {
            return Err(CoreError::validation("星期必须在 1 到 7 之间"));
        }
        let id = new_id("rul");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO schedule_rules (id, semester_id, assignment_id, weekday, period_no, start_time, end_time, room, lesson_id, span_periods, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
            params![id, semester_id, assignment_id, weekday, period_no, start_time, end_time, room, lesson_id, span_periods, now],
        )?;
        drop(conn);
        self.list_rules(Some(semester_id))?.into_iter().find(|r| r.id == id).ok_or_else(|| CoreError::not_found("课表规则创建后未找到"))
    }

    pub fn list_rules(&self, semester_id: Option<&str>) -> Result<Vec<ScheduleRule>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT r.id, r.semester_id, r.assignment_id, c.name, s.name, r.weekday, r.period_no, r.start_time, r.end_time, r.room, r.lesson_id, r.chapter_id, r.span_periods
             FROM schedule_rules r
             JOIN teaching_assignments a ON a.id = r.assignment_id
             LEFT JOIN classes c ON c.id = a.class_id
             LEFT JOIN subjects s ON s.id = a.subject_id
             WHERE r.deleted_at IS NULL AND (?1 IS NULL OR r.semester_id = ?1)
             ORDER BY r.weekday, r.period_no",
        )?;
        let rows = stmt.query_map(params![semester_id], |r| Ok(ScheduleRule {
            id: r.get(0)?, semester_id: r.get(1)?, assignment_id: r.get(2)?, class_name: r.get(3)?,
            subject_name: r.get(4)?, weekday: r.get(5)?, period_no: r.get(6)?, start_time: r.get(7)?,
            end_time: r.get(8)?, room: r.get(9)?, lesson_id: r.get(10)?, chapter_id: r.get(11)?, span_periods: r.get(12)?,
        }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_rule(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE schedule_rules SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    // ---------- 特殊日期调整 ----------
    pub fn create_override(&self, rule_id: Option<&str>, date: &str, kind: &str, new_date: Option<&str>, new_start_time: Option<&str>, new_end_time: Option<&str>, substitute_assignment_id: Option<&str>, room: Option<&str>, note: Option<&str>) -> Result<ScheduleOverride> {
        parse_date(date)?;
        let id = new_id("ovr");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO schedule_overrides (id, rule_id, date, kind, new_date, new_start_time, new_end_time, substitute_assignment_id, room, note, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![id, rule_id, date, kind, new_date, new_start_time, new_end_time, substitute_assignment_id, room, note, now_ts()],
        )?;
        Ok(ScheduleOverride {
            id, rule_id: rule_id.map(str::to_string), date: date.into(), kind: kind.into(),
            new_date: new_date.map(str::to_string), new_start_time: new_start_time.map(str::to_string),
            new_end_time: new_end_time.map(str::to_string), substitute_assignment_id: substitute_assignment_id.map(str::to_string),
            room: room.map(str::to_string), note: note.map(str::to_string),
        })
    }

    pub fn list_overrides(&self, from: &str, to: &str) -> Result<Vec<ScheduleOverride>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, rule_id, date, kind, new_date, new_start_time, new_end_time, substitute_assignment_id, room, note
             FROM schedule_overrides WHERE deleted_at IS NULL AND date BETWEEN ?1 AND ?2 ORDER BY date",
        )?;
        let rows = stmt.query_map(params![from, to], |r| Ok(ScheduleOverride {
            id: r.get(0)?, rule_id: r.get(1)?, date: r.get(2)?, kind: r.get(3)?, new_date: r.get(4)?,
            new_start_time: r.get(5)?, new_end_time: r.get(6)?, substitute_assignment_id: r.get(7)?,
            room: r.get(8)?, note: r.get(9)?,
        }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_override(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE schedule_overrides SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    // ---------- 课程实例物化 ----------
    /// 把 [from, to] 内的规则+调整物化为 class_sessions 行（幂等；不覆盖已有课堂记录）
    pub fn materialize_sessions(&self, from: &str, to: &str) -> Result<Vec<Session>> {
        parse_date(from)?;
        parse_date(to)?;
        if to < from {
            return Err(CoreError::validation("结束日期不能早于开始日期"));
        }
        let span_days = days_from_civil(parse_date(to)?.0, parse_date(to)?.1, parse_date(to)?.2)
            - days_from_civil(parse_date(from)?.0, parse_date(from)?.1, parse_date(from)?.2);
        if span_days > 62 {
            return Err(CoreError::validation("单次物化区间不能超过 62 天"));
        }
        // 学期边界
        let semesters = self.list_semesters()?;
        let rules = self.list_rules(None)?;
        let overrides = self.list_overrides(from, &add_days(to, 62)?)?;
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        for rule in &rules {
            let sem = semesters.iter().find(|s| s.id == rule.semester_id);
            let (sem_start, sem_end) = match sem {
                Some(s) => (s.start_date.clone(), s.end_date.clone()),
                None => continue,
            };
            let mut date = from.to_string();
            loop {
                if date >= sem_start && date <= sem_end && iso_weekday(&date)? == rule.weekday {
                    let day_overrides: Vec<&ScheduleOverride> = overrides.iter().filter(|o| o.rule_id.as_deref() == Some(rule.id.as_str()) && o.date == date).collect();
                    let swapped = day_overrides.iter().find(|o| o.kind == "swap");
                    let cancelled = day_overrides.iter().any(|o| o.kind == "cancel");
                    if swapped.is_none() {
                        let sub = day_overrides.iter().find(|o| o.kind == "substitute").and_then(|o| o.substitute_assignment_id.clone());
                        let room_ov = day_overrides.iter().find(|o| o.kind == "room").and_then(|o| o.room.clone());
                        let (assignment_id, class_id, subject_id) = match &sub {
                            Some(aid) => self.assignment_class_subject(&conn, aid)?,
                            None => self.assignment_class_subject(&conn, &rule.assignment_id)?,
                        };
                        let status = if cancelled { "cancelled" } else { "planned" };
                        conn.execute(
                            "INSERT INTO class_sessions (id, rule_id, semester_id, assignment_id, class_id, subject_id, date, period_no, start_time, end_time, room, lesson_id, status, created_at, updated_at)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14)
                             ON CONFLICT(rule_id, date) DO UPDATE SET
                               room = excluded.room, start_time = excluded.start_time, end_time = excluded.end_time,
                               assignment_id = excluded.assignment_id,
                               status = CASE WHEN class_sessions.status = 'taught' THEN 'taught' ELSE excluded.status END,
                               updated_at = excluded.updated_at",
                            params![new_id("ses"), rule.id, rule.semester_id, assignment_id, class_id, subject_id,
                                    date, rule.period_no, rule.start_time, rule.end_time,
                                    room_ov.or_else(|| rule.room.clone()), rule.lesson_id, status, now],
                        )?;
                        // 关联教案时锁定当前版本快照
                        if rule.lesson_id.is_some() {
                            conn.execute(
                                "UPDATE class_sessions SET lesson_version_id = (SELECT current_version_id FROM lessons WHERE id = class_sessions.lesson_id)
                                 WHERE rule_id = ?1 AND date = ?2 AND lesson_version_id IS NULL",
                                params![rule.id, date],
                            )?;
                        }
                    }
                }
                if date == to { break; }
                date = add_days(&date, 1)?;
            }
            // 调课：目标日期生成实例（原日期不生成，已在上面跳过）
            for ov in overrides.iter().filter(|o| o.rule_id.as_deref() == Some(rule.id.as_str()) && o.kind == "swap") {
                if let Some(nd) = &ov.new_date {
                    if nd.as_str() >= from && nd.as_str() <= to {
                        let (assignment_id, class_id, subject_id) = self.assignment_class_subject(&conn, &rule.assignment_id)?;
                        conn.execute(
                            "INSERT INTO class_sessions (id, rule_id, override_id, semester_id, assignment_id, class_id, subject_id, date, period_no, start_time, end_time, room, lesson_id, status, created_at, updated_at)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'planned',?14,?14)
                             ON CONFLICT(rule_id, date) DO NOTHING",
                            params![new_id("ses"), rule.id, ov.id, rule.semester_id, assignment_id, class_id, subject_id,
                                    nd, rule.period_no,
                                    ov.new_start_time.clone().unwrap_or_else(|| rule.start_time.clone()),
                                    ov.new_end_time.clone().unwrap_or_else(|| rule.end_time.clone()),
                                    ov.room.clone().or_else(|| rule.room.clone()), rule.lesson_id, now],
                        )?;
                    }
                }
            }
        }
        // 无规则的补课/考试/活动占用：override 自带任教关系
        for ov in overrides.iter().filter(|o| o.rule_id.is_none() && matches!(o.kind.as_str(), "makeup" | "extra" | "exam" | "activity")) {
            if ov.date.as_str() < from || ov.date.as_str() > to {
                continue;
            }
            if let Some(aid) = &ov.substitute_assignment_id {
                let exists: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM class_sessions WHERE override_id = ?1)",
                    [&ov.id], |r| r.get(0))?;
                if !exists {
                    let (assignment_id, class_id, subject_id) = self.assignment_class_subject(&conn, aid)?;
                    conn.execute(
                        "INSERT INTO class_sessions (id, override_id, assignment_id, class_id, subject_id, date, period_no, start_time, end_time, room, status, created_at, updated_at)
                         VALUES (?1,?2,?3,?4,?5,?6,1,?7,?8,?9,'planned',?10,?10)",
                        params![new_id("ses"), ov.id, assignment_id, class_id, subject_id, ov.date,
                                ov.new_start_time.clone().unwrap_or_else(|| "08:00".into()),
                                ov.new_end_time.clone().unwrap_or_else(|| "08:45".into()),
                                ov.room, now],
                    )?;
                }
            }
        }
        drop(conn);
        self.list_sessions(from, to)
    }

    fn assignment_class_subject(&self, conn: &rusqlite::Connection, assignment_id: &str) -> Result<(String, String, Option<String>)> {
        let row = conn.query_row(
            "SELECT class_id, subject_id FROM teaching_assignments WHERE id = ?1",
            [assignment_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        ).optional()?;
        match row {
            Some((class_id, subject_id)) => Ok((assignment_id.to_string(), class_id, subject_id)),
            None => Err(CoreError::not_found("任教关系不存在")),
        }
    }

    pub fn list_sessions(&self, from: &str, to: &str) -> Result<Vec<Session>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SESSION_SQL} WHERE s.date BETWEEN ?1 AND ?2 ORDER BY s.date, s.start_time, s.period_no"))?;
        let rows = stmt.query_map(params![from, to], parse_session)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn get_session(&self, id: &str) -> Result<Session> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(&format!("{SESSION_SQL} WHERE s.id = ?1"), [id], parse_session)
            .optional()?
            .ok_or_else(|| CoreError::not_found("课程实例不存在"))
    }

    /// 关联教案并锁定当前版本快照；之后教案再改版，本节课保留当时版本
    pub fn session_link_lesson(&self, session_id: &str, lesson_id: &str) -> Result<Session> {
        let lesson = self.get_lesson(lesson_id)?;
        let version_id = lesson.current_version_id.clone().ok_or_else(|| CoreError::validation("教案尚无版本"))?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE class_sessions SET lesson_id = ?1, lesson_version_id = ?2, updated_at = ?3 WHERE id = ?4",
            params![lesson_id, version_id, now_ts(), session_id],
        )?;
        drop(conn);
        self.get_session(session_id)
    }

    pub fn session_set_prep(&self, session_id: &str, prep_status: &str, prep_note: Option<&str>) -> Result<Session> {
        if !matches!(prep_status, "none" | "preparing" | "prepared") {
            return Err(CoreError::validation("准备状态不对"));
        }
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE class_sessions SET prep_status = ?1, prep_note = ?2, updated_at = ?3 WHERE id = ?4",
            params![prep_status, prep_note, now_ts(), session_id],
        )?;
        drop(conn);
        self.get_session(session_id)
    }

    /// 课中/课后记录保存（部分字段更新；mark_taught 为真时状态置 taught）
    #[allow(clippy::too_many_arguments)]
    pub fn session_save_record(&self, session_id: &str, taught_content: Option<&str>, unfinished: Option<&str>, reflection: Option<&str>, next_adjustments: Option<&str>, observation: Option<&str>, homework: Option<&str>, mark_taught: bool) -> Result<Session> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE class_sessions SET
               taught_content = COALESCE(?1, taught_content),
               unfinished = COALESCE(?2, unfinished),
               reflection = COALESCE(?3, reflection),
               next_adjustments = COALESCE(?4, next_adjustments),
               observation = COALESCE(?5, observation),
               homework = COALESCE(?6, homework),
               status = CASE WHEN ?7 THEN 'taught' ELSE status END,
               updated_at = ?8
             WHERE id = ?9",
            params![taught_content, unfinished, reflection, next_adjustments, observation, homework, mark_taught as i64, now_ts(), session_id],
        )?;
        drop(conn);
        self.get_session(session_id)
    }

    pub fn session_link_material(&self, session_id: &str, material_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO session_materials (id, session_id, material_id, created_at) VALUES (?1,?2,?3,?4)",
            params![new_id("smt"), session_id, material_id, now_ts()],
        )?;
        Ok(())
    }

    pub fn session_materials(&self, session_id: &str) -> Result<Vec<crate::library::Material>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.id, m.title, m.kind, m.attachment_id, m.url, m.note FROM session_materials sm
             JOIN teaching_materials m ON m.id = sm.material_id WHERE sm.session_id = ?1 ORDER BY sm.created_at",
        )?;
        let rows = stmt.query_map([session_id], |r| Ok(crate::library::Material {
            id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?, attachment_id: r.get(3)?, url: r.get(4)?, note: r.get(5)?,
        }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 教学连续性：同班同学科、本节之前最近一节已上课程的遗留（未完成/下次调整/反思）
    pub fn previous_session(&self, session_id: &str) -> Result<Option<Session>> {
        let cur = self.get_session(session_id)?;
        let conn = self.conn.lock().unwrap();
        let found = conn.query_row(
            &format!("{SESSION_SQL} WHERE s.class_id = ?1 AND s.subject_id IS ?2 AND s.status = 'taught'
                      AND (s.date < ?3 OR (s.date = ?3 AND s.period_no < ?4)) AND s.id != ?5
                      ORDER BY s.date DESC, s.period_no DESC LIMIT 1"),
            params![cur.class_id, cur.subject_id, cur.date, cur.period_no, cur.id],
            parse_session,
        ).optional()?;
        Ok(found)
    }

    pub fn class_subject_history(&self, class_id: &str, subject_id: Option<&str>, limit: i64) -> Result<Vec<Session>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{SESSION_SQL} WHERE s.class_id = ?1 AND s.subject_id IS ?2 AND s.status = 'taught' ORDER BY s.date DESC, s.period_no DESC LIMIT ?3"
        ))?;
        let rows = stmt.query_map(params![class_id, subject_id, limit], parse_session)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---------- 工作任务 ----------
    pub fn create_task(&self, teacher_id: Option<&str>, category: &str, title: &str, detail: Option<&str>, source: &str, session_id: Option<&str>, lesson_id: Option<&str>, due_at: Option<&str>, priority: i64) -> Result<WorkTask> {
        if title.trim().is_empty() {
            return Err(CoreError::validation("任务标题不能为空"));
        }
        let id = new_id("tsk");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO work_tasks (id, teacher_id, category, title, detail, source, session_id, lesson_id, due_at, priority, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
            params![id, teacher_id, category, title.trim(), detail, source, session_id, lesson_id, due_at, priority, now],
        )?;
        Ok(WorkTask { id, category: category.into(), title: title.trim().into(), detail: detail.map(str::to_string), source: source.into(), session_id: session_id.map(str::to_string), lesson_id: lesson_id.map(str::to_string), due_at: due_at.map(str::to_string), priority, status: "open".into() })
    }

    pub fn list_tasks(&self, include_done: bool) -> Result<Vec<WorkTask>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, category, title, detail, source, session_id, lesson_id, due_at, priority, status
             FROM work_tasks WHERE deleted_at IS NULL AND (?1 OR status = 'open')
             ORDER BY (due_at IS NULL), due_at, priority DESC, created_at",
        )?;
        let rows = stmt.query_map(params![include_done as i64], |r| Ok(WorkTask {
            id: r.get(0)?, category: r.get(1)?, title: r.get(2)?, detail: r.get(3)?, source: r.get(4)?,
            session_id: r.get(5)?, lesson_id: r.get(6)?, due_at: r.get(7)?, priority: r.get(8)?, status: r.get(9)?,
        }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn update_task(&self, id: &str, title: Option<&str>, category: Option<&str>, due_at: Option<Option<&str>>, priority: Option<i64>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(t) = title { conn.execute("UPDATE work_tasks SET title = ?1, updated_at = ?2 WHERE id = ?3", params![t, now_ts(), id])?; }
        if let Some(c) = category { conn.execute("UPDATE work_tasks SET category = ?1, updated_at = ?2 WHERE id = ?3", params![c, now_ts(), id])?; }
        if let Some(d) = due_at { conn.execute("UPDATE work_tasks SET due_at = ?1, updated_at = ?2 WHERE id = ?3", params![d, now_ts(), id])?; }
        if let Some(p) = priority { conn.execute("UPDATE work_tasks SET priority = ?1, updated_at = ?2 WHERE id = ?3", params![p, now_ts(), id])?; }
        Ok(())
    }

    pub fn complete_task(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE work_tasks SET status = 'done', done_at = ?1, updated_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    pub fn postpone_task(&self, id: &str, days: i64, today: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let due: Option<String> = conn.query_row("SELECT due_at FROM work_tasks WHERE id = ?1", [id], |r| r.get(0)).optional()?.flatten();
        let base = due.unwrap_or_else(|| today.to_string());
        let new_due = add_days(&base, days)?;
        conn.execute("UPDATE work_tasks SET due_at = ?1, updated_at = ?2 WHERE id = ?3", params![new_due, now_ts(), id])?;
        Ok(())
    }

    pub fn delete_task(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE work_tasks SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    /// 幂等生成课前准备任务：未来 days 天内未准备好（无教案或未标 prepared）的计划课程各一条
    pub fn sync_prep_tasks(&self, teacher_id: Option<&str>, today: &str, days: i64) -> Result<i64> {
        let until = add_days(today, days)?;
        let sessions = self.materialize_sessions(today, &until)?;
        let conn = self.conn.lock().unwrap();
        let mut created = 0i64;
        for s in sessions.iter().filter(|s| s.status == "planned" && s.date >= today.to_string()) {
            if s.lesson_id.is_some() && s.prep_status == "prepared" {
                continue;
            }
            let title = format!(
                "备课：{} {} {} 第{}节",
                s.class_name.clone().unwrap_or_default(),
                s.subject_name.clone().unwrap_or_default(),
                s.date,
                s.period_no
            );
            let n = conn.execute(
                "INSERT OR IGNORE INTO work_tasks (id, teacher_id, category, title, source, source_ref, session_id, due_at, priority, created_at, updated_at)
                 VALUES (?1,?2,'prep',?3,'schedule_auto',?4,?5,?6,1,?7,?7)",
                params![new_id("tsk"), teacher_id, title, s.id, s.id, s.date, now_ts()],
            )?;
            created += n as i64;
        }
        Ok(created)
    }

    // ---------- 随手记录 ----------
    pub fn create_note(&self, teacher_id: Option<&str>, content: &str) -> Result<QuickNote> {
        if content.trim().is_empty() {
            return Err(CoreError::validation("记录内容不能为空"));
        }
        let id = new_id("nte");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO quick_notes (id, teacher_id, content, created_at) VALUES (?1,?2,?3,?4)",
            params![id, teacher_id, content.trim(), now],
        )?;
        Ok(QuickNote { id, content: content.trim().into(), status: "inbox".into(), filed_task_id: None, created_at: now })
    }

    pub fn list_notes(&self) -> Result<Vec<QuickNote>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, content, status, filed_task_id, created_at FROM quick_notes WHERE deleted_at IS NULL ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok(QuickNote { id: r.get(0)?, content: r.get(1)?, status: r.get(2)?, filed_task_id: r.get(3)?, created_at: r.get(4)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_note(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE quick_notes SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    /// 把随手记归档为一条工作任务
    pub fn file_note_as_task(&self, note_id: &str, teacher_id: Option<&str>, category: &str) -> Result<WorkTask> {
        let conn = self.conn.lock().unwrap();
        let content: Option<String> = conn.query_row("SELECT content FROM quick_notes WHERE id = ?1 AND deleted_at IS NULL", [note_id], |r| r.get(0)).optional()?;
        let content = content.ok_or_else(|| CoreError::not_found("随手记不存在"))?;
        drop(conn);
        let title: String = content.chars().take(40).collect();
        let task = self.create_task(teacher_id, category, &title, Some(&content), "manual", None, None, None, 0)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE quick_notes SET status = 'filed', filed_task_id = ?1 WHERE id = ?2",
            params![task.id, note_id],
        )?;
        Ok(task)
    }
}
