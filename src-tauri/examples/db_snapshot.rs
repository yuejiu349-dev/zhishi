//! 迁移前一致性快照：复用工程内的 snapshot_database_file（sqlcipher_export，读 WAL 一致性视图）。
//! 用法：cargo run --example db_snapshot -- <数据目录> <目标 .db 路径>
//! 只读打开源库；目标沿用本机密钥，可直接用 data/zhishi.db 替换回去恢复。
use rusqlite::{Connection, OpenFlags};
use zhishi_lib::crypto::hkdf;
use zhishi_lib::db::snapshot_database_file;
use zhishi_lib::keystore::KeyStore;

fn main() {
    let mut args = std::env::args().skip(1);
    let data = args.next().expect("需要数据目录参数");
    let target = args.next().expect("需要目标文件路径参数");
    if std::path::Path::new(&target).exists() {
        panic!("目标文件已存在，拒绝覆盖：{target}");
    }
    let root = std::path::Path::new(&data);
    let source = root.join("data").join("zhishi.db");
    let keys = KeyStore::new(root.join("keys"));
    let key = hkdf(&keys.load_or_create_master().expect("读取主密钥"), b"zhishi-device-v1", b"zhishi/db/v1");

    snapshot_database_file(&source, &key, std::path::Path::new(&target), None).expect("生成快照");

    let hex_key: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let verify = Connection::open_with_flags(
        &target,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .expect("打开备份");
    verify.pragma_update(None, "key", format!("x'{hex_key}'")).expect("备份设 key");
    let integrity: String = verify.query_row("PRAGMA integrity_check", [], |row| row.get(0)).expect("integrity");
    let version: String = verify
        .query_row("SELECT value FROM app_meta WHERE key='schema_version'", [], |row| row.get(0))
        .unwrap_or_else(|_| "?".into());
    let count = |sql: &str| -> i64 { verify.query_row(sql, [], |row| row.get(0)).expect("计数") };
    println!("备份 integrity_check = {integrity}");
    println!("备份 schema_version = {version}");
    println!(
        "备份计数：teachers={} classes={} students={} textbooks={} lessons={} schedule={} attachments={}",
        count("SELECT count(*) FROM teachers WHERE deleted_at IS NULL"),
        count("SELECT count(*) FROM classes WHERE deleted_at IS NULL"),
        count("SELECT count(*) FROM students WHERE deleted_at IS NULL"),
        count("SELECT count(*) FROM textbooks"),
        count("SELECT count(*) FROM lessons WHERE deleted_at IS NULL"),
        count("SELECT count(*) FROM schedule_occurrences WHERE deleted_at IS NULL"),
        count("SELECT count(*) FROM attachments WHERE deleted_at IS NULL"),
    );
    println!("备份完成：{target}");
}
