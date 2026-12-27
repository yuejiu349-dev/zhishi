//! 教材与教案库：教材/章节目录、教案与版本、教学材料、目录导入
use crate::{new_id, now_ts, Core, CoreError, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Textbook {
    pub id: String,
    pub subject_id: Option<String>,
    pub name: String,
    pub edition: Option<String>,
    pub grade: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub id: String,
    pub textbook_id: String,
    pub parent_id: Option<String>,
    pub seq: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonSection {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: String,
    pub title: String,
    pub subject_id: Option<String>,
    pub textbook_id: Option<String>,
    pub chapter_id: Option<String>,
    pub template_id: Option<String>,
    pub current_version_id: Option<String>,
    pub current_version_no: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonVersion {
    pub id: String,
    pub lesson_id: String,
    pub version_no: i64,
    pub source: String,
    pub title: String,
    pub content_json: String,
    pub note: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub attachment_id: Option<String>,
    pub url: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportLine {
    pub depth: i64,
    pub title: String,
}

fn parse_lesson(row: &rusqlite::Row) -> rusqlite::Result<Lesson> {
    Ok(Lesson {
        id: row.get(0)?, title: row.get(1)?, subject_id: row.get(2)?, textbook_id: row.get(3)?,
        chapter_id: row.get(4)?, template_id: row.get(5)?, current_version_id: row.get(6)?,
        current_version_no: row.get(7)?,
    })
}

const LESSON_SQL: &str = "SELECT l.id, l.title, l.subject_id, l.textbook_id, l.chapter_id, l.template_id, l.current_version_id,
        COALESCE((SELECT v.version_no FROM lesson_versions v WHERE v.id = l.current_version_id), 0)
 FROM lessons l";

impl Core {
    // ---------- 教材 ----------
    pub fn create_textbook(&self, name: &str, subject_id: Option<&str>, edition: Option<&str>, grade: Option<&str>) -> Result<Textbook> {
        if name.trim().is_empty() {
            return Err(CoreError::validation("教材名称不能为空"));
        }
        let id = new_id("tbk");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO textbooks (id, subject_id, name, edition, grade, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![id, subject_id, name.trim(), edition, grade, now],
        )?;
        Ok(Textbook { id, subject_id: subject_id.map(str::to_string), name: name.trim().into(), edition: edition.map(str::to_string), grade: grade.map(str::to_string) })
    }

    pub fn list_textbooks(&self) -> Result<Vec<Textbook>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, subject_id, name, edition, grade FROM textbooks WHERE deleted_at IS NULL ORDER BY created_at")?;
        let rows = stmt.query_map([], |r| Ok(Textbook { id: r.get(0)?, subject_id: r.get(1)?, name: r.get(2)?, edition: r.get(3)?, grade: r.get(4)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn update_textbook(&self, id: &str, name: &str, edition: Option<&str>, grade: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(
            "UPDATE textbooks SET name = ?1, edition = ?2, grade = ?3, updated_at = ?4 WHERE id = ?5 AND deleted_at IS NULL",
            params![name, edition, grade, now_ts(), id],
        )?;
        if n == 0 { return Err(CoreError::not_found("教材不存在")); }
        Ok(())
    }

    pub fn delete_textbook(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let refs: i64 = conn.query_row(
            "SELECT (SELECT COUNT(*) FROM chapters WHERE textbook_id = ?1 AND deleted_at IS NULL) + (SELECT COUNT(*) FROM lessons WHERE textbook_id = ?1 AND deleted_at IS NULL)",
            [id], |r| r.get(0))?;
        if refs > 0 {
            return Err(CoreError::referenced("该教材下还有章节或教案，不能删除（防止误删在用数据）"));
        }
        conn.execute("UPDATE textbooks SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    // ---------- 章节 ----------
    pub fn create_chapter(&self, textbook_id: &str, parent_id: Option<&str>, title: &str) -> Result<Chapter> {
        if title.trim().is_empty() {
            return Err(CoreError::validation("章节标题不能为空"));
        }
        let conn = self.conn.lock().unwrap();
        let seq: i64 = conn.query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM chapters WHERE textbook_id = ?1 AND parent_id IS ?2 AND deleted_at IS NULL",
            params![textbook_id, parent_id], |r| r.get(0))?;
        let id = new_id("chp");
        conn.execute(
            "INSERT INTO chapters (id, textbook_id, parent_id, seq, title, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![id, textbook_id, parent_id, seq, title.trim(), now_ts()],
        )?;
        Ok(Chapter { id, textbook_id: textbook_id.into(), parent_id: parent_id.map(str::to_string), seq, title: title.trim().into() })
    }

    pub fn list_chapters(&self, textbook_id: &str) -> Result<Vec<Chapter>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, textbook_id, parent_id, seq, title FROM chapters WHERE textbook_id = ?1 AND deleted_at IS NULL ORDER BY seq, created_at",
        )?;
        let rows = stmt.query_map([textbook_id], |r| Ok(Chapter { id: r.get(0)?, textbook_id: r.get(1)?, parent_id: r.get(2)?, seq: r.get(3)?, title: r.get(4)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn update_chapter(&self, id: &str, title: Option<&str>, parent_id: Option<Option<&str>>, seq: Option<i64>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(t) = title {
            conn.execute("UPDATE chapters SET title = ?1, updated_at = ?2 WHERE id = ?3", params![t, now_ts(), id])?;
        }
        if let Some(p) = parent_id {
            if p == Some(id) {
                return Err(CoreError::validation("章节不能挂到自己下面"));
            }
            conn.execute("UPDATE chapters SET parent_id = ?1, updated_at = ?2 WHERE id = ?3", params![p, now_ts(), id])?;
        }
        if let Some(s) = seq {
            conn.execute("UPDATE chapters SET seq = ?1, updated_at = ?2 WHERE id = ?3", params![s, now_ts(), id])?;
        }
        Ok(())
    }

    pub fn delete_chapter(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let refs: i64 = conn.query_row(
            "SELECT (SELECT COUNT(*) FROM chapters WHERE parent_id = ?1 AND deleted_at IS NULL) + (SELECT COUNT(*) FROM lessons WHERE chapter_id = ?1 AND deleted_at IS NULL)",
            [id], |r| r.get(0))?;
        if refs > 0 {
            return Err(CoreError::referenced("该章节下还有子章节或教案，不能删除"));
        }
        conn.execute("UPDATE chapters SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    /// 解析粘贴的目录文本：按前导空格/Tab 或编号层级推断深度。只解析不落库。
    pub fn parse_catalog_text(&self, text: &str) -> Vec<ImportLine> {
        let mut out = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.trim().is_empty() {
                continue;
            }
            let leading = line.len() - line.trim_start().len();
            let mut depth = (leading / 2) as i64;
            let mut title = line.trim().to_string();
            // 编号推断：如 "1.1.1 标题" 深度 = 点分段数-1；"第X章/单元" 视为 0 级
            let first = title.split_whitespace().next().unwrap_or("");
            if first.chars().all(|c| c.is_ascii_digit() || c == '.') && first.contains('.') {
                depth = first.trim_matches('.').split('.').count() as i64 - 1;
                title = title[first.len()..].trim().to_string();
            }
            if title.is_empty() {
                continue;
            }
            out.push(ImportLine { depth: depth.max(0), title });
        }
        out
    }

    /// 把预览过的目录行落库（教师确认后才调用）
    pub fn apply_catalog_import(&self, textbook_id: &str, lines: &[ImportLine]) -> Result<Vec<Chapter>> {
        let mut stack: Vec<Option<String>> = Vec::new();
        let mut created = Vec::new();
        for line in lines {
            let depth = line.depth.max(0) as usize;
            let parent: Option<String> = if depth == 0 { None } else { stack.get(depth - 1).cloned().flatten() };
            let ch = self.create_chapter(textbook_id, parent.as_deref(), &line.title)?;
            if stack.len() <= depth {
                stack.resize(depth + 1, None);
            }
            stack[depth] = Some(ch.id.clone());
            stack.truncate(depth + 1);
            created.push(ch);
        }
        Ok(created)
    }

    // ---------- 教案模板 ----------
    pub fn create_template(&self, name: &str, subject_id: Option<&str>, structure_json: &str) -> Result<String> {
        let id = new_id("tpl");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO lesson_templates (id, name, subject_id, structure_json, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
            params![id, name, subject_id, structure_json, now_ts()],
        )?;
        Ok(id)
    }

    pub fn list_templates(&self) -> Result<Vec<(String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, structure_json FROM lesson_templates ORDER BY created_at")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---------- 教案与版本 ----------
    pub fn create_lesson(&self, teacher_id: Option<&str>, title: &str, subject_id: Option<&str>, textbook_id: Option<&str>, chapter_id: Option<&str>, template_id: Option<&str>, content_json: &str, note: Option<&str>) -> Result<Lesson> {
        if title.trim().is_empty() {
            return Err(CoreError::validation("教案标题不能为空"));
        }
        let lesson_id = new_id("les");
        let version_id = new_id("ver");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO lessons (id, author_teacher_id, title, subject_id, textbook_id, chapter_id, template_id, current_version_id, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
            params![lesson_id, teacher_id, title.trim(), subject_id, textbook_id, chapter_id, template_id, version_id, now],
        )?;
        conn.execute(
            "INSERT INTO lesson_versions (id, lesson_id, version_no, source, title, content_json, note, created_at)
             VALUES (?1,?2,1,'create',?3,?4,?5,?6)",
            params![version_id, lesson_id, title.trim(), content_json, note, now],
        )?;
        drop(conn);
        self.get_lesson(&lesson_id)
    }

    pub fn get_lesson(&self, id: &str) -> Result<Lesson> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(&format!("{LESSON_SQL} WHERE l.id = ?1 AND l.deleted_at IS NULL"), [id], parse_lesson)
            .optional()?
            .ok_or_else(|| CoreError::not_found("教案不存在"))
    }

    pub fn list_lessons(&self) -> Result<Vec<Lesson>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{LESSON_SQL} WHERE l.deleted_at IS NULL ORDER BY l.updated_at DESC"))?;
        let rows = stmt.query_map([], parse_lesson)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 编辑教案 = 追加新版本并移动 current_version 指针，历史版本永不改写
    pub fn update_lesson(&self, id: &str, title: &str, content_json: &str, note: Option<&str>) -> Result<LessonVersion> {
        let conn = self.conn.lock().unwrap();
        let next_no: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version_no),0)+1 FROM lesson_versions WHERE lesson_id = ?1",
            [id], |r| r.get(0))?;
        let version_id = new_id("ver");
        let now = now_ts();
        let current: Option<String> = conn.query_row("SELECT current_version_id FROM lessons WHERE id = ?1 AND deleted_at IS NULL", [id], |r| r.get(0)).optional()?.flatten();
        conn.execute(
            "INSERT INTO lesson_versions (id, lesson_id, version_no, source, parent_version_id, title, content_json, note, created_at)
             VALUES (?1,?2,?3,'edit',?4,?5,?6,?7,?8)",
            params![version_id, id, next_no, current, title, content_json, note, now],
        )?;
        conn.execute(
            "UPDATE lessons SET title = ?1, current_version_id = ?2, updated_at = ?3 WHERE id = ?4",
            params![title, version_id, now, id],
        )?;
        Ok(LessonVersion { id: version_id, lesson_id: id.into(), version_no: next_no, source: "edit".into(), title: title.into(), content_json: content_json.into(), note: note.map(str::to_string), created_at: now })
    }

    pub fn list_lesson_versions(&self, lesson_id: &str) -> Result<Vec<LessonVersion>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, lesson_id, version_no, source, title, content_json, note, created_at FROM lesson_versions WHERE lesson_id = ?1 ORDER BY version_no",
        )?;
        let rows = stmt.query_map([lesson_id], |r| Ok(LessonVersion {
            id: r.get(0)?, lesson_id: r.get(1)?, version_no: r.get(2)?, source: r.get(3)?,
            title: r.get(4)?, content_json: r.get(5)?, note: r.get(6)?, created_at: r.get(7)?,
        }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn get_lesson_version(&self, version_id: &str) -> Result<LessonVersion> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, lesson_id, version_no, source, title, content_json, note, created_at FROM lesson_versions WHERE id = ?1",
            [version_id],
            |r| Ok(LessonVersion { id: r.get(0)?, lesson_id: r.get(1)?, version_no: r.get(2)?, source: r.get(3)?, title: r.get(4)?, content_json: r.get(5)?, note: r.get(6)?, created_at: r.get(7)? }),
        )
        .optional()?
        .ok_or_else(|| CoreError::not_found("教案版本不存在"))
    }

    /// 恢复历史版本 = 以该版本内容生成新版本（不改写历史）
    pub fn restore_lesson_version(&self, lesson_id: &str, version_id: &str) -> Result<LessonVersion> {
        let old = self.get_lesson_version(version_id)?;
        if old.lesson_id != lesson_id {
            return Err(CoreError::validation("版本不属于这份教案"));
        }
        let conn = self.conn.lock().unwrap();
        let next_no: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version_no),0)+1 FROM lesson_versions WHERE lesson_id = ?1",
            [lesson_id], |r| r.get(0))?;
        let new_version_id = new_id("ver");
        let now = now_ts();
        conn.execute(
            "INSERT INTO lesson_versions (id, lesson_id, version_no, source, parent_version_id, title, content_json, note, created_at)
             VALUES (?1,?2,?3,'restore',?4,?5,?6,?7,?8)",
            params![new_version_id, lesson_id, next_no, version_id, old.title, old.content_json, format!("恢复自 V{}", old.version_no), now],
        )?;
        conn.execute(
            "UPDATE lessons SET title = ?1, current_version_id = ?2, updated_at = ?3 WHERE id = ?4",
            params![old.title, new_version_id, now, lesson_id],
        )?;
        drop(conn);
        self.get_lesson_version(&new_version_id)
    }

    pub fn delete_lesson(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE lessons SET deleted_at = ?1 WHERE id = ?2", params![now_ts(), id])?;
        Ok(())
    }

    // ---------- 教学材料 ----------
    pub fn create_material(&self, title: &str, kind: &str, attachment_id: Option<&str>, url: Option<&str>, note: Option<&str>) -> Result<Material> {
        let id = new_id("mat");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO teaching_materials (id, title, kind, attachment_id, url, note, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            params![id, title, kind, attachment_id, url, note, now],
        )?;
        Ok(Material { id, title: title.into(), kind: kind.into(), attachment_id: attachment_id.map(str::to_string), url: url.map(str::to_string), note: note.map(str::to_string) })
    }

    pub fn list_materials(&self) -> Result<Vec<Material>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, kind, attachment_id, url, note FROM teaching_materials WHERE deleted_at IS NULL ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok(Material { id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?, attachment_id: r.get(3)?, url: r.get(4)?, note: r.get(5)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}
