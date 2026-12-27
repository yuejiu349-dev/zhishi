use crate::db::{DbError, DbResult};
use crate::services::contracts::{ChapterDto, TextbookDto};
use rusqlite::{params, Connection, Row, Transaction};

/// 教材 / 章节目录维护（迁移 003 本轮补通命令层；表来自 001）。
/// 删除保护：被教案引用的教材/章节拒绝删除（E_CONFLICT 语义），不靠 FK 级联误删。

fn textbook_row(row: &Row<'_>) -> rusqlite::Result<TextbookDto> {
    Ok(TextbookDto {
        id: row.get(0)?,
        subject_id: row.get(1)?,
        subject_name: row.get(2)?,
        name: row.get(3)?,
        edition: row.get(4)?,
        grade: row.get(5)?,
        chapter_count: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

const TEXTBOOK_COLUMNS: &str = "t.id,t.subject_id,sub.name,t.name,t.edition,t.grade,
    (SELECT count(*) FROM chapters ch WHERE ch.textbook_id=t.id),t.created_at,t.updated_at";

const TEXTBOOK_FROM: &str =
    " FROM textbooks t LEFT JOIN subjects sub ON sub.id = t.subject_id";

pub fn list_textbooks(
    connection: &Connection,
    subject_id: Option<&str>,
) -> DbResult<Vec<TextbookDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {TEXTBOOK_COLUMNS}{TEXTBOOK_FROM}
          WHERE (?1 IS NULL OR t.subject_id=?1)
          ORDER BY t.name, t.id"
    ))?;
    let rows = statement.query_map(params![subject_id], textbook_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn textbook_by_id(connection: &Connection, id: &str) -> DbResult<TextbookDto> {
    connection
        .query_row(
            &format!("SELECT {TEXTBOOK_COLUMNS}{TEXTBOOK_FROM} WHERE t.id=?1"),
            params![id],
            textbook_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("教材不存在".into()),
            other => other.into(),
        })
}

pub fn delete_textbook_guard(tx: &Transaction<'_>, id: &str) -> DbResult<()> {
    let lesson_refs: i64 = tx.query_row(
        "SELECT (SELECT count(*) FROM lessons WHERE textbook_id=?1 AND deleted_at IS NULL)
              + (SELECT count(*) FROM lessons l JOIN chapters ch ON ch.id=l.chapter_id
                  WHERE ch.textbook_id=?1 AND l.deleted_at IS NULL)
              + (SELECT count(*) FROM class_sessions WHERE chapter_id IN
                  (SELECT id FROM chapters WHERE textbook_id=?1))",
        params![id],
        |row| row.get(0),
    )?;
    if lesson_refs > 0 {
        return Err(DbError::Conflict(format!(
            "该教材或其章节仍被 {lesson_refs} 条教案/课程引用，不能删除"
        )));
    }
    Ok(())
}

struct ChapterFlat {
    id: String,
    parent_id: Option<String>,
    seq: i64,
    title: String,
    created_at: String,
    lesson_count: i64,
}

/// 返回带 depth 的扁平章节列表（按目录顺序深度优先）。
pub fn list_chapters(connection: &Connection, textbook_id: &str) -> DbResult<Vec<ChapterDto>> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM textbooks WHERE id=?1)",
        params![textbook_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("教材不存在".into()));
    }
    let flat: Vec<ChapterFlat> = {
        let mut statement = connection.prepare(
            "SELECT ch.id,ch.parent_id,ch.seq,ch.title,ch.created_at,
                    (SELECT count(*) FROM lessons l WHERE l.chapter_id=ch.id AND l.deleted_at IS NULL)
               FROM chapters ch WHERE ch.textbook_id=?1 ORDER BY ch.seq, ch.id",
        )?;
        let rows = statement.query_map(params![textbook_id], |row| {
            Ok(ChapterFlat {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                seq: row.get(2)?,
                title: row.get(3)?,
                created_at: row.get(4)?,
                lesson_count: row.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };
    let mut out: Vec<ChapterDto> = Vec::with_capacity(flat.len());
    fn walk(
        flat: &[ChapterFlat],
        textbook_id: &str,
        parent: Option<&str>,
        depth: i64,
        out: &mut Vec<ChapterDto>,
    ) {
        for item in flat.iter().filter(|item| item.parent_id.as_deref() == parent) {
            out.push(ChapterDto {
                id: item.id.clone(),
                textbook_id: textbook_id.to_string(),
                parent_id: item.parent_id.clone(),
                seq: item.seq,
                title: item.title.clone(),
                depth,
                lesson_count: item.lesson_count,
                created_at: item.created_at.clone(),
            });
            walk(flat, textbook_id, Some(item.id.as_str()), depth + 1, out);
        }
    }
    walk(&flat, textbook_id, None, 0, &mut out);
    // 兜底：父章节缺失的孤儿行也返回，避免数据不可见
    if out.len() != flat.len() {
        let seen: std::collections::HashSet<&str> =
            out.iter().map(|item| item.id.as_str()).collect();
        for item in &flat {
            if !seen.contains(item.id.as_str()) {
                out.push(ChapterDto {
                    id: item.id.clone(),
                    textbook_id: textbook_id.to_string(),
                    parent_id: item.parent_id.clone(),
                    seq: item.seq,
                    title: item.title.clone(),
                    depth: 0,
                    lesson_count: item.lesson_count,
                    created_at: item.created_at.clone(),
                });
            }
        }
    }
    Ok(out)
}

pub fn chapter_by_id(
    connection: &Connection,
    textbook_id: &str,
    id: &str,
) -> DbResult<ChapterDto> {
    list_chapters(connection, textbook_id)?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| DbError::NotFound("章节不存在".into()))
}

pub fn chapter_delete_guard(tx: &Transaction<'_>, id: &str) -> DbResult<()> {
    let refs: i64 = tx.query_row(
        "SELECT (SELECT count(*) FROM lessons WHERE chapter_id=?1 AND deleted_at IS NULL)
              + (SELECT count(*) FROM class_sessions WHERE chapter_id=?1)
              + (SELECT count(*) FROM schedule_rules WHERE default_chapter_id=?1 AND deleted_at IS NULL)",
        params![id],
        |row| row.get(0),
    )?;
    if refs > 0 {
        return Err(DbError::Conflict(format!(
            "该章节仍被 {refs} 条教案/课程引用，不能删除"
        )));
    }
    let children: i64 = tx.query_row(
        "SELECT count(*) FROM chapters WHERE parent_id=?1",
        params![id],
        |row| row.get(0),
    )?;
    if children > 0 {
        return Err(DbError::Conflict(
            "该章节下还有子章节，请先处理子章节".into(),
        ));
    }
    Ok(())
}

/// 下一个可用 seq（同父级 max+1，从 1 开始）。
pub fn next_chapter_seq(
    connection: &Connection,
    textbook_id: &str,
    parent_id: Option<&str>,
) -> DbResult<i64> {
    let seq: i64 = connection.query_row(
        "SELECT coalesce(max(seq),0)+1 FROM chapters
          WHERE textbook_id=?1 AND parent_id IS ?2",
        params![textbook_id, parent_id],
        |row| row.get(0),
    )?;
    Ok(seq)
}

// ---------- 写操作 ----------

use crate::services::contracts::{
    ChapterUpsertRequest, ImportChapterRow, TextbookUpsertRequest,
};
use crate::services::random_id;

pub fn upsert_textbook(
    tx: &Transaction<'_>,
    request: &TextbookUpsertRequest,
    now: &str,
) -> DbResult<TextbookDto> {
    let subject_ok: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE id=?1)",
        params![request.subject_id],
        |row| row.get(0),
    )?;
    if !subject_ok {
        return Err(DbError::NotFound("学科不存在".into()));
    }
    let id = match &request.id {
        Some(id) => {
            let changed = tx.execute(
                "UPDATE textbooks SET subject_id=?2, name=?3, edition=?4, grade=?5, updated_at=?6
                  WHERE id=?1",
                params![
                    id,
                    request.subject_id,
                    request.name.trim(),
                    request.edition,
                    request.grade,
                    now,
                ],
            )?;
            if changed != 1 {
                return Err(DbError::NotFound("教材不存在".into()));
            }
            id.clone()
        }
        None => {
            let id = random_id("textbook");
            tx.execute(
                "INSERT INTO textbooks (id,subject_id,name,edition,grade,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?6)",
                params![
                    id,
                    request.subject_id,
                    request.name.trim(),
                    request.edition,
                    request.grade,
                    now,
                ],
            )?;
            id
        }
    };
    textbook_by_id(tx, &id)
}

pub fn delete_textbook(tx: &Transaction<'_>, id: &str) -> DbResult<()> {
    let _ = textbook_by_id(tx, id)?;
    delete_textbook_guard(tx, id)?;
    tx.execute("DELETE FROM chapters WHERE textbook_id=?1", params![id])?;
    tx.execute("DELETE FROM textbooks WHERE id=?1", params![id])?;
    Ok(())
}

pub fn upsert_chapter(
    tx: &Transaction<'_>,
    request: &ChapterUpsertRequest,
    now: &str,
) -> DbResult<ChapterDto> {
    let _ = textbook_by_id(tx, &request.textbook_id)?;
    if let Some(parent_id) = &request.parent_id {
        let parent_ok: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM chapters WHERE id=?1 AND textbook_id=?2)",
            params![parent_id, request.textbook_id],
            |row| row.get(0),
        )?;
        if !parent_ok {
            return Err(DbError::NotFound("父章节不存在或不属于该教材".into()));
        }
        if request.id.as_deref() == Some(parent_id.as_str()) {
            return Err(DbError::InvalidInput("章节不能把自己设为父章节".into()));
        }
    }
    let id = match &request.id {
        Some(id) => {
            let changed = tx.execute(
                "UPDATE chapters SET parent_id=?2, title=?3, seq=coalesce(?4,seq)
                  WHERE id=?1 AND textbook_id=?5",
                params![
                    id,
                    request.parent_id,
                    request.title.trim(),
                    request.seq,
                    request.textbook_id,
                ],
            )?;
            if changed != 1 {
                return Err(DbError::NotFound("章节不存在".into()));
            }
            id.clone()
        }
        None => {
            let id = random_id("chapter");
            let seq = match request.seq {
                Some(seq) => seq,
                None => next_chapter_seq(tx, &request.textbook_id, request.parent_id.as_deref())?,
            };
            tx.execute(
                "INSERT INTO chapters (id,textbook_id,parent_id,seq,title,created_at)
                 VALUES (?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    request.textbook_id,
                    request.parent_id,
                    seq,
                    request.title.trim(),
                    now,
                ],
            )?;
            id
        }
    };
    chapter_by_id(tx, &request.textbook_id, &id)
}

pub fn delete_chapter(tx: &Transaction<'_>, textbook_id: &str, id: &str) -> DbResult<()> {
    let _ = chapter_by_id(tx, textbook_id, id)?;
    chapter_delete_guard(tx, id)?;
    tx.execute(
        "DELETE FROM chapters WHERE id=?1 AND textbook_id=?2",
        params![id, textbook_id],
    )?;
    Ok(())
}

/// 同父级内上移/下移一格：与相邻兄弟交换 seq。
pub fn move_chapter(
    tx: &Transaction<'_>,
    textbook_id: &str,
    id: &str,
    direction: &str,
) -> DbResult<ChapterDto> {
    let (parent_id, seq): (Option<String>, i64) = tx
        .query_row(
            "SELECT parent_id,seq FROM chapters WHERE id=?1 AND textbook_id=?2",
            params![id, textbook_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("章节不存在".into()),
            other => other.into(),
        })?;
    let sibling: Option<(String, i64)> = match direction {
        "up" => tx
            .query_row(
                "SELECT id,seq FROM chapters
                  WHERE textbook_id=?1 AND parent_id IS ?2 AND seq<?3
                  ORDER BY seq DESC LIMIT 1",
                params![textbook_id, parent_id, seq],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?,
        "down" => tx
            .query_row(
                "SELECT id,seq FROM chapters
                  WHERE textbook_id=?1 AND parent_id IS ?2 AND seq>?3
                  ORDER BY seq ASC LIMIT 1",
                params![textbook_id, parent_id, seq],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?,
        other => {
            return Err(DbError::InvalidInput(format!(
                "移动方向不合法：{other}（只允许 up/down）"
            )))
        }
    };
    if let Some((sibling_id, sibling_seq)) = sibling {
        tx.execute(
            "UPDATE chapters SET seq=?2 WHERE id=?1",
            params![id, sibling_seq],
        )?;
        tx.execute(
            "UPDATE chapters SET seq=?2 WHERE id=?1",
            params![sibling_id, seq],
        )?;
    }
    chapter_by_id(tx, textbook_id, id)
}

/// 目录导入落库：按 (title, depth) 行重建层级；depth 跳级自动收敛到上一层+1。
pub fn import_chapters(
    tx: &Transaction<'_>,
    textbook_id: &str,
    rows: &[ImportChapterRow],
    now: &str,
) -> DbResult<usize> {
    let _ = textbook_by_id(tx, textbook_id)?;
    let mut stack: Vec<(i64, String)> = Vec::new(); // (depth, chapter_id)
    let mut seq_by_parent: std::collections::HashMap<Option<String>, i64> =
        std::collections::HashMap::new();
    let mut created = 0usize;
    for row in rows {
        let title = row.title.trim();
        if title.is_empty() {
            continue;
        }
        let mut depth = row.depth.max(0);
        if stack.is_empty() {
            depth = 0;
        } else if depth > stack.last().map(|(d, _)| *d).unwrap_or(0) + 1 {
            depth = stack.last().map(|(d, _)| *d).unwrap_or(0) + 1;
        }
        while stack.last().is_some_and(|(d, _)| *d >= depth) {
            stack.pop();
        }
        let parent_id = stack.last().map(|(_, id)| id.clone());
        let seq = {
            let entry = seq_by_parent.entry(parent_id.clone()).or_insert_with(|| {
                next_chapter_seq(tx, textbook_id, parent_id.as_deref()).unwrap_or(1)
            });
            let value = *entry;
            *entry += 1;
            value
        };
        let id = random_id("chapter");
        tx.execute(
            "INSERT INTO chapters (id,textbook_id,parent_id,seq,title,created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, textbook_id, parent_id, seq, title, now],
        )?;
        stack.push((depth, id));
        created += 1;
    }
    Ok(created)
}
