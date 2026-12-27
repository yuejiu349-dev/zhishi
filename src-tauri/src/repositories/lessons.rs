use crate::db::{DbError, DbResult, RiskInfo};
use crate::services::contracts::{
    LessonCreateRequest, LessonDto, LessonListRequest, LessonSaveVersionRequest, LessonTemplateDto,
    LessonVersionDto, AuditLogDto,
};
use crate::services::random_id;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

/// T6 教案与版本管理。追加式版本：任何已存在版本的内容永不在服务层被 UPDATE。
/// 权威 DDL：db/v1.2.1/001_init_p0.sql（lessons / lesson_versions 及触发器）。

const LESSON_COLUMNS: &str =
    "l.id,l.author_teacher_id,l.scope_type,l.scope_id,l.title,l.subject_id,l.grade,l.textbook_id,
     l.chapter_id,l.semester_id,l.teaching_assignment_id,l.template_id,l.current_version_id,
     l.lesson_date,l.status,l.visibility,l.row_version,l.created_at,l.updated_at,
     (SELECT count(*) FROM lesson_versions v WHERE v.lesson_id=l.id)";

pub const MAX_CONTENT_BYTES: usize = 262_144;
pub const VERSION_SOURCES: [&str; 4] = ["manual", "ai_draft", "ai_edited", "import"];

fn lesson_row(row: &Row<'_>) -> rusqlite::Result<LessonDto> {
    Ok(LessonDto {
        id: row.get(0)?,
        author_teacher_id: row.get(1)?,
        scope_type: row.get(2)?,
        scope_id: row.get(3)?,
        title: row.get(4)?,
        subject_id: row.get(5)?,
        grade: row.get(6)?,
        textbook_id: row.get(7)?,
        chapter_id: row.get(8)?,
        semester_id: row.get(9)?,
        teaching_assignment_id: row.get(10)?,
        template_id: row.get(11)?,
        current_version_id: row.get(12)?,
        lesson_date: row.get(13)?,
        status: row.get(14)?,
        visibility: row.get(15)?,
        row_version: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
        version_count: row.get(19)?,
    })
}

fn lesson_by_id(connection: &Connection, id: &str) -> DbResult<LessonDto> {
    connection
        .query_row(
            &format!(
                "SELECT {LESSON_COLUMNS} FROM lessons l
                  WHERE l.id=?1 AND l.deleted_at IS NULL"
            ),
            params![id],
            lesson_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("教案不存在或已删除".into()),
            other => other.into(),
        })
}

/// 教案所属空间的数据校验：personal 必须是本人；class / school 必须真实存在。
/// 教师是否在这个班任教、是不是班主任，不影响把教案放进这个班的空间。
pub fn ensure_lesson_space(
    connection: &Connection,
    teacher_id: &str,
    scope_type: &str,
    scope_id: &str,
    _semester_id: Option<&str>,
) -> DbResult<()> {
    match scope_type {
        "personal" => {
            if scope_id == teacher_id {
                Ok(())
            } else {
                Err(DbError::InvalidInput(
                    "个人空间的教案只能归属当前教师".into(),
                ))
            }
        }
        "class" => {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM classes WHERE id=?1 AND deleted_at IS NULL)",
                params![scope_id],
                |row| row.get(0),
            )?;
            if exists {
                Ok(())
            } else {
                Err(DbError::NotFound(
                    "班级档案不存在，请先在「教师与班级」建立班级".into(),
                ))
            }
        }
        "school" => {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM schools WHERE id=?1)",
                params![scope_id],
                |row| row.get(0),
            )?;
            if exists {
                Ok(())
            } else {
                Err(DbError::NotFound("学校空间不存在".into()))
            }
        }
        other => Err(DbError::InvalidInput(format!(
            "教案空间类型不合法: {other}"
        ))),
    }
}

/// 单教师本地工作站：本机教案库里的教案当前教师都可以读。
fn readable_lesson(connection: &Connection, _teacher_id: &str, lesson_id: &str) -> DbResult<LessonDto> {
    lesson_by_id(connection, lesson_id)
}

pub fn list_lessons(
    connection: &Connection,
    _teacher_id: &str,
    request: &LessonListRequest,
) -> DbResult<Vec<LessonDto>> {
    let keyword_pattern = request
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{value}%"));
    let mut statement = connection.prepare(&format!(
        "SELECT {LESSON_COLUMNS}
           FROM lessons l
          WHERE l.deleted_at IS NULL
            AND (?1 IS NULL OR l.scope_type=?1)
            AND (?2 IS NULL OR l.scope_id=?2)
            AND (?3 IS NULL OR l.subject_id=?3)
            AND (?4 IS NULL OR l.semester_id=?4)
            AND (?5 IS NULL OR l.title LIKE ?5)
            AND (?6 IS NULL OR l.textbook_id=?6)
            AND (?7 IS NULL OR l.chapter_id=?7)
          ORDER BY l.updated_at DESC, l.id
          LIMIT 500"
    ))?;
    let rows = statement.query_map(
        params![
            request.scope_type.as_deref().filter(|v| !v.trim().is_empty()),
            request.scope_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.subject_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.semester_id.as_deref().filter(|v| !v.trim().is_empty()),
            keyword_pattern,
            request.textbook_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.chapter_id.as_deref().filter(|v| !v.trim().is_empty())
        ],
        lesson_row,
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn create_lesson(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &LessonCreateRequest,
    now: &str,
) -> DbResult<LessonDto> {
    let scope_type = request.scope_type.as_deref().unwrap_or("personal").trim().to_owned();
    let scope_id = request
        .scope_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(teacher_id)
        .to_owned();
    if scope_type == "personal" && scope_id != teacher_id {
        return Err(DbError::InvalidInput(
            "个人空间的教案只能归属当前教师".into(),
        ));
    }
    ensure_lesson_space(tx, teacher_id, &scope_type, &scope_id, request.semester_id.as_deref())?;

    let subject_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE id=?1)",
        params![request.subject_id],
        |row| row.get(0),
    )?;
    if !subject_exists {
        return Err(DbError::NotFound("所选学科不存在".into()));
    }

    for (value, table, label) in [
        (request.textbook_id.as_deref(), "textbooks", "教材"),
        (request.chapter_id.as_deref(), "chapters", "章节"),
        (request.template_id.as_deref(), "lesson_templates", "教案模板"),
        (request.semester_id.as_deref(), "semesters", "学期"),
    ] {
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            let exists: bool = tx.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id=?1)"),
                params![value],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(DbError::NotFound(format!("{label}不存在")));
            }
        }
    }

    if let Some(assignment_id) = request
        .teaching_assignment_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
    {
        let assignment: Option<(String, String)> = tx
            .query_row(
                "SELECT teacher_id,class_id FROM teaching_assignments
                  WHERE id=?1 AND status<>'ended' AND voided_at IS NULL",
                params![assignment_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some(assignment) = assignment else {
            return Err(DbError::InvalidInput("归属任教关系不存在或已结束".into()));
        };
        if assignment.0 != teacher_id {
            return Err(DbError::InvalidInput(
                "所选任教关系不属于当前教师，请重新选择".into(),
            ));
        }
        if scope_type == "class" && assignment.1 != scope_id {
            return Err(DbError::InvalidInput("归属任教班级与教案空间不一致".into()));
        }
    }

    let visibility = request.visibility.as_deref().unwrap_or("private").trim();
    if !matches!(visibility, "private" | "group" | "school") {
        return Err(DbError::InvalidInput("教案可见性不合法".into()));
    }
    let lesson_date = request
        .lesson_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let grade = request
        .grade
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let id = random_id("lesson");
    tx.execute(
        "INSERT INTO lessons
           (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,grade,
            textbook_id,chapter_id,semester_id,teaching_assignment_id,template_id,
            current_version_id,lesson_date,status,visibility,row_version,created_at,updated_at,deleted_at)
         VALUES (?1,?2,?3,?4,?2,?5,?6,?7,?8,?9,?10,?11,?12,NULL,?13,'draft',?14,1,?15,?15,NULL)",
        params![
            id,
            teacher_id,
            scope_type,
            scope_id,
            request.title.trim(),
            request.subject_id.trim(),
            grade,
            request.textbook_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.chapter_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.semester_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.teaching_assignment_id.as_deref().filter(|v| !v.trim().is_empty()),
            request.template_id.as_deref().filter(|v| !v.trim().is_empty()),
            lesson_date,
            visibility,
            now
        ],
    )?;
    lesson_by_id(tx, &id)
}

pub fn save_lesson_version(
    tx: &Transaction<'_>,
    teacher_id: &str,
    request: &LessonSaveVersionRequest,
    now: &str,
) -> DbResult<(String, i64)> {
    let lesson = lesson_by_id(tx, &request.lesson_id)?;
    if lesson.author_teacher_id != teacher_id {
        return Err(DbError::InvalidInput(
            "只能给本机教师自己创建的教案追加版本".into(),
        ));
    }
    if lesson.status == "archived" {
        return Err(DbError::Conflict("教案已归档，不能追加新版本".into()));
    }
    let source = request.source.as_deref().unwrap_or("manual").trim();
    if !VERSION_SOURCES.contains(&source) {
        return Err(DbError::InvalidInput("版本来源不合法".into()));
    }
    let content = request
        .content
        .as_object()
        .ok_or_else(|| DbError::InvalidInput("教案内容必须是 JSON 对象".into()))?;
    let content_json = serde_json::to_string(content)
        .map_err(|error| DbError::Integrity(format!("教案内容无法序列化: {error}")))?;
    if content_json.len() > MAX_CONTENT_BYTES {
        return Err(DbError::InvalidInput("教案内容超过 256KB 大小限制".into()));
    }
    if let Some(parent) = request
        .parent_version_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
    {
        let belongs: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM lesson_versions WHERE id=?1 AND lesson_id=?2)",
            params![parent, lesson.id],
            |row| row.get(0),
        )?;
        if !belongs {
            return Err(DbError::NotFound("父版本不存在或不属于该教案".into()));
        }
    }
    let version_no: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version_no),0)+1 FROM lesson_versions WHERE lesson_id=?1",
        params![lesson.id],
        |row| row.get(0),
    )?;
    let id = random_id("lesson-version");
    let title = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let note = request
        .note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    tx.execute(
        "INSERT INTO lesson_versions
           (id,lesson_id,version_no,source,parent_version_id,title,content_json,ai_request_id,note,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,?8,?9)",
        params![
            id,
            lesson.id,
            version_no,
            source,
            request.parent_version_id.as_deref().filter(|v| !v.trim().is_empty()),
            title,
            content_json,
            note,
            now
        ],
    )?;
    tx.execute(
        "UPDATE lessons SET updated_at=?2 WHERE id=?1",
        params![lesson.id, now],
    )?;
    // 新版本带了标题时，教案标题随之更新（历史版本各自保留自己的标题快照）。
    if let Some(new_title) = title.as_deref().filter(|value| !value.is_empty()) {
        tx.execute(
            "UPDATE lessons SET title=?2 WHERE id=?1",
            params![lesson.id, new_title],
        )?;
    }
    Ok((id, version_no))
}

/// 删除教案（软删除，版本与历史授课记录都保留）。
///
/// 仍被未上 / 未停课节关联时先返回风险说明；教师确认后带 force 再删：
/// 这些课节的教案关联被解除（课节本身保留），已上完的课节继续指向这份教案，历史不受影响。
pub fn delete_lesson(
    tx: &Transaction<'_>,
    teacher_id: &str,
    id: &str,
    now: &str,
    force: bool,
) -> DbResult<usize> {
    let lesson = readable_lesson(tx, teacher_id, id)?;
    if lesson.author_teacher_id != teacher_id {
        return Err(DbError::InvalidInput(
            "只能删除本机教师自己创建的教案".into(),
        ));
    }
    let pending: i64 = tx.query_row(
        "SELECT count(*) FROM schedule_occurrences
          WHERE lesson_id=?1 AND deleted_at IS NULL AND status NOT IN ('done','cancelled')",
        params![id],
        |row| row.get(0),
    )?;
    if pending > 0 && !force {
        return Err(DbError::Risk(
            RiskInfo::new("删除这份教案会影响到已经排好的课")
                .impact(format!("有 {pending} 节还没上的课关联这份教案，删除后这些课节保留、但不再关联教案"))
                .impact("各版本内容和已上课节的授课记录全部保留")
                .reversible(false)
                .advice("如果只是暂时不用，可以先不删；或在课程表里把这些课改关联到别的教案"),
        ));
    }
    if pending > 0 {
        tx.execute(
            "UPDATE schedule_occurrences SET lesson_id=NULL, updated_at=?2, row_version=row_version+1
              WHERE lesson_id=?1 AND deleted_at IS NULL AND status NOT IN ('done','cancelled')",
            params![id, now],
        )?;
    }
    let changed = tx.execute(
        "UPDATE lessons SET deleted_at=?2, status='archived', updated_at=?2, row_version=row_version+1
          WHERE id=?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(changed)
}

fn version_row(row: &Row<'_>) -> rusqlite::Result<LessonVersionDto> {
    let content_json: String = row.get(6)?;
    let content: serde_json::Value = serde_json::from_str(&content_json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            6,
            rusqlite::types::Type::Text,
            format!("版本内容不是合法 JSON: {error}").into(),
        )
    })?;
    Ok(LessonVersionDto {
        id: row.get(0)?,
        lesson_id: row.get(1)?,
        version_no: row.get(2)?,
        source: row.get(3)?,
        parent_version_id: row.get(4)?,
        title: row.get(5)?,
        content,
        ai_request_id: row.get(7)?,
        note: row.get(8)?,
        created_at: row.get(9)?,
    })
}

const VERSION_COLUMNS: &str =
    "id,lesson_id,version_no,source,parent_version_id,title,content_json,ai_request_id,note,created_at";

pub fn list_lesson_versions(
    connection: &Connection,
    teacher_id: &str,
    lesson_id: &str,
) -> DbResult<Vec<LessonVersionDto>> {
    readable_lesson(connection, teacher_id, lesson_id)?;
    let mut statement = connection.prepare(&format!(
        "SELECT {VERSION_COLUMNS} FROM lesson_versions
          WHERE lesson_id=?1 ORDER BY version_no DESC"
    ))?;
    let rows = statement.query_map(params![lesson_id], version_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn get_lesson_version(
    connection: &Connection,
    teacher_id: &str,
    lesson_id: &str,
    version_id: &str,
) -> DbResult<LessonVersionDto> {
    readable_lesson(connection, teacher_id, lesson_id)?;
    connection
        .query_row(
            &format!(
                "SELECT {VERSION_COLUMNS} FROM lesson_versions
                  WHERE id=?1 AND lesson_id=?2"
            ),
            params![version_id, lesson_id],
            version_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("教案版本不存在或不属于该教案".into())
            }
            other => other.into(),
        })
}

pub fn set_current_version(
    tx: &Transaction<'_>,
    teacher_id: &str,
    lesson_id: &str,
    version_id: &str,
    now: &str,
) -> DbResult<()> {
    let lesson = readable_lesson(tx, teacher_id, lesson_id)?;
    if lesson.author_teacher_id != teacher_id {
        return Err(DbError::InvalidInput(
            "只能给本机教师自己创建的教案设置当前版本".into(),
        ));
    }
    let belongs: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM lesson_versions WHERE id=?1 AND lesson_id=?2)",
        params![version_id, lesson.id],
        |row| row.get(0),
    )?;
    if !belongs {
        return Err(DbError::NotFound("教案版本不存在或不属于该教案".into()));
    }
    tx.execute(
        "UPDATE lessons SET current_version_id=?2, updated_at=?3 WHERE id=?1",
        params![lesson.id, version_id, now],
    )?;
    Ok(())
}

// ---------- T3-4 教案模板 ----------

/// 内置两套模板的固定 ID 与结构。幂等：已存在（含用户改过名称）不覆盖。
pub const BUILTIN_TEMPLATES: [(&str, &str, &str); 2] = [
    (
        "tpl-builtin-standard",
        "标准教案（目标-环节-作业）",
        r#"{
  "sections": [
    {"key": "objectives", "label": "教学目标", "type": "text", "required": true},
    {"key": "keyPoints", "label": "重点难点", "type": "text", "required": true},
    {"key": "preparation", "label": "课前准备", "type": "text", "required": false},
    {"key": "stages", "label": "教学环节", "type": "stages", "required": true},
    {"key": "blackboard", "label": "板书设计", "type": "text", "required": false},
    {"key": "homework", "label": "作业布置", "type": "text", "required": true}
  ]
}"#,
    ),
    (
        "tpl-builtin-inquiry",
        "探究实验课（问题-探究-结论）",
        r#"{
  "sections": [
    {"key": "question", "label": "驱动问题", "type": "text", "required": true},
    {"key": "hypothesis", "label": "学生猜想", "type": "text", "required": false},
    {"key": "experiment", "label": "实验设计", "type": "text", "required": true},
    {"key": "safety", "label": "安全要点", "type": "text", "required": true},
    {"key": "stages", "label": "探究环节", "type": "stages", "required": true},
    {"key": "conclusion", "label": "结论与延伸", "type": "text", "required": false}
  ]
}"#,
    ),
];

fn template_row(row: &Row<'_>) -> rusqlite::Result<LessonTemplateDto> {
    let structure_json: String = row.get(3)?;
    let structure: serde_json::Value = serde_json::from_str(&structure_json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            format!("模板结构不是合法 JSON: {error}").into(),
        )
    })?;
    Ok(LessonTemplateDto {
        id: row.get(0)?,
        name: row.get(1)?,
        subject_id: row.get(2)?,
        structure,
        is_builtin: row.get::<_, i64>(4)? == 1,
    })
}

pub fn ensure_builtin_templates(connection: &Connection, now: &str) -> DbResult<()> {
    for (id, name, structure_json) in BUILTIN_TEMPLATES {
        connection.execute(
            "INSERT INTO lesson_templates (id,name,subject_id,structure_json,is_builtin,created_at,updated_at)
             VALUES (?1,?2,NULL,?3,1,?4,?4)
             ON CONFLICT(id) DO NOTHING",
            params![id, name, structure_json, now],
        )?;
    }
    Ok(())
}

pub fn list_templates(connection: &Connection) -> DbResult<Vec<LessonTemplateDto>> {
    let mut statement = connection.prepare(
        "SELECT id,name,subject_id,structure_json,is_builtin
           FROM lesson_templates ORDER BY is_builtin DESC, name, id",
    )?;
    let rows = statement.query_map([], template_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

// ---------- 审计留痕（audit_log 受控写入） ----------

/// 审计写入只追加；对象引用一律哈希，不落明文（DDL 约束由 CHECK 兜底）。
pub struct AuditEntry<'a> {
    pub actor_teacher_id: Option<&'a str>,
    pub action: &'a str,
    pub object_type: Option<&'a str>,
    pub object_ref_hash: Option<&'a str>,
    pub scope_type: Option<&'a str>,
    pub scope_id: Option<&'a str>,
    pub result: &'a str,
    pub meta_json: Option<&'a str>,
}

pub fn write_audit(tx: &Transaction<'_>, entry: AuditEntry<'_>, now: &str) -> DbResult<()> {
    if !matches!(entry.result, "ok" | "denied" | "error") {
        return Err(DbError::InvalidInput("审计结果枚举不合法".into()));
    }
    let retention_until = {
        // 保留 3650 天：按 now 前推约 10 年（按 365 天/年近似，审计用途足够）
        let year: i64 = now.get(0..4).and_then(|v| v.parse().ok()).unwrap_or(2026);
        let rest = now.get(4..).unwrap_or("-01-01T00:00:00Z");
        format!("{:04}{}", year + 10, rest)
    };
    tx.execute(
        "INSERT INTO audit_log
           (id,at,actor_teacher_id,action,object_type,object_ref_hash,scope_type,scope_id,result,meta_json,retention_until)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            random_id("audit"),
            now,
            entry.actor_teacher_id,
            entry.action,
            entry.object_type,
            entry.object_ref_hash,
            entry.scope_type,
            entry.scope_id,
            entry.result,
            entry.meta_json,
            retention_until
        ],
    )?;
    Ok(())
}

/// 供服务层在事务外读取最近审计（数据安全页展示）。
pub fn list_recent_audit(
    connection: &Connection,
    limit: i64,
) -> DbResult<Vec<AuditLogDto>> {
    let mut statement = connection.prepare(
        "SELECT id,at,actor_teacher_id,action,object_type,object_ref_hash,scope_type,scope_id,result,meta_json
           FROM audit_log ORDER BY at DESC, id LIMIT ?1",
    )?;
    let rows = statement.query_map(params![limit], |row| {
        Ok(AuditLogDto {
            id: row.get(0)?,
            at: row.get(1)?,
            actor_teacher_id: row.get(2)?,
            action: row.get(3)?,
            object_type: row.get(4)?,
            object_ref_hash: row.get(5)?,
            scope_type: row.get(6)?,
            scope_id: row.get(7)?,
            result: row.get(8)?,
            meta_json: row.get(9)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
