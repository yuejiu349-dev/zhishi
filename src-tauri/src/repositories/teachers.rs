use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection, Row, Transaction};

#[derive(Clone, Debug, PartialEq)]
pub struct Teacher {
    pub id: String,
    pub staff_no: Option<String>,
    pub name: String,
    pub title: Option<String>,
    pub primary_subject_id: Option<String>,
    pub status: String,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Copy, Debug)]
pub struct NewTeacher<'a> {
    pub id: &'a str,
    pub staff_no: Option<&'a str>,
    pub name: &'a str,
    pub title: Option<&'a str>,
    pub primary_subject_id: Option<&'a str>,
    pub note: Option<&'a str>,
    pub now: &'a str,
}

pub fn insert(tx: &Transaction<'_>, teacher: NewTeacher<'_>) -> DbResult<()> {
    tx.execute(
        "INSERT INTO teachers
           (id, staff_no, name, title, primary_subject_id, status, note, created_at, updated_at, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?7, ?7, NULL)",
        params![
            teacher.id,
            teacher.staff_no,
            teacher.name,
            teacher.title,
            teacher.primary_subject_id,
            teacher.note,
            teacher.now,
        ],
    )?;
    Ok(())
}

pub fn get(connection: &Connection, id: &str) -> DbResult<Teacher> {
    Ok(connection.query_row(
        "SELECT id, staff_no, name, title, primary_subject_id, status, note, created_at, updated_at
           FROM teachers WHERE id=?1 AND deleted_at IS NULL",
        params![id],
        map_teacher,
    )?)
}

pub fn list(connection: &Connection) -> DbResult<Vec<Teacher>> {
    let mut statement = connection.prepare(
        "SELECT id, staff_no, name, title, primary_subject_id, status, note, created_at, updated_at
           FROM teachers WHERE deleted_at IS NULL ORDER BY name, id",
    )?;
    let rows = statement.query_map([], map_teacher)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 教师只允许软删除；工号部分唯一索引排除已软删行，因此软删后可以安全复用工号。
pub fn soft_delete(tx: &Transaction<'_>, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE teachers SET deleted_at=?2, updated_at=?2
          WHERE id=?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("teacher {id}")));
    }
    Ok(())
}

fn map_teacher(row: &Row<'_>) -> rusqlite::Result<Teacher> {
    Ok(Teacher {
        id: row.get(0)?,
        staff_no: row.get(1)?,
        name: row.get(2)?,
        title: row.get(3)?,
        primary_subject_id: row.get(4)?,
        status: row.get(5)?,
        note: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}
