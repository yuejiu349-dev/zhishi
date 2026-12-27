//! SQLCipher 数据库操作：打开、建 schema、播种、导出、换钥、完整性检查。
//!
//! 关键约定：
//!   * 所有密钥都以 **raw key** 形式传入（32 字节 hex），跳过 SQLCipher 的口令 KDF。
//!     口令只在"外部迁移包"里出现一次，由 Argon2id 转成 KEK 包裹 DEK。
//!   * 导出用 SQLCipher 官方的 sqlcipher_export()，它按页重写整库，
//!     因此 WAL 里的未落盘内容也会被一致性读出（这是选它而不是拷文件的原因）。
//!   * 恢复后换钥用 PRAGMA rekey，让库文件从"包密钥"变成"本机密钥"。

use crate::crypto::KEY_LEN;
use rusqlite::Connection;
use std::path::Path;

/// 直接使用 P0 的迁移脚本建库 —— T0 顺带验证真实 schema 在 SQLCipher 上能否执行。
pub const SCHEMA_SQL: &str = include_str!("../../db/v1.2.1/001_init_p0.sql");

fn key_sql(key: &[u8; KEY_LEN]) -> String {
    format!("x'{}'", hex::encode(key))
}

pub fn open_encrypted(path: &Path, key: &[u8; KEY_LEN]) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("打开库失败: {e}"))?;
    conn.pragma_update(None, "key", key_sql(key))
        .map_err(|e| format!("设置密钥失败: {e}"))?;
    // 必须真正读一次才能确认密钥正确
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("密钥校验失败（库可能未加密/密钥错误）: {e}"))?;
    conn.pragma_update(None, "foreign_keys", true).ok();
    Ok(conn)
}

pub fn cipher_version(conn: &Connection) -> String {
    conn.query_row("PRAGMA cipher_version", [], |r| r.get::<_, String>(0))
        .unwrap_or_else(|_| "unknown（不是 SQLCipher 构建）".into())
}

pub fn sqlite_version(conn: &Connection) -> String {
    conn.query_row("SELECT sqlite_version()", [], |r| r.get::<_, String>(0))
        .unwrap_or_else(|_| "?".into())
}

pub fn apply_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA_SQL)
        .map_err(|e| format!("执行 P0 建表脚本失败: {e}"))?;
    Ok(())
}

pub fn integrity_ok(conn: &Connection) -> Result<String, String> {
    let v: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| format!("integrity_check 执行失败: {e}"))?;
    Ok(v)
}

pub fn fk_violations(conn: &Connection) -> Result<usize, String> {
    let mut stmt = conn
        .prepare("PRAGMA foreign_key_check")
        .map_err(|e| format!("foreign_key_check 失败: {e}"))?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut n = 0;
    while rows.next().map_err(|e| e.to_string())?.is_some() {
        n += 1;
    }
    Ok(n)
}

pub fn checkpoint(conn: &Connection) -> Result<(), String> {
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .or_else(|e| match e {
            // wal_checkpoint 返回一行三列，用 query_row 会报类型错，改走 execute_batch
            _ => {
                conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                    .map_err(|e2| format!("wal_checkpoint 失败: {e2}"))
            }
        })
}

pub fn table_count(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        [],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

pub fn table_stats(conn: &Connection) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (label, sql) in [
        ("teachers", "SELECT count(*) FROM teachers"),
        ("classes", "SELECT count(*) FROM classes"),
        ("students", "SELECT count(*) FROM students"),
        ("lessons", "SELECT count(*) FROM lessons"),
        ("lesson_versions", "SELECT count(*) FROM lesson_versions"),
        ("open_lessons", "SELECT count(*) FROM open_lessons"),
        ("teaching_assignments", "SELECT count(*) FROM teaching_assignments"),
        ("attachments", "SELECT count(*) FROM attachments"),
    ] {
        let n: i64 = conn
            .query_row(sql, [], |r| r.get(0))
            .map_err(|e| format!("统计 {label} 失败: {e}"))?;
        out.push((label.to_string(), n.to_string()));
    }
    Ok(out)
}

/// 用 SQLCipher 官方导出：把当前库整库重写到一个用 target_key 加密的新库。
/// 目标文件若已存在必须先删除，否则 attach 会追加/失败。
pub fn export_encrypted(
    conn: &Connection,
    target: &Path,
    target_key: &[u8; KEY_LEN],
) -> Result<(), String> {
    let _ = std::fs::remove_file(target);
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("创建导出目录失败: {e}"))?;
    }
    let path_str = target.to_string_lossy().replace('\'', "''");
    conn.execute(
        &format!("ATTACH DATABASE '{path_str}' AS exportdb KEY \"{}\"", key_sql(target_key)),
        [],
    )
    .map_err(|e| format!("ATTACH 导出库失败: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT sqlcipher_export('exportdb')")
        .map_err(|e| format!("准备 sqlcipher_export 失败: {e}"))?;
    let mut rows = stmt.query([]).map_err(|e| format!("sqlcipher_export 执行失败: {e}"))?;
    while rows.next().map_err(|e| e.to_string())?.is_some() {}
    drop(rows);
    drop(stmt);

    conn.execute_batch("DETACH DATABASE exportdb")
        .map_err(|e| format!("DETACH 失败: {e}"))?;
    Ok(())
}

/// 恢复后换绑本机密钥：库文件从包密钥改为设备密钥。
pub fn rekey(conn: &Connection, new_key: &[u8; KEY_LEN]) -> Result<(), String> {
    conn.pragma_update(None, "rekey", key_sql(new_key))
        .map_err(|e| format!("PRAGMA rekey 失败: {e}"))?;
    Ok(())
}

/// 播种：教师、学校、学年学期、班级、学生、任教/管理关系、教案+版本、公开课、附件元数据。
/// 返回 (学生姓名, 教案标题)，供后续"恢复后逐字段比对"使用。
pub fn seed(conn: &Connection, attachment_sha: &str, attachment_size: i64) -> Result<(String, String), String> {
    let t = "2026-09-01T00:00:00Z";
    let d = "2026-09-01";
    conn.execute_batch(&format!(
        r#"
INSERT INTO schools VALUES ('sch1','示例市第三中学',NULL,'{t}','{t}');
INSERT INTO teachers VALUES ('t1','王老师',NULL,NULL,'sub_chem','active',NULL,'{t}','{t}',NULL);
INSERT INTO teachers VALUES ('t2','李老师',NULL,NULL,'sub_chem','active',NULL,'{t}','{t}',NULL);
INSERT INTO teacher_employments VALUES ('e1','t1','sch1','{d}',NULL,'full_time','active',NULL,'{t}','{t}');
INSERT INTO academic_years VALUES ('y1','2026-2027','2026-09-01','2027-07-10',1,'{t}','{t}');
INSERT INTO semesters VALUES ('s1','y1','第一学期',1,'2026-09-01','2027-01-20',1,'{t}','{t}');
INSERT INTO classes VALUES ('c1','y1','初三(2)班','初三',2,'active',NULL,1,'{t}','{t}',NULL);
INSERT INTO students (id,name,created_at,updated_at) VALUES ('st1','张三','{t}','{t}');
INSERT INTO students (id,name,created_at,updated_at) VALUES ('st2','李四','{t}','{t}');
INSERT INTO students (id,name,created_at,updated_at) VALUES ('st3','王五','{t}','{t}');
INSERT INTO student_class_history VALUES ('h1','st1','c1','s1','{d}',NULL,'enroll',NULL,'{t}','{t}');
INSERT INTO student_class_history VALUES ('h2','st2','c1','s1','{d}',NULL,'enroll',NULL,'{t}','{t}');
INSERT INTO student_class_history VALUES ('h3','st3','c1','s1','{d}',NULL,'enroll',NULL,'{t}','{t}');
INSERT INTO teaching_assignments VALUES ('tas1','t1','c1','sub_chem','s1','regular','{d}',NULL,'active',NULL,NULL,'{t}','{t}',NULL,NULL);
INSERT INTO class_management_roles VALUES ('cmr1','t1','c1','s1','homeroom',0,'{d}',NULL,'active',NULL,NULL,'{t}','{t}',NULL,NULL);
INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,status,visibility,row_version,created_at,updated_at)
  VALUES ('l1','t1','personal','t1','t1','氧气的实验室制法','sub_chem','draft','private',1,'{t}','{t}');
INSERT INTO lesson_versions VALUES ('v1','l1',1,'manual',NULL,NULL,'{{"objective":"掌握排水集气法"}}',NULL,NULL,'{t}');
INSERT INTO open_lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,status,relation,visibility,row_version,created_at,updated_at)
  VALUES ('ol1','t1','personal','t1','t1','氧气的性质（校级公开课）','sub_chem','draft','original','private',1,'{t}','{t}');
INSERT INTO attachments VALUES ('a1','{attachment_sha}','实验报告.pdf','application/pdf',{attachment_size},'aes-gcm','{t}',NULL);
INSERT INTO app_meta (key,value,updated_at) VALUES ('schema_version','1.2.2','{t}')
  ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at;
INSERT INTO app_meta (key,value,updated_at) VALUES ('install_id','install-A','{t}')
  ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at;
"#
    ))
    .map_err(|e| format!("播种测试数据失败: {e}"))?;
    Ok(("张三".to_string(), "氧气的实验室制法".to_string()))
}

/// 恢复后逐字段比对：用一条复杂查询确认跨表关系仍然完整
pub fn verify_relations(conn: &Connection) -> Result<String, String> {
    let row: (String, String, String, String, String) = conn
        .query_row(
            "SELECT s.name, c.name, t.name, l.title, ol.title
               FROM students s
               JOIN student_class_history h ON h.student_id = s.id AND h.left_on IS NULL
               JOIN classes c ON c.id = h.class_id
               JOIN teaching_assignments ta ON ta.class_id = c.id AND ta.end_date IS NULL
               JOIN teachers t ON t.id = ta.teacher_id
               JOIN lessons l ON l.author_teacher_id = t.id
               JOIN open_lessons ol ON ol.author_teacher_id = t.id
              WHERE s.id = 'st1' LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|e| format!("跨表关系查询失败: {e}"))?;
    Ok(format!(
        "学生={} 班级={} 教师={} 教案={} 公开课={}",
        row.0, row.1, row.2, row.3, row.4
    ))
}
