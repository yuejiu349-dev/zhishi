use super::connection::{open_connection, schema_version};
use super::error::DbError;
use super::migrations::{migrate, Migration, CORE_MIGRATIONS};
use super::testing::{legacy_001, legacy_migration, TempDbPath};
use super::{validate_database, Db, DB_KEY_LEN};
use rusqlite::{params, Connection};
use std::cell::Cell;

const KEY: &[u8; DB_KEY_LEN] = &[0x42; DB_KEY_LEN];
const T0: &str = "2026-09-01T00:00:00Z";

#[test]
fn sqlcipher_open_rejects_wrong_key_and_does_not_write_plaintext() {
    let path = TempDbPath::new("encrypted");
    let db = Db::open_with_backup(path.path(), KEY, |_| Ok(())).expect("打开加密库");
    db.write(|tx| {
        tx.execute(
            "INSERT INTO teachers
               (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at)
             VALUES ('secret-teacher','绝密姓名',NULL,NULL,NULL,'active',NULL,?1,?1,NULL)",
            params![T0],
        )?;
        Ok(())
    })
    .expect("写入密文库");
    assert_eq!(db.read(|c| Ok(schema_version(c)?)).unwrap(), 3);
    db.read(|c| {
        assert_eq!(
            c.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            c.query_row("PRAGMA busy_timeout", [], |r| r.get::<_, i64>(0))?,
            5_000
        );
        let mode: String = c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        assert_eq!(mode, "wal");
        validate_database(c)
    })
    .unwrap();
    drop(db);

    let bytes = std::fs::read(path.path()).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"));
    assert!(!bytes
        .windows("绝密姓名".len())
        .any(|window| window == "绝密姓名".as_bytes()));
    assert!(Db::open_with_backup(path.path(), &[0x24; DB_KEY_LEN], |_| Ok(())).is_err());
}

#[test]
fn concurrent_commands_wait_for_the_connection_lock() {
    let path = TempDbPath::new("lock-wait");
    let db = std::sync::Arc::new(Db::open_with_backup(path.path(), KEY, |_| Ok(())).expect("打开"));
    let barrier = std::sync::Barrier::new(8);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for index in 0..8 {
            let db = db.clone();
            let barrier = &barrier;
            let failures = &failures;
            scope.spawn(move || {
                barrier.wait();
                for round in 0..150 {
                    let result = if index % 2 == 0 {
                        db.read(|connection| Ok(schema_version(connection)?))
                            .map(|_| ())
                    } else {
                        let id = format!("lock-wait-{index}-{round}");
                        db.write(|tx| {
                            tx.execute(
                                "INSERT INTO teachers
                                   (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at)
                                 VALUES (?1,'并发写入',NULL,NULL,NULL,'active',NULL,?2,?2,NULL)",
                                params![id, T0],
                            )?;
                            Ok(())
                        })
                    };
                    if let Err(error) = result {
                        failures.lock().expect("failures").push(error.to_string());
                    }
                }
            });
        }
    });
    assert!(
        failures.lock().expect("failures").is_empty(),
        "并发命令应排队等锁，不应报错：{:?}",
        failures.lock().expect("failures")
    );
    let teachers: i64 = db
        .read(|connection| {
            Ok(connection.query_row(
                "SELECT count(*) FROM teachers WHERE name = '并发写入'",
                [],
                |row| row.get(0),
            )?)
        })
        .expect("count");
    assert_eq!(teachers, 4 * 150, "每次写入都应成功落库");
}

#[test]
fn fresh_001_records_integrated_002_without_replaying_it() {
    let path = TempDbPath::new("fresh");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    migrate(&mut connection, CORE_MIGRATIONS, |_| Ok(())).expect("全新建库");

    assert_eq!(schema_version(&connection).unwrap(), 3);
    assert_eq!(
        scalar(&connection, "SELECT count(*) FROM schema_migrations"),
        3
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
        ),
        56
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM sqlite_master WHERE type='trigger'"
        ),
        23
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT length(checksum) FROM schema_migrations WHERE version=3"
        ),
        64
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT cast(value AS INTEGER) FROM app_meta WHERE key='schema_version'"
        ),
        3
    );
    validate_database(&connection).unwrap();
}

#[test]
fn legacy_001_upgrades_through_real_002_and_preserves_rows() {
    let path = TempDbPath::new("upgrade");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    let legacy = legacy_001();
    // 模拟文档所述旧开发机：直接 executescript，尚无 runner 写入的 checksum/user_version。
    connection.execute_batch(&legacy).expect("建立 V1.2.1 基线");
    insert_teacher(&connection, "before-upgrade");

    let backups = Cell::new(0);
    migrate(&mut connection, CORE_MIGRATIONS, |version| {
        assert_eq!(version, 1);
        backups.set(backups.get() + 1);
        Ok(())
    })
    .expect("001 -> 002 -> 003 升级");

    assert_eq!(backups.get(), 1);
    assert_eq!(schema_version(&connection).unwrap(), 3);
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM teachers WHERE id='before-upgrade'"
        ),
        1
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM pragma_table_info('lessons') WHERE name='author_teacher_id'"
        ),
        1
    );
    assert_eq!(scalar(&connection, "SELECT count(*) FROM pragma_table_info('teaching_assignments') WHERE name IN ('voided_at','void_reason')"), 2);
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='maintenance_windows'"
        ),
        1
    );
    assert_eq!(
        scalar(&connection, "SELECT count(*) FROM schema_migrations"),
        3
    );
    validate_database(&connection).unwrap();

    // 再启动必须幂等，不重复备份、不重复 ALTER。
    migrate(&mut connection, CORE_MIGRATIONS, |_| {
        panic!("已是最新版本，不应再次备份")
    })
    .unwrap();
}

#[test]
fn injected_002_failure_rolls_back_schema_version_and_data_changes() {
    let path = TempDbPath::new("rollback");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    let legacy = legacy_001();
    let first = [legacy_migration(&legacy)];
    migrate(&mut connection, &first, |_| Ok(())).unwrap();
    insert_teacher(&connection, "survivor");

    let bad = [
        legacy_migration(&legacy),
        Migration {
            version: 2,
            name: "002_injected_failure",
            sql: "ALTER TABLE teachers ADD COLUMN migration_marker TEXT;\n\
                  UPDATE teachers SET name='不得提交' WHERE id='survivor';\n\
                  INSERT INTO table_that_does_not_exist VALUES (1);",
        },
    ];
    let error = migrate(&mut connection, &bad, |_| Ok(())).unwrap_err();
    assert!(matches!(error, DbError::Sqlite(_)), "实际错误：{error}");

    assert_eq!(schema_version(&connection).unwrap(), 1);
    assert_eq!(
        scalar(&connection, "SELECT count(*) FROM schema_migrations"),
        1
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM pragma_table_info('teachers') WHERE name='migration_marker'"
        ),
        0
    );
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM teachers WHERE id='survivor' AND name='survivor'"
        ),
        1
    );
    assert_eq!(foreign_key_violations(&connection), 0);
}

#[test]
fn backup_failure_prevents_upgrade() {
    let path = TempDbPath::new("backup-gate");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    connection.execute_batch(&legacy_001()).unwrap();
    let error = migrate(&mut connection, CORE_MIGRATIONS, |_| {
        Err(DbError::Backup("injected".into()))
    })
    .unwrap_err();
    assert!(matches!(error, DbError::Backup(_)));
    assert_eq!(schema_version(&connection).unwrap(), 1);
    assert_eq!(
        scalar(
            &connection,
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='maintenance_windows'"
        ),
        0
    );
}

#[test]
fn modified_applied_migration_is_rejected() {
    let path = TempDbPath::new("checksum");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    migrate(&mut connection, CORE_MIGRATIONS, |_| Ok(())).unwrap();
    connection
        .execute(
            "UPDATE schema_migrations SET checksum='tampered' WHERE version=1",
            [],
        )
        .unwrap();
    assert!(matches!(
        migrate(&mut connection, CORE_MIGRATIONS, |_| Ok(())),
        Err(DbError::ChecksumMismatch { version: 1 })
    ));
}

#[test]
fn future_schema_is_never_downgraded() {
    let path = TempDbPath::new("future");
    let mut connection = open_connection(path.path(), KEY).unwrap();
    migrate(&mut connection, CORE_MIGRATIONS, |_| Ok(())).unwrap();
    connection
        .execute(
            "INSERT INTO schema_migrations VALUES (99,'future','future-checksum','2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
    assert!(matches!(
        migrate(&mut connection, CORE_MIGRATIONS, |_| Ok(())),
        Err(DbError::FutureVersion {
            found: 99,
            supported: 3
        })
    ));
}

fn insert_teacher(connection: &Connection, id: &str) {
    connection
        .execute(
            "INSERT INTO teachers
               (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at)
             VALUES (?1,?1,NULL,NULL,NULL,'active',NULL,?2,?2,NULL)",
            params![id, T0],
        )
        .unwrap();
}

fn scalar(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn foreign_key_violations(connection: &Connection) -> i64 {
    scalar(connection, "SELECT count(*) FROM pragma_foreign_key_check")
}
