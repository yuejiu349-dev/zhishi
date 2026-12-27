use super::error::{DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

pub const INIT_SQL: &str = include_str!("../../../db/v1.2.1/001_init_p0.sql");
pub const HISTORY_PROTECTION_SQL: &str =
    include_str!("../../../db/v1.2.1/002_v122_history_protection.sql");
pub const WORKBENCH_SQL: &str =
    include_str!("../../../db/v1.2.1/003_workbench_schedule_workflow.sql");
pub const PROFILE_SQL: &str = include_str!("../../../db/v1.2.1/004_profile_multi_teacher.sql");

#[derive(Clone, Copy, Debug)]
pub struct Migration<'a> {
    pub version: u32,
    pub name: &'a str,
    pub sql: &'a str,
}

pub const CORE_MIGRATIONS: &[Migration<'_>] = &[
    Migration {
        version: 1,
        name: "001_init_p0",
        sql: INIT_SQL,
    },
    Migration {
        version: 2,
        name: "002_v122_history_protection",
        sql: HISTORY_PROTECTION_SQL,
    },
    Migration {
        version: 3,
        name: "003_workbench_schedule_workflow",
        sql: WORKBENCH_SQL,
    },
    Migration {
        version: 4,
        name: "004_profile_multi_teacher",
        sql: PROFILE_SQL,
    },
];

/// 手写迁移执行器：逐版本单事务、SHA-256 校验、只向前、升级前强制备份回调。
pub(crate) fn migrate<F>(
    connection: &mut Connection,
    migrations: &[Migration<'_>],
    mut before_upgrade: F,
) -> DbResult<()>
where
    F: FnMut(u32) -> DbResult<()>,
{
    validate_migration_list(migrations)?;
    verify_applied_checksums(connection, migrations)?;

    if database_is_empty(connection)? {
        // 当前权威 001 已内嵌 002；结构与两个基线记录在同一事务落库。
        apply_migration(connection, &migrations[0], migrations.get(1))?;
    }

    let structural_version = structural_version(connection)?;
    if structural_version == 0 {
        return Err(DbError::InvalidMigration(
            "非空数据库缺少 app_meta/schema_migrations，拒绝猜测基线".into(),
        ));
    }

    let recorded_version = recorded_version(connection)?;
    let current = if recorded_version == 0 {
        // 兼容直接 executescript 建出的开发库。新版 001 的 app_meta 仍写 1，
        // 因此无迁移记录时以可验证的结构为准；否则沿用显式版本标记。
        if structural_version == 2 {
            2
        } else if structural_version == 3 {
            3
        } else if structural_version == 4 {
            4
        } else {
            explicit_version(connection)?.unwrap_or(structural_version)
        }
    } else {
        if let Some(explicit) = explicit_version(connection)? {
            if explicit != recorded_version {
                return Err(DbError::VersionMismatch(format!(
                    "schema_migrations=V{recorded_version:03}，app_meta/user_version=V{explicit:03}"
                )));
            }
        }
        recorded_version
    };

    let supported = migrations.last().expect("非空迁移清单").version;
    if current > supported {
        return Err(DbError::FutureVersion {
            found: current,
            supported,
        });
    }
    if current <= 2 && (current == 2) != (structural_version == 2) {
        return Err(DbError::VersionMismatch(format!(
            "版本记录为 V{current:03}，实际结构为 V{structural_version:03}"
        )));
    }
    if current >= 2 && current < 3 && !has_v3_schema(connection)? {
        // V2 库升级到 V3 前不额外校验结构（V003 只增表和列，结构差异就是缺失本身）。
    }

    adopt_missing_records(connection, migrations, current)?;
    set_schema_version(connection, current)?;

    if current < supported {
        before_upgrade(current).map_err(|error| DbError::Backup(error.to_string()))?;
    }
    for migration in migrations.iter().filter(|item| item.version > current) {
        apply_migration(connection, migration, None)?;
    }

    verify_applied_checksums(connection, migrations)?;
    Ok(())
}

fn validate_migration_list(migrations: &[Migration<'_>]) -> DbResult<()> {
    if migrations.is_empty() {
        return Err(DbError::InvalidMigration("迁移清单为空".into()));
    }
    for (index, migration) in migrations.iter().enumerate() {
        let expected = index as u32 + 1;
        if migration.version != expected
            || migration.name.trim().is_empty()
            || migration.sql.trim().is_empty()
        {
            return Err(DbError::InvalidMigration(format!(
                "版本必须从 V001 连续递增，发现问题项 V{:03}",
                migration.version
            )));
        }
    }
    Ok(())
}

fn database_is_empty(connection: &Connection) -> DbResult<bool> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )?;
    Ok(count == 0)
}

fn apply_migration(
    connection: &Connection,
    migration: &Migration<'_>,
    integrated_baseline: Option<&Migration<'_>>,
) -> DbResult<()> {
    // 002 自带 BEGIN/COMMIT 与 foreign_keys 开关。执行时剥离这些外壳，由 runner 统一接管；
    // SQL 文件本身保持权威且不变。这样失败时连其内部版本记录也一起回滚。
    connection.execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;")?;
    let result = (|| -> DbResult<()> {
        connection.execute_batch(&runner_sql(migration.sql))?;
        record_migration(connection, migration)?;
        let effective_version = match integrated_baseline {
            Some(baseline) if has_v2_schema(connection)? => {
                record_migration(connection, baseline)?;
                baseline.version
            }
            _ => migration.version,
        };
        set_schema_version(connection, effective_version)?;
        let fk_violations: i64 =
            connection.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })?;
        if fk_violations != 0 {
            return Err(DbError::Integrity(format!(
                "V{:03} 迁移后存在 {fk_violations} 条外键违规",
                migration.version
            )));
        }
        Ok(())
    })();

    match result {
        Ok(()) => {
            connection.execute_batch("COMMIT; PRAGMA foreign_keys = ON;")?;
            Ok(())
        }
        Err(error) => {
            let rollback = connection.execute_batch("ROLLBACK; PRAGMA foreign_keys = ON;");
            if let Err(rollback_error) = rollback {
                return Err(DbError::InvalidMigration(format!(
                    "V{:03} 失败：{error}；回滚也失败：{rollback_error}",
                    migration.version
                )));
            }
            Err(error)
        }
    }
}

fn runner_sql(sql: &str) -> String {
    let lines: Vec<&str> = sql.lines().collect();
    let normalized = |line: &str| {
        line.trim()
            .trim_end_matches(';')
            .trim()
            .to_ascii_uppercase()
    };
    let first_ddl = lines.iter().position(|line| {
        let statement = normalized(line);
        ["CREATE ", "ALTER ", "DROP ", "INSERT ", "UPDATE "]
            .iter()
            .any(|prefix| statement.starts_with(prefix))
    });
    // 只有位于首条 DDL 之前的 BEGIN[ IMMEDIATE| DEFERRED| EXCLUSIVE| TRANSACTION] 才是迁移事务；
    // 触发器体内的 BEGIN 都在 DDL 之后，必须原样保留。
    let transaction_begin = lines
        .iter()
        .position(|line| normalized(line).starts_with("BEGIN"))
        .filter(|begin| first_ddl.is_none_or(|ddl| *begin < ddl));
    let transaction_commit =
        transaction_begin.and_then(|_| lines.iter().rposition(|line| normalized(line) == "COMMIT"));

    lines
        .iter()
        .enumerate()
        .filter(|(index, line)| {
            let statement = normalized(line);
            Some(*index) != transaction_begin
                && Some(*index) != transaction_commit
                && ![
                    "PRAGMA FOREIGN_KEYS",
                    "PRAGMA JOURNAL_MODE",
                    "PRAGMA SYNCHRONOUS",
                    "PRAGMA BUSY_TIMEOUT",
                ]
                .iter()
                .any(|prefix| statement.starts_with(prefix))
        })
        .map(|(_, line)| *line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn record_migration(connection: &Connection, migration: &Migration<'_>) -> DbResult<()> {
    let checksum = checksum(migration.sql);
    connection.execute(
        "INSERT INTO schema_migrations (version, name, checksum, applied_at)
         VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(version) DO UPDATE SET
           name = excluded.name,
           checksum = excluded.checksum,
           applied_at = excluded.applied_at",
        params![migration.version, migration.name, checksum],
    )?;
    Ok(())
}

fn set_schema_version(connection: &Connection, version: u32) -> DbResult<()> {
    connection.execute(
        "INSERT INTO app_meta (key, value, updated_at)
         VALUES ('schema_version', ?1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
        params![version.to_string()],
    )?;
    connection.pragma_update(None, "user_version", version)?;
    Ok(())
}

fn adopt_missing_records(
    connection: &Connection,
    migrations: &[Migration<'_>],
    current: u32,
) -> DbResult<()> {
    connection.execute_batch("BEGIN IMMEDIATE;")?;
    let result = (|| -> DbResult<()> {
        for migration in migrations.iter().filter(|item| item.version <= current) {
            connection.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, name, checksum, applied_at)
                 VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
                params![migration.version, migration.name, checksum(migration.sql)],
            )?;
        }
        set_schema_version(connection, current)?;
        Ok(())
    })();
    match result {
        Ok(()) => connection.execute_batch("COMMIT;")?,
        Err(error) => {
            connection.execute_batch("ROLLBACK;")?;
            return Err(error);
        }
    }
    Ok(())
}

fn verify_applied_checksums(connection: &Connection, migrations: &[Migration<'_>]) -> DbResult<()> {
    if !table_exists(connection, "schema_migrations")? {
        return Ok(());
    }
    let supported = migrations.last().expect("非空迁移清单").version;
    let mut statement =
        connection.prepare("SELECT version, name, checksum FROM schema_migrations")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (version, name, applied_checksum) = row?;
        let migration = migrations
            .iter()
            .find(|item| item.version == version)
            .ok_or(DbError::FutureVersion {
                found: version,
                supported,
            })?;
        if migration.name != name || checksum(migration.sql) != applied_checksum {
            return Err(DbError::ChecksumMismatch { version });
        }
    }
    Ok(())
}

fn recorded_version(connection: &Connection) -> DbResult<u32> {
    if !table_exists(connection, "schema_migrations")? {
        return Ok(0);
    }
    Ok(connection.query_row(
        "SELECT coalesce(max(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?)
}

fn explicit_version(connection: &Connection) -> DbResult<Option<u32>> {
    let user_version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let app_version = connection
        .query_row(
            "SELECT value FROM app_meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .map(|value| parse_schema_version(&value))
        .transpose()?;
    match (user_version, app_version) {
        (0, None) => Ok(None),
        (0, Some(app)) => Ok(Some(app)),
        (user, None) => Ok(Some(user)),
        (user, Some(app)) if user == app => Ok(Some(user)),
        (user, Some(app)) => Err(DbError::VersionMismatch(format!(
            "user_version={user}，app_meta.schema_version={app}"
        ))),
    }
}

fn parse_schema_version(value: &str) -> DbResult<u32> {
    if let Ok(version) = value.parse::<u32>() {
        return Ok(version);
    }
    match value.trim() {
        // 权威 002 的历史写法；执行完成后 runner 会统一归一为整数 2。
        "1.2.1" => Ok(1),
        "1.2.2" => Ok(2),
        _ => Err(DbError::VersionMismatch(format!(
            "无法解析 app_meta.schema_version={value:?}"
        ))),
    }
}

fn structural_version(connection: &Connection) -> DbResult<u32> {
    if !table_exists(connection, "app_meta")? {
        return Ok(0);
    }
    if has_v4_schema(connection)? {
        Ok(4)
    } else if has_v3_schema(connection)? {
        Ok(3)
    } else if has_v2_schema(connection)? {
        Ok(2)
    } else {
        Ok(1)
    }
}

fn has_v2_schema(connection: &Connection) -> DbResult<bool> {
    Ok(table_exists(connection, "maintenance_windows")?
        && column_exists(connection, "lessons", "author_teacher_id")?
        && column_exists(connection, "teaching_assignments", "voided_at")?
        && column_exists(connection, "class_management_roles", "voided_at")?)
}

fn has_v3_schema(connection: &Connection) -> DbResult<bool> {
    Ok(table_exists(connection, "schedule_occurrences")?
        && column_exists(connection, "lessons", "is_template")?)
}

fn has_v4_schema(connection: &Connection) -> DbResult<bool> {
    Ok(column_exists(connection, "teachers", "password_hash")?
        && column_exists(connection, "classes", "owner_teacher_id")?)
}

fn table_exists(connection: &Connection, table: &str) -> DbResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        params![table],
        |row| row.get(0),
    )?)
}

fn column_exists(connection: &Connection, table: &str, column: &str) -> DbResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
        params![table, column],
        |row| row.get(0),
    )?)
}

pub fn checksum(sql: &str) -> String {
    format!("{:x}", Sha256::digest(sql.as_bytes()))
}
