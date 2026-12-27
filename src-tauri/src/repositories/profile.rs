//! 教师档案 / 个人资料 / 本地密码 的 SQL 层。
//! 密码哈希由 services 层生成并传入；本层只负责存取 PHC 串，不做任何校验。
use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

#[derive(Clone, Debug, PartialEq)]
pub struct TeacherProfile {
    pub id: String,
    pub name: String,
    pub staff_no: Option<String>,
    pub title: Option<String>,
    pub primary_subject_id: Option<String>,
    pub avatar_attachment_id: Option<String>,
    pub teaching_years: Option<i64>,
    pub grade_scope: Option<String>,
    pub duty: Option<String>,
    pub bio: Option<String>,
    pub status: String,
    pub password_hash: Option<String>,
    pub password_algo: Option<String>,
    pub password_updated_at: Option<String>,
    pub startup_lock: bool,
    pub created_at: String,
    pub updated_at: String,
}

const PROFILE_COLUMNS: &str = "id, staff_no, name, title, primary_subject_id, avatar_attachment_id,
       teaching_years, grade_scope, duty, bio, status, password_hash, password_algo,
       password_updated_at, startup_lock, created_at, updated_at";

pub fn get(connection: &Connection, id: &str) -> DbResult<TeacherProfile> {
    connection
        .query_row(
            &format!("SELECT {PROFILE_COLUMNS} FROM teachers WHERE id=?1 AND deleted_at IS NULL"),
            params![id],
            map_profile,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound(format!("teacher {id}")),
            other => DbError::Sqlite(other),
        })
}

pub fn list(connection: &Connection) -> DbResult<Vec<TeacherProfile>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {PROFILE_COLUMNS} FROM teachers WHERE deleted_at IS NULL ORDER BY created_at, id"
    ))?;
    let rows = statement.query_map([], map_profile)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn current_id(connection: &Connection) -> DbResult<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT value FROM app_meta WHERE key='self_teacher_id'",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

/// 写入当前教师指针；不存在则插入。同一事务内完成，切换教师原子生效。
pub fn set_current_id(tx: &Transaction<'_>, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE app_meta SET value=?2, updated_at=?3 WHERE key='self_teacher_id'",
        params![id, now],
    )?;
    if changed == 0 {
        tx.execute(
            "INSERT INTO app_meta (key, value, updated_at) VALUES ('self_teacher_id', ?1, ?2)",
            params![id, now],
        )?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct ProfilePatch<'a> {
    pub name: Option<&'a str>,
    pub title: Option<&'a str>,
    pub primary_subject_id: Option<&'a str>,
    pub avatar_attachment_id: Option<&'a str>,
    pub teaching_years: Option<Option<i64>>,
    pub grade_scope: Option<&'a str>,
    pub duty: Option<&'a str>,
    pub bio: Option<&'a str>,
}

/// 空串视为清空；None 表示不改。COALESCE/NULLIF 保证留空是有效操作而不是被忽略。
pub fn update_profile(tx: &Transaction<'_>, id: &str, patch: &ProfilePatch<'_>, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE teachers SET
            name                = COALESCE(?2, name),
            title               = CASE WHEN ?3 IS NULL THEN title ELSE NULLIF(?3,'') END,
            primary_subject_id  = CASE WHEN ?4 IS NULL THEN primary_subject_id ELSE NULLIF(?4,'') END,
            avatar_attachment_id= CASE WHEN ?5 IS NULL THEN avatar_attachment_id ELSE NULLIF(?5,'') END,
            teaching_years      = CASE WHEN ?6 IS NULL THEN teaching_years ELSE ?7 END,
            grade_scope         = CASE WHEN ?8 IS NULL THEN grade_scope ELSE NULLIF(?8,'') END,
            duty                = CASE WHEN ?9 IS NULL THEN duty ELSE NULLIF(?9,'') END,
            bio                 = CASE WHEN ?10 IS NULL THEN bio ELSE NULLIF(?10,'') END,
            updated_at          = ?11
          WHERE id=?1 AND deleted_at IS NULL",
        params![
            id,
            patch.name,
            patch.title,
            patch.primary_subject_id,
            patch.avatar_attachment_id,
            patch.teaching_years.map(|_| 1i64),
            patch.teaching_years.unwrap_or(None),
            patch.grade_scope,
            patch.duty,
            patch.bio,
            now,
        ],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("teacher {id}")));
    }
    Ok(())
}

pub fn set_password(tx: &Transaction<'_>, id: &str, hash: Option<&str>, algo: Option<&str>, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE teachers
            SET password_hash=?2, password_algo=?3, password_updated_at=?4, updated_at=?4
          WHERE id=?1 AND deleted_at IS NULL",
        params![id, hash, algo, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("teacher {id}")));
    }
    Ok(())
}

pub fn set_startup_lock(tx: &Transaction<'_>, id: &str, enabled: bool, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE teachers SET startup_lock=?2, updated_at=?3 WHERE id=?1 AND deleted_at IS NULL",
        params![id, enabled as i64, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("teacher {id}")));
    }
    Ok(())
}

pub fn soft_delete(tx: &Transaction<'_>, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE teachers SET deleted_at=?2, updated_at=?2 WHERE id=?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("teacher {id}")));
    }
    Ok(())
}

/// 彻底删除前的归属统计（只数归属该教师的行，用于删除确认界面与事务内二次校验）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeacherScopeCounts {
    pub classes: i64,
    pub students: i64,
    pub textbooks: i64,
    pub lessons: i64,
    pub open_lessons: i64,
    pub schedule_occurrences: i64,
    pub admin_tasks: i64,
    pub quick_notes: i64,
    pub growth_log: i64,
    pub teaching_assignments: i64,
    pub class_management_roles: i64,
    pub ai_providers: i64,
    pub lesson_workflows: i64,
}

pub fn scope_counts(connection: &Connection, id: &str) -> DbResult<TeacherScopeCounts> {
    let count = |sql: &str| -> DbResult<i64> {
        Ok(connection.query_row(sql, params![id], |row| row.get(0))?)
    };
    Ok(TeacherScopeCounts {
        classes: count("SELECT count(*) FROM classes WHERE owner_teacher_id=?1")?,
        students: count("SELECT count(*) FROM students WHERE owner_teacher_id=?1")?,
        textbooks: count("SELECT count(*) FROM textbooks WHERE owner_teacher_id=?1")?,
        lessons: count("SELECT count(*) FROM lessons WHERE author_teacher_id=?1")?,
        open_lessons: count("SELECT count(*) FROM open_lessons WHERE author_teacher_id=?1")?,
        schedule_occurrences: count("SELECT count(*) FROM schedule_occurrences WHERE teacher_id=?1")?,
        admin_tasks: count("SELECT count(*) FROM admin_tasks WHERE created_by=?1")?,
        quick_notes: count("SELECT count(*) FROM quick_notes WHERE teacher_id=?1")?,
        growth_log: count("SELECT count(*) FROM growth_log WHERE teacher_id=?1")?,
        teaching_assignments: count("SELECT count(*) FROM teaching_assignments WHERE teacher_id=?1")?,
        class_management_roles: count("SELECT count(*) FROM class_management_roles WHERE teacher_id=?1")?,
        ai_providers: count("SELECT count(*) FROM ai_providers WHERE owner_teacher_id=?1")?,
        lesson_workflows: count("SELECT count(*) FROM lesson_workflows WHERE captured_by=?1")?,
    })
}

/// 彻底删除：按外键依赖顺序逐表清理，再删档案行。
/// 只删除 WHERE 条件命中该教师的行；其他教师的数据不会被触碰。
pub fn purge(tx: &Transaction<'_>, id: &str) -> DbResult<()> {
    let exec = |sql: &str| -> DbResult<usize> { Ok(tx.execute(sql, params![id])?) };
    exec("DELETE FROM lesson_workflows WHERE occurrence_id IN (SELECT id FROM schedule_occurrences WHERE teacher_id=?1)")?;
    exec("DELETE FROM schedule_adjustments WHERE occurrence_id IN (SELECT id FROM schedule_occurrences WHERE teacher_id=?1)")?;
    exec("DELETE FROM quick_notes WHERE occurrence_id IN (SELECT id FROM schedule_occurrences WHERE teacher_id=?1)")?;
    exec("DELETE FROM schedule_occurrences WHERE teacher_id=?1")?;
    exec("DELETE FROM lesson_versions WHERE lesson_id IN (SELECT id FROM lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM attachment_links WHERE link_type='lesson' AND link_id IN (SELECT id FROM lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM lessons WHERE author_teacher_id=?1")?;
    exec("DELETE FROM open_lesson_materials WHERE open_lesson_id IN (SELECT id FROM open_lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM open_lesson_observations WHERE open_lesson_id IN (SELECT id FROM open_lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM open_lesson_reflections WHERE open_lesson_id IN (SELECT id FROM open_lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM attachment_links WHERE link_type='open_lesson' AND link_id IN (SELECT id FROM open_lessons WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM open_lessons WHERE author_teacher_id=?1")?;
    exec("DELETE FROM admin_task_field_values WHERE task_id IN (SELECT id FROM admin_tasks WHERE created_by=?1)")?;
    exec("DELETE FROM admin_task_materials WHERE task_id IN (SELECT id FROM admin_tasks WHERE created_by=?1)")?;
    exec("DELETE FROM admin_task_events WHERE task_id IN (SELECT id FROM admin_tasks WHERE created_by=?1)")?;
    exec("DELETE FROM attachment_links WHERE link_type='admin_task' AND link_id IN (SELECT id FROM admin_tasks WHERE created_by=?1)")?;
    exec("DELETE FROM admin_tasks WHERE created_by=?1")?;
    exec("DELETE FROM quick_notes WHERE teacher_id=?1")?;
    exec("DELETE FROM growth_log WHERE teacher_id=?1")?;
    exec("DELETE FROM teaching_assignments WHERE teacher_id=?1")?;
    exec("DELETE FROM class_management_roles WHERE teacher_id=?1")?;
    exec("DELETE FROM student_class_history WHERE student_id IN (SELECT id FROM students WHERE owner_teacher_id=?1)")?;
    exec("DELETE FROM attachment_links WHERE link_type='student' AND link_id IN (SELECT id FROM students WHERE owner_teacher_id=?1)")?;
    exec("DELETE FROM students WHERE owner_teacher_id=?1")?;
    exec("DELETE FROM attachment_links WHERE link_type='material' AND link_id IN (SELECT id FROM teaching_materials WHERE author_teacher_id=?1)")?;
    exec("DELETE FROM teaching_materials WHERE author_teacher_id=?1")?;
    exec("DELETE FROM chapters WHERE textbook_id IN (SELECT id FROM textbooks WHERE owner_teacher_id=?1)")?;
    exec("DELETE FROM textbooks WHERE owner_teacher_id=?1")?;
    exec("DELETE FROM classes WHERE owner_teacher_id=?1")?;
    // AI 服务商：先清密钥引用再删行（keystore 实际密钥由 service 层在事务提交前移除）
    exec("DELETE FROM ai_providers WHERE owner_teacher_id=?1")?;
    exec("DELETE FROM teachers WHERE id=?1")?;
    Ok(())
}

fn map_profile(row: &Row<'_>) -> rusqlite::Result<TeacherProfile> {
    Ok(TeacherProfile {
        id: row.get(0)?,
        staff_no: row.get(1)?,
        name: row.get(2)?,
        title: row.get(3)?,
        primary_subject_id: row.get(4)?,
        avatar_attachment_id: row.get(5)?,
        teaching_years: row.get(6)?,
        grade_scope: row.get(7)?,
        duty: row.get(8)?,
        bio: row.get(9)?,
        status: row.get(10)?,
        password_hash: row.get(11)?,
        password_algo: row.get(12)?,
        password_updated_at: row.get(13)?,
        startup_lock: row.get::<_, i64>(14)? != 0,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
    })
}
