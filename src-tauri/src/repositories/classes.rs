use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection, Row, Transaction};

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub id: String,
    pub academic_year_id: String,
    pub name: String,
    pub grade: String,
    pub class_no: Option<i64>,
    pub status: String,
    pub note: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Copy, Debug)]
pub struct NewClass<'a> {
    pub id: &'a str,
    pub academic_year_id: &'a str,
    pub name: &'a str,
    pub grade: &'a str,
    pub class_no: Option<i64>,
    pub note: Option<&'a str>,
    pub owner_teacher_id: &'a str,
    pub now: &'a str,
}

pub fn insert(tx: &Transaction<'_>, class: NewClass<'_>) -> DbResult<()> {
    tx.execute(
        "INSERT INTO classes
           (id, academic_year_id, name, grade, class_no, status, note, row_version,
            created_at, updated_at, deleted_at, owner_teacher_id)
         VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, 1, ?7, ?7, NULL, ?8)",
        params![
            class.id,
            class.academic_year_id,
            class.name,
            class.grade,
            class.class_no,
            class.note,
            class.now,
            class.owner_teacher_id,
        ],
    )?;
    Ok(())
}

pub fn get(connection: &Connection, id: &str) -> DbResult<Class> {
    Ok(connection.query_row(
        "SELECT id, academic_year_id, name, grade, class_no, status, note, row_version,
                created_at, updated_at
           FROM classes WHERE id=?1 AND deleted_at IS NULL",
        params![id],
        map_class,
    )?)
}

pub fn list_by_year(connection: &Connection, academic_year_id: &str) -> DbResult<Vec<Class>> {
    let mut statement = connection.prepare(
        "SELECT id, academic_year_id, name, grade, class_no, status, note, row_version,
                created_at, updated_at
           FROM classes
          WHERE academic_year_id=?1 AND deleted_at IS NULL
          ORDER BY class_no, name, id",
    )?;
    let rows = statement.query_map(params![academic_year_id], map_class)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 班级软删除后，(学年, 班级名) 的部分唯一索引会释放，可重建同名班级。
pub fn soft_delete(tx: &Transaction<'_>, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE classes
            SET deleted_at=?2, updated_at=?2, row_version=row_version+1
          WHERE id=?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound(format!("class {id}")));
    }
    Ok(())
}

fn map_class(row: &Row<'_>) -> rusqlite::Result<Class> {
    Ok(Class {
        id: row.get(0)?,
        academic_year_id: row.get(1)?,
        name: row.get(2)?,
        grade: row.get(3)?,
        class_no: row.get(4)?,
        status: row.get(5)?,
        note: row.get(6)?,
        row_version: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}
