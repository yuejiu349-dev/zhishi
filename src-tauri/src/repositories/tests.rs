use super::{classes, history, teachers};
use crate::db::testing::TempDbPath;
use crate::db::{Db, DbError, DB_KEY_LEN};
use history::HistoryKind;
use rusqlite::params;

const KEY: &[u8; DB_KEY_LEN] = &[0x11; DB_KEY_LEN];
const T0: &str = "2026-09-01T00:00:00Z";
const T1: &str = "2026-09-02T00:00:00Z";

#[test]
fn repository_write_commits_or_rolls_back_and_soft_delete_filters_reads() {
    let path = TempDbPath::new("teacher-repo");
    let db = open(path.path());
    db.write(|tx| teachers::insert(tx, teacher("t1", Some("NO-1"), "张老师")))
        .unwrap();

    let error = db
        .write(|tx| {
            teachers::insert(tx, teacher("t2", Some("NO-2"), "李老师"))?;
            Err::<(), _>(DbError::InvalidInput("injected rollback".into()))
        })
        .unwrap_err();
    assert!(matches!(error, DbError::InvalidInput(_)));
    assert_eq!(db.read(teachers::list).unwrap().len(), 1);

    db.write(|tx| teachers::soft_delete(tx, "t1", T1)).unwrap();
    assert!(db.read(|c| teachers::get(c, "t1")).is_err());
    assert!(db.read(teachers::list).unwrap().is_empty());
    assert_eq!(
        db.read(|c| Ok(c.query_row(
            "SELECT count(*) FROM teachers WHERE id='t1' AND deleted_at IS NOT NULL",
            [],
            |row| row.get::<_, i64>(0),
        )?))
        .unwrap(),
        1
    );

    // 工号部分唯一索引排除软删行：软删后可以复用工号，但历史行仍保留。
    db.write(|tx| teachers::insert(tx, teacher("t3", Some("NO-1"), "新老师")))
        .unwrap();
    assert!(matches!(
        db.write(|tx| teachers::soft_delete(tx, "t1", T1)),
        Err(DbError::NotFound(_))
    ));
}

#[test]
fn class_soft_delete_releases_name_but_keeps_history_row() {
    let path = TempDbPath::new("class-repo");
    let db = open(path.path());
    db.write(|tx| {
        insert_year(tx, "y1")?;
        classes::insert(tx, class("c1", "初三(2)班"))
    })
    .unwrap();
    assert!(db
        .write(|tx| classes::insert(tx, class("c2", "初三(2)班")))
        .is_err());

    db.write(|tx| classes::soft_delete(tx, "c1", T1)).unwrap();
    db.write(|tx| classes::insert(tx, class("c2", "初三(2)班")))
        .unwrap();
    let visible = db.read(|c| classes::list_by_year(c, "y1")).unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, "c2");
    assert!(db.read(|c| classes::get(c, "c1")).is_err());
    assert_eq!(
        db.read(|c| Ok(c.query_row(
            "SELECT count(*) FROM classes WHERE id='c1' AND deleted_at IS NOT NULL",
            [],
            |row| row.get::<_, i64>(0),
        )?))
        .unwrap(),
        1
    );
}

#[test]
fn history_end_void_and_maintenance_window_enforce_database_boundaries() {
    let path = TempDbPath::new("history-repo");
    let db = open(path.path());
    seed_history(&db);

    assert!(db
        .write(|tx| {
            tx.execute("DELETE FROM teaching_assignments WHERE id='tas1'", [])?;
            Ok(())
        })
        .is_err());
    assert!(db
        .write(|tx| {
            tx.execute("DELETE FROM class_management_roles WHERE id='cmr1'", [])?;
            Ok(())
        })
        .is_err());

    db.write(|tx| {
        history::end(
            tx,
            HistoryKind::TeachingAssignment,
            "tas1",
            "2027-01-20",
            T1,
        )
    })
    .unwrap();
    assert!(db
        .write(|tx| {
            tx.execute(
                "UPDATE teaching_assignments SET teacher_id='t2' WHERE id='tas1'",
                [],
            )?;
            Ok(())
        })
        .is_err());
    assert!(db
        .write(|tx| history::void(tx, HistoryKind::TeachingAssignment, "tas1", "错", T1))
        .is_err());
    db.write(|tx| {
        history::void(
            tx,
            HistoryKind::TeachingAssignment,
            "tas1",
            "录错班级重新录入",
            T1,
        )
    })
    .unwrap();
    assert!(db
        .write(|tx| {
            tx.execute(
                "UPDATE teaching_assignments SET voided_at=NULL WHERE id='tas1'",
                [],
            )?;
            Ok(())
        })
        .is_err());

    assert!(db
        .write(|tx| history::open_maintenance_window(
            tx,
            HistoryKind::TeachingAssignment,
            "mw-short",
            "短",
            None,
            T0,
            "2099-01-01T00:00:00Z",
        ))
        .is_err());
    db.write(|tx| {
        history::open_maintenance_window(
            tx,
            HistoryKind::TeachingAssignment,
            "mw-tas",
            "开发测试清理错误任教数据",
            Some("t1"),
            T0,
            "2099-01-01T00:00:00Z",
        )
    })
    .unwrap();

    // 窗口只作用于指定表；即使直接 SQL 也仍由触发器拒绝。
    assert!(db
        .write(|tx| history::purge(tx, HistoryKind::ClassManagementRole, "mw-tas", "cmr1"))
        .is_err());
    assert!(db
        .write(|tx| {
            tx.execute("DELETE FROM class_management_roles WHERE id='cmr1'", [])?;
            Ok(())
        })
        .is_err());

    db.write(|tx| history::purge(tx, HistoryKind::TeachingAssignment, "mw-tas", "tas1"))
        .unwrap();
    assert_eq!(count_history(&db, "teaching_assignments", "tas1"), 0);
    assert_eq!(count_history(&db, "class_management_roles", "cmr1"), 1);
}

fn open(path: &std::path::Path) -> Db {
    Db::open_with_backup(path, KEY, |_| Ok(())).unwrap()
}

fn teacher<'a>(id: &'a str, staff_no: Option<&'a str>, name: &'a str) -> teachers::NewTeacher<'a> {
    teachers::NewTeacher {
        id,
        staff_no,
        name,
        title: None,
        primary_subject_id: None,
        note: None,
        now: T0,
    }
}

fn class<'a>(id: &'a str, name: &'a str) -> classes::NewClass<'a> {
    classes::NewClass {
        id,
        academic_year_id: "y1",
        name,
        grade: "初三",
        class_no: Some(1),
        note: None,
        now: T0,
    }
}

fn insert_year(tx: &rusqlite::Transaction<'_>, id: &str) -> DbResultAlias<()> {
    tx.execute(
        "INSERT INTO academic_years VALUES (?1,'2026-2027','2026-09-01','2027-07-10',1,?2,?2)",
        params![id, T0],
    )?;
    Ok(())
}

type DbResultAlias<T> = Result<T, DbError>;

fn seed_history(db: &Db) {
    db.write(|tx| {
        insert_year(tx, "y1")?;
        tx.execute(
            "INSERT INTO semesters VALUES ('s1','y1','第一学期',1,'2026-09-01','2027-01-20',1,?1,?1)",
            params![T0],
        )?;
        teachers::insert(tx, teacher("t1", None, "张老师"))?;
        teachers::insert(tx, teacher("t2", None, "李老师"))?;
        classes::insert(tx, class("c1", "初三(2)班"))?;
        tx.execute(
            "INSERT INTO teaching_assignments VALUES
             ('tas1','t1','c1','sub_chem','s1','regular','2026-09-01',NULL,'active',NULL,NULL,?1,?1,NULL,NULL)",
            params![T0],
        )?;
        tx.execute(
            "INSERT INTO class_management_roles VALUES
             ('cmr1','t1','c1','s1','homeroom',0,'2026-09-01',NULL,'active',NULL,NULL,?1,?1,NULL,NULL)",
            params![T0],
        )?;
        Ok(())
    })
    .unwrap();
}

fn count_history(db: &Db, table: &str, id: &str) -> i64 {
    let sql = match table {
        "teaching_assignments" => "SELECT count(*) FROM teaching_assignments WHERE id=?1",
        "class_management_roles" => "SELECT count(*) FROM class_management_roles WHERE id=?1",
        _ => panic!("测试表白名单之外的输入"),
    };
    db.read(|c| Ok(c.query_row(sql, params![id], |row| row.get::<_, i64>(0))?))
        .unwrap()
}
