use super::migrations::{Migration, CORE_MIGRATIONS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) struct TempDbPath(PathBuf);

impl TempDbPath {
    pub(crate) fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("zhishi-{label}-{}-{id}.db", std::process::id())))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDbPath {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let path = format!("{}{suffix}", self.0.display());
            let _ = std::fs::remove_file(path);
        }
    }
}

/// 由当前权威 001 逆向生成测试专用 V1.2.1 基线，不新增或篡改权威 DDL。
pub(crate) fn legacy_001() -> String {
    let mut sql = remove_section(
        CORE_MIGRATIONS[0].sql,
        "-- ---------- 10.9 受控维护窗口",
        "-- ---------- 11.",
    );
    sql = remove_section(&sql, "-- 11.7 任教关系 / 班级管理关系", "-- ---------- 12.");
    sql = sql
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with("voided_at ")
                && !line.starts_with("void_reason ")
                && !line.starts_with("CHECK (voided_at ")
        })
        .collect::<Vec<_>>()
        .join("\n");
    sql = sql.replace(
        "CHECK (end_date IS NULL OR end_date >= start_date),",
        "CHECK (end_date IS NULL OR end_date >= start_date)",
    );
    sql = sql.replace(" AND voided_at IS NULL", "");
    for (new, old) in [
        ("author_teacher_id", "owner_teacher_id"),
        ("idx_lessons_author", "idx_lessons_owner"),
        ("idx_materials_author", "idx_materials_owner"),
        ("idx_ol_author", "idx_ol_owner"),
        ("trg_ol_author_immutable", "trg_ol_owner_immutable"),
        (
            "trg_lessons_author_immutable",
            "trg_lessons_owner_immutable",
        ),
    ] {
        sql = sql.replace(new, old);
    }
    assert!(!sql.contains("CREATE TABLE maintenance_windows"));
    assert!(!sql.contains("author_teacher_id"));
    assert!(!sql.contains("void_reason"));
    sql
}

pub(crate) fn legacy_migration(sql: &str) -> Migration<'_> {
    Migration {
        version: 1,
        name: "001_init_p0",
        sql,
    }
}

fn remove_section(sql: &str, start: &str, end: &str) -> String {
    let begin = sql.find(start).expect("测试基线起点必须存在");
    let finish = sql[begin..].find(end).expect("测试基线终点必须存在") + begin;
    let mut result = sql.to_string();
    result.replace_range(begin..finish, "");
    result
}
