//! 一次性只读排查脚本：打印教师、学期、班级、管理/任教关系、课程安排的真实记录。
//! 用法：cargo run --example db_inspect -- <数据目录>
use rusqlite::{Connection, OpenFlags};
use zhishi_lib::crypto::hkdf;
use zhishi_lib::keystore::KeyStore;

fn dump(connection: &Connection, title: &str, sql: &str) {
    println!("\n== {title} ==");
    println!("SQL: {sql}");
    let mut statement = match connection.prepare(sql) {
        Ok(value) => value,
        Err(error) => {
            println!("  查询失败: {error}");
            return;
        }
    };
    let names: Vec<String> = statement.column_names().iter().map(|name| name.to_string()).collect();
    let mut rows = match statement.query([]) {
        Ok(value) => value,
        Err(error) => {
            println!("  执行失败: {error}");
            return;
        }
    };
    let mut count = 0usize;
    while let Ok(Some(row)) = rows.next() {
        count += 1;
        let cells: Vec<String> = (0..names.len())
            .map(|index| match row.get_ref(index) {
                Ok(rusqlite::types::ValueRef::Null) => "NULL".to_string(),
                Ok(rusqlite::types::ValueRef::Integer(value)) => value.to_string(),
                Ok(rusqlite::types::ValueRef::Real(value)) => value.to_string(),
                Ok(rusqlite::types::ValueRef::Text(value)) => String::from_utf8_lossy(value).to_string(),
                Ok(rusqlite::types::ValueRef::Blob(value)) => format!("<blob {} 字节>", value.len()),
                Err(error) => format!("<{error}>"),
            })
            .collect();
        println!("  {:?}", names.iter().zip(cells.iter()).map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>());
    }
    println!("  共 {count} 行");
}

fn main() {
    let data = std::env::args().nth(1).expect("需要数据目录参数");
    let keys = KeyStore::new(std::path::Path::new(&data).join("keys"));
    let key = hkdf(&keys.load_or_create_master().expect("读取主密钥"), b"zhishi-device-v1", b"zhishi/db/v1");
    let hex_key: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let connection = Connection::open_with_flags(
        std::path::Path::new(&data).join("data").join("zhishi.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .expect("打开数据库");
    connection.pragma_update(None, "key", format!("x'{hex_key}'")).expect("设置密钥");
    connection.pragma_update(None, "busy_timeout", 5_000).expect("busy_timeout");

    println!("sqlite_master 中的表：");
    let tables: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .expect("读表清单")
        .query_map([], |row| row.get(0))
        .expect("映射表清单")
        .filter_map(Result::ok)
        .collect();
    println!("  {tables:?}");

    dump(&connection, "app_meta", "SELECT * FROM app_meta");
    dump(&connection, "teachers", "SELECT * FROM teachers");
    dump(&connection, "academic_years", "SELECT * FROM academic_years");
    dump(&connection, "semesters", "SELECT * FROM semesters");
    dump(&connection, "classes", "SELECT * FROM classes");
    dump(&connection, "class_management_roles", "SELECT * FROM class_management_roles");
    dump(&connection, "teaching_assignments", "SELECT * FROM teaching_assignments");
    dump(&connection, "subjects", "SELECT * FROM subjects");
    dump(
        &connection,
        "schedule_occurrences",
        "SELECT id,class_id,occurrence_date,slot,is_recurring,weekday,status,created_at,updated_at,deleted_at FROM schedule_occurrences ORDER BY created_at,occurrence_date",
    );
}
