//! 教材 / 章节树（课时 = 叶子章节）。权威 DDL：001 的 textbooks、chapters 与 003 的 textbooks.is_archived。
//! 不新增表：教材"停用≠删除"走 is_archived；章节或教材下面还有内容、或仍被教案关联时，
//! 先给风险说明，教师确认后可强制删除（教案只清关联、不丢内容）。

use crate::db::{DbError, DbResult, RiskInfo};
use crate::services::contracts::{
    ChapterNodeDto, ChapterTreeRequest, ChapterUpsertRequest, TextbookArchiveRequest,
    TextbookDto, TextbookListRequest, TextbookUpsertRequest,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use std::collections::HashSet;

// ---------- 教材 ----------

const TEXTBOOK_COLUMNS: &str =
    "t.id,t.subject_id,t.name,t.edition,t.grade,t.is_archived,t.created_at,t.updated_at,
     (SELECT count(*) FROM chapters c WHERE c.textbook_id=t.id),
     (SELECT count(*) FROM lessons l WHERE l.textbook_id=t.id AND l.deleted_at IS NULL),
     (SELECT s.name FROM subjects s WHERE s.id=t.subject_id)";

fn textbook_row(row: &Row<'_>) -> rusqlite::Result<TextbookDto> {
    Ok(TextbookDto {
        id: row.get(0)?,
        subject_id: row.get(1)?,
        name: row.get(2)?,
        edition: row.get(3)?,
        grade: row.get(4)?,
        is_archived: row.get::<_, i64>(5)? == 1,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        chapter_count: row.get(8)?,
        lesson_count: row.get(9)?,
        subject_name: row.get(10)?,
    })
}

fn textbook_by_id(connection: &Connection, id: &str) -> DbResult<TextbookDto> {
    connection
        .query_row(
            &format!("SELECT {TEXTBOOK_COLUMNS} FROM textbooks t WHERE t.id=?1"),
            params![id],
            textbook_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("教材不存在".into()),
            other => other.into(),
        })
}

pub fn list_textbooks(
    connection: &Connection,
    request: &TextbookListRequest,
) -> DbResult<Vec<TextbookDto>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {TEXTBOOK_COLUMNS}
           FROM textbooks t
          WHERE (?1 IS NULL OR t.subject_id=?1)
            AND (?2=1 OR t.is_archived=0)
          ORDER BY t.name,t.edition,t.id"
    ))?;
    let rows = statement.query_map(
        params![
            request
                .subject_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
            request.include_archived.unwrap_or(false) as i64,
        ],
        textbook_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn upsert_textbook(
    tx: &Transaction<'_>,
    request: &TextbookUpsertRequest,
    now: &str,
) -> DbResult<TextbookDto> {
    let subject_id = request.subject_id.trim();
    let subject_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE id=?1)",
        params![subject_id],
        |row| row.get(0),
    )?;
    if !subject_exists {
        return Err(DbError::NotFound("所选学科不存在".into()));
    }
    let name = request.name.trim();
    let edition = clean(&request.edition);
    let grade = clean(&request.grade);

    if let Some(id) = clean(&request.id) {
        let changed = tx.execute(
            "UPDATE textbooks SET subject_id=?2,name=?3,edition=?4,grade=?5,updated_at=?6
              WHERE id=?1",
            params![id, subject_id, name, edition, grade, now],
        )?;
        if changed != 1 {
            return Err(DbError::NotFound("教材不存在".into()));
        }
        return textbook_by_id(tx, &id);
    }

    let duplicate: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM textbooks
          WHERE subject_id=?1 AND name=?2 AND COALESCE(edition,'')=COALESCE(?3,''))",
        params![subject_id, name, edition],
        |row| row.get(0),
    )?;
    if duplicate {
        return Err(DbError::Conflict(
            "该学科下已有同名同版本的教材，请直接选用或修改名称".into(),
        ));
    }
    let id = random_id("textbook");
    tx.execute(
        "INSERT INTO textbooks (id,subject_id,name,edition,grade,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?6)",
        params![id, subject_id, name, edition, grade, now],
    )?;
    textbook_by_id(tx, &id)
}

/// 停用 / 恢复教材。停用后不出现在默认列表、不能再编辑其章节，但已有教案引用保持不变。
pub fn set_textbook_archived(
    tx: &Transaction<'_>,
    request: &TextbookArchiveRequest,
    now: &str,
) -> DbResult<TextbookDto> {
    let id = request.id.trim();
    let changed = tx.execute(
        "UPDATE textbooks SET is_archived=?2,updated_at=?3 WHERE id=?1",
        params![id, request.archived as i64, now],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("教材不存在".into()));
    }
    textbook_by_id(tx, id)
}

/// 删除教材（连同章节）。有章节或仍被教案引用时拒绝，提示改用停用。
/// 已停用的教材不允许再改章节。
fn ensure_textbook_writable(tx: &Transaction<'_>, textbook_id: &str) -> DbResult<()> {
    let archived: Option<i64> = tx
        .query_row(
            "SELECT is_archived FROM textbooks WHERE id=?1",
            params![textbook_id],
            |row| row.get(0),
        )
        .optional()?;
    match archived {
        None => Err(DbError::NotFound("教材不存在".into())),
        Some(1) => Err(DbError::Conflict(
            "教材已停用，请先恢复教材再编辑章节".into(),
        )),
        Some(_) => Ok(()),
    }
}

// ---------- 章节 / 课时 ----------

struct FlatChapter {
    id: String,
    textbook_id: String,
    parent_id: Option<String>,
    seq: i64,
    title: String,
    child_count: i64,
    lesson_count: i64,
}

fn load_chapters(
    connection: &Connection,
    textbook_id: Option<&str>,
    subject_id: Option<&str>,
    include_archived: bool,
) -> DbResult<Vec<FlatChapter>> {
    let mut statement = connection.prepare(
        "SELECT c.id,c.textbook_id,c.parent_id,c.seq,c.title,
                (SELECT count(*) FROM chapters k WHERE k.parent_id=c.id),
                (SELECT count(*) FROM lessons l WHERE l.chapter_id=c.id AND l.deleted_at IS NULL)
           FROM chapters c
           JOIN textbooks t ON t.id=c.textbook_id
          WHERE (?1 IS NULL OR c.textbook_id=?1)
            AND (?2 IS NULL OR t.subject_id=?2)
            AND (?3=1 OR t.is_archived=0)
          ORDER BY c.textbook_id,c.seq,c.title,c.id",
    )?;
    let rows = statement.query_map(
        params![textbook_id, subject_id, include_archived as i64],
        |row| {
            Ok(FlatChapter {
                id: row.get(0)?,
                textbook_id: row.get(1)?,
                parent_id: row.get(2)?,
                seq: row.get(3)?,
                title: row.get(4)?,
                child_count: row.get(5)?,
                lesson_count: row.get(6)?,
            })
        },
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 父节点不在结果集中的节点按根节点处理；深度上限防御异常数据造成的环。
const MAX_TREE_DEPTH: usize = 64;

fn build_tree(
    rows: &[FlatChapter],
    ids: &HashSet<String>,
    parent: Option<&str>,
    depth: usize,
) -> Vec<ChapterNodeDto> {
    if depth >= MAX_TREE_DEPTH {
        return Vec::new();
    }
    let mut nodes = Vec::new();
    for row in rows {
        let belongs = match &row.parent_id {
            Some(candidate) if ids.contains(candidate) => candidate.as_str() == parent.unwrap_or(""),
            _ => parent.is_none(),
        };
        if !belongs {
            continue;
        }
        let children = build_tree(rows, ids, Some(&row.id), depth + 1);
        let is_period = children.is_empty() && row.child_count == 0;
        nodes.push(ChapterNodeDto {
            id: row.id.clone(),
            textbook_id: Some(row.textbook_id.clone()),
            parent_id: row.parent_id.clone(),
            seq: row.seq,
            title: row.title.clone(),
            is_period,
            lesson_count: row.lesson_count,
            children,
        });
    }
    nodes
}

fn assemble_tree(rows: Vec<FlatChapter>) -> Vec<ChapterNodeDto> {
    let ids: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    build_tree(&rows, &ids, None, 0)
}

fn find_node<'a>(nodes: &'a [ChapterNodeDto], id: &str) -> Option<&'a ChapterNodeDto> {
    nodes
        .iter()
        .find(|node| node.id == id)
        .or_else(|| nodes.iter().find_map(|node| find_node(&node.children, id)))
}

/// 教材 → 章 → 课时 树。不带 textbook_id 时返回所有（未停用）教材的根节点。
pub fn chapter_tree(
    connection: &Connection,
    request: &ChapterTreeRequest,
) -> DbResult<Vec<ChapterNodeDto>> {
    let rows = load_chapters(
        connection,
        clean(&request.textbook_id).as_deref(),
        clean(&request.subject_id).as_deref(),
        request.include_archived.unwrap_or(false),
    )?;
    Ok(assemble_tree(rows))
}

/// 单个章节及其子树（供 upsert 返回后直接拼回前端树）。
fn chapter_subtree(tx: &Transaction<'_>, id: &str) -> DbResult<ChapterNodeDto> {
    let textbook_id: Option<String> = tx
        .query_row(
            "SELECT textbook_id FROM chapters WHERE id=?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(textbook_id) = textbook_id else {
        return Err(DbError::NotFound("章节不存在".into()));
    };
    let rows = load_chapters(tx, Some(&textbook_id), None, true)?;
    let tree = assemble_tree(rows);
    find_node(&tree, id).cloned().ok_or_else(|| {
        DbError::Integrity("章节树装配后找不到目标章节，可能存在父子环".into())
    })
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn next_seq(tx: &Transaction<'_>, textbook_id: &str, parent_id: Option<&str>) -> DbResult<i64> {
    Ok(tx.query_row(
        "SELECT COALESCE(MAX(seq),0)+1 FROM chapters WHERE textbook_id=?1 AND parent_id IS ?2",
        params![textbook_id, parent_id],
        |row| row.get(0),
    )?)
}

fn ensure_sibling_title_free(
    tx: &Transaction<'_>,
    textbook_id: &str,
    parent_id: Option<&str>,
    title: &str,
    exclude_id: Option<&str>,
) -> DbResult<()> {
    let duplicate: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM chapters
          WHERE textbook_id=?1 AND parent_id IS ?2 AND title=?3 AND (?4 IS NULL OR id<>?4))",
        params![textbook_id, parent_id, title, exclude_id],
        |row| row.get(0),
    )?;
    if duplicate {
        return Err(DbError::Conflict(
            "同一层级下已有同名章节，请换一个名称".into(),
        ));
    }
    Ok(())
}

fn ensure_parent(tx: &Transaction<'_>, parent_id: &str, textbook_id: &str) -> DbResult<()> {
    let same_book: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM chapters WHERE id=?1 AND textbook_id=?2)",
        params![parent_id, textbook_id],
        |row| row.get(0),
    )?;
    if same_book {
        Ok(())
    } else {
        Err(DbError::InvalidInput(
            "上级章节不存在，或不属于同一本教材".into(),
        ))
    }
}

/// 新父节点不能是自身，也不能是自身的子孙，否则会形成环。
fn ensure_no_cycle(tx: &Transaction<'_>, chapter_id: &str, new_parent_id: &str) -> DbResult<()> {
    if chapter_id == new_parent_id {
        return Err(DbError::InvalidInput(
            "章节不能移动到它自己下面".into(),
        ));
    }
    let mut cursor = new_parent_id.to_owned();
    for _ in 0..MAX_TREE_DEPTH {
        let ancestor: Option<String> = tx.query_row(
            "SELECT parent_id FROM chapters WHERE id=?1",
            params![cursor],
            |row| row.get(0),
        )?;
        match ancestor {
            None => return Ok(()),
            Some(value) if value == chapter_id => {
                return Err(DbError::InvalidInput(
                    "章节不能移动到它自己的子章节下面".into(),
                ))
            }
            Some(value) => cursor = value,
        }
    }
    Err(DbError::Integrity("章节层级超过 64 层，可能存在父子环".into()))
}

pub fn upsert_chapter(
    tx: &Transaction<'_>,
    request: &ChapterUpsertRequest,
    now: &str,
) -> DbResult<ChapterNodeDto> {
    let title = request.title.trim();
    let requested_parent = clean(&request.parent_id);

    let Some(id) = clean(&request.id) else {
        let textbook_id = clean(&request.textbook_id)
            .ok_or_else(|| DbError::InvalidInput("新建章节必须指定所属教材".into()))?;
        ensure_textbook_writable(tx, &textbook_id)?;
        if let Some(parent_id) = requested_parent.as_deref() {
            ensure_parent(tx, parent_id, &textbook_id)?;
        }
        ensure_sibling_title_free(tx, &textbook_id, requested_parent.as_deref(), title, None)?;
        let seq = match request.seq {
            Some(seq) => seq,
            None => next_seq(tx, &textbook_id, requested_parent.as_deref())?,
        };
        let id = random_id("chapter");
        tx.execute(
            "INSERT INTO chapters (id,textbook_id,parent_id,seq,title,created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, textbook_id, requested_parent, seq, title, now],
        )?;
        return chapter_subtree(tx, &id);
    };

    let existing: Option<(String, Option<String>, i64)> = tx
        .query_row(
            "SELECT textbook_id,parent_id,seq FROM chapters WHERE id=?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((textbook_id, old_parent, old_seq)) = existing else {
        return Err(DbError::NotFound("章节不存在".into()));
    };
    if let Some(requested_book) = clean(&request.textbook_id) {
        if requested_book != textbook_id {
            return Err(DbError::InvalidInput(
                "章节不能跨教材移动；如需调整请在新教材下新建".into(),
            ));
        }
    }
    ensure_textbook_writable(tx, &textbook_id)?;

    let new_parent = if request.make_root {
        None
    } else if requested_parent.is_some() {
        requested_parent.clone()
    } else {
        old_parent.clone()
    };
    if let Some(parent_id) = new_parent.as_deref() {
        ensure_parent(tx, parent_id, &textbook_id)?;
        ensure_no_cycle(tx, &id, parent_id)?;
    }
    ensure_sibling_title_free(tx, &textbook_id, new_parent.as_deref(), title, Some(&id))?;
    let seq = match (request.seq, new_parent == old_parent) {
        (Some(seq), _) => seq,
        (None, true) => old_seq,
        (None, false) => next_seq(tx, &textbook_id, new_parent.as_deref())?,
    };
    tx.execute(
        "UPDATE chapters SET parent_id=?1,seq=?2,title=?3 WHERE id=?4",
        params![new_parent, seq, title, id],
    )?;
    chapter_subtree(tx, &id)
}

/// 删除教材。下面还有章节、或仍有教案关联时，先返回风险说明；教师确认后带 force 再删。
///
/// 数据库约束保证了不丢历史：章节随教材删除；教案行只是 `textbook_id / chapter_id`
/// 被置空，教案内容、各版本快照和授课记录全部保留。
pub fn delete_textbook(tx: &Transaction<'_>, id: &str, force: bool) -> DbResult<usize> {
    let id = id.trim();
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM textbooks WHERE id=?1)",
        params![id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(DbError::NotFound("教材不存在".into()));
    }
    let chapters: i64 = tx.query_row(
        "SELECT count(*) FROM chapters WHERE textbook_id=?1",
        params![id],
        |row| row.get(0),
    )?;
    let lessons: i64 = tx.query_row(
        "SELECT count(*) FROM lessons l
          WHERE l.deleted_at IS NULL
            AND (l.textbook_id=?1 OR l.chapter_id IN (SELECT id FROM chapters WHERE textbook_id=?1))",
        params![id],
        |row| row.get(0),
    )?;
    if (chapters > 0 || lessons > 0) && !force {
        let mut risk = RiskInfo::new("删除教材会同时移走它下面的内容，删除前请确认");
        if chapters > 0 {
            risk = risk.impact(format!("教材下的 {chapters} 个章节 / 课时会一起删除"));
        }
        if lessons > 0 {
            risk = risk.impact(format!(
                "{lessons} 份教案与这本教材（及其章节）的关联会清空；教案内容、版本和授课记录都保留"
            ));
        }
        return Err(DbError::Risk(
            risk
                .reversible(false)
                .advice("如果只是暂时不用，建议改为“停用”：教材和所有关联原样保留"),
        ));
    }
    Ok(tx.execute("DELETE FROM textbooks WHERE id=?1", params![id])?)
}

/// 删除章节 / 课时。有子章节或仍被教案关联时，先返回风险说明；教师确认后带 force 再删。
/// 强制删除时子章节一起删除，教案的章节关联被置空，教案本身不受影响。
pub fn delete_chapter(tx: &Transaction<'_>, id: &str, force: bool) -> DbResult<usize> {
    let id = id.trim();
    let textbook_id: Option<String> = tx
        .query_row(
            "SELECT textbook_id FROM chapters WHERE id=?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(textbook_id) = textbook_id else {
        return Err(DbError::NotFound("章节不存在".into()));
    };
    ensure_textbook_writable(tx, &textbook_id)?;
    let children: i64 = tx.query_row(
        "SELECT count(*) FROM chapters WHERE parent_id=?1",
        params![id],
        |row| row.get(0),
    )?;
    let lessons: i64 = tx.query_row(
        // 已软删除的教案不再占用章节。
        "SELECT count(*) FROM lessons WHERE chapter_id IN (
            WITH RECURSIVE under(id) AS (
                SELECT id FROM chapters WHERE id=?1
                UNION ALL SELECT c.id FROM chapters c JOIN under u ON c.parent_id=u.id)
            SELECT id FROM under) AND deleted_at IS NULL",
        params![id],
        |row| row.get(0),
    )?;
    if (children > 0 || lessons > 0) && !force {
        let mut risk = RiskInfo::new("删除这个章节会连带影响下面的内容，删除前请确认");
        if children > 0 {
            risk = risk.impact(format!("它下面的 {children} 个子章节 / 课时会一起删除"));
        }
        if lessons > 0 {
            risk = risk.impact(format!(
                "{lessons} 份教案的章节关联会清空；教案内容、版本和授课记录都保留"
            ));
        }
        return Err(DbError::Risk(
            risk
                .reversible(false)
                .advice("如果想保留课时结构，可以先把这些教案改到其他章节，再单独删除空章节"),
        ));
    }
    Ok(tx.execute("DELETE FROM chapters WHERE id=?1", params![id])?)
}
