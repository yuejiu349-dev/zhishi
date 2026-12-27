use super::error::{DbError, DbResult};
use super::migrations::{self, CORE_MIGRATIONS};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

pub const DB_KEY_LEN: usize = 32;

/// 等待连接锁的上限；与 SQLite 自身的 `busy_timeout` 保持一致。
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// 唯一数据库入口。写事务只能由 `write` 创建，Repository 只接收事务引用。
pub struct Db {
    connection: Mutex<Option<Connection>>,
    path: PathBuf,
    key: [u8; DB_KEY_LEN],
}

impl Db {
    /// 打开并迁移数据库。存在待升级版本时，`before_upgrade` 必须先完成本机备份；
    /// 回调返回错误会阻止迁移。全新建库不调用该回调。
    pub fn open_with_backup<P, F>(
        path: P,
        key: &[u8; DB_KEY_LEN],
        before_upgrade: F,
    ) -> DbResult<Self>
    where
        P: AsRef<Path>,
        F: FnMut(u32) -> DbResult<()>,
    {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut connection = open_connection(&path, key)?;
        migrations::migrate(&mut connection, CORE_MIGRATIONS, before_upgrade)?;
        validate_database(&connection)?;
        Ok(Self {
            connection: Mutex::new(Some(connection)),
            path,
            key: *key,
        })
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> DbResult<T>) -> DbResult<T> {
        let connection = self.lock()?;
        let connection = connection.as_ref().ok_or(DbError::Closed)?;
        f(connection)
    }

    /// T10：当前库文件路径（健康巡检用独立连接，不占用主连接锁）。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 唯一写事务边界。闭包成功才提交，任何错误都会随 Transaction drop 回滚。
    pub fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> DbResult<T>) -> DbResult<T> {
        let mut connection = self.lock()?;
        let connection = connection.as_mut().ok_or(DbError::Closed)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&transaction)?;
        transaction.commit()?;
        Ok(value)
    }

    pub(crate) fn key(&self) -> [u8; DB_KEY_LEN] {
        self.key
    }

    pub fn close_for_restore(&self) -> DbResult<()> {
        let mut connection = self.lock()?;
        connection.take();
        Ok(())
    }

    pub fn reopen_after_restore(&self) -> DbResult<()> {
        let mut slot = self.lock()?;
        if slot.is_some() {
            return Ok(());
        }
        let connection = open_connection(&self.path, &self.key)?;
        validate_database(&connection)?;
        *slot = Some(connection);
        Ok(())
    }

    /// 取连接锁。前端会并发发起多条命令，短暂的锁竞争应当排队等待而不是报 `E_DB_BUSY`；
    /// 超过 `LOCK_WAIT` 仍拿不到，才视为嵌套读写事务或连接被长期占用。
    fn lock(&self) -> DbResult<MutexGuard<'_, Option<Connection>>> {
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match self.connection.try_lock() {
                Ok(guard) => return Ok(guard),
                Err(TryLockError::Poisoned(_)) => {
                    return Err(DbError::Integrity("数据库连接锁已中毒".into()))
                }
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(LOCK_POLL_INTERVAL);
                }
                Err(TryLockError::WouldBlock) => return Err(DbError::Locked),
            }
        }
    }
}

pub(crate) fn open_connection(path: &Path, key: &[u8; DB_KEY_LEN]) -> DbResult<Connection> {
    let connection = Connection::open(path)?;

    // SQLCipher 要求 key 是打开已有库后的第一条配置。raw key 避免把口令 KDF 混入 DBK 层。
    connection.pragma_update(None, "key", raw_key_sql(key))?;
    let cipher_version: String =
        connection.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
    if cipher_version.trim().is_empty() {
        return Err(DbError::Integrity(
            "当前 rusqlite 构建未提供 SQLCipher".into(),
        ));
    }

    // 只有真正读取 sqlite_master 才能验证已有库的密钥是否正确。
    connection.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "busy_timeout", 5_000)?;
    let journal_mode: String =
        connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(DbError::Integrity(format!(
            "无法启用 WAL，实际模式为 {journal_mode}"
        )));
    }
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(connection)
}

pub fn snapshot_database_file(
    source: &Path,
    source_key: &[u8; DB_KEY_LEN],
    target: &Path,
    new_key: Option<&[u8; DB_KEY_LEN]>,
) -> DbResult<()> {
    let connection = open_connection(source, source_key)?;
    export_database(&connection, target, new_key.unwrap_or(source_key))
}

/// SQLCipher 官方导出会读取 WAL 中的一致性快照，不能用普通文件复制替代。
pub fn export_database(
    connection: &Connection,
    target: &Path,
    target_key: &[u8; DB_KEY_LEN],
) -> DbResult<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    for suffix in ["", "-wal", "-shm"] {
        let path = format!("{}{suffix}", target.display());
        let _ = std::fs::remove_file(path);
    }
    let path = target.to_string_lossy().replace('\'', "''");
    connection.execute(
        &format!(
            "ATTACH DATABASE '{path}' AS exportdb KEY \"{}\"",
            raw_key_sql(target_key)
        ),
        [],
    )?;
    let export_result = (|| -> DbResult<()> {
        let version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let mut statement = connection.prepare("SELECT sqlcipher_export('exportdb')")?;
        let mut rows = statement.query([])?;
        while rows.next()?.is_some() {}
        drop(rows);
        drop(statement);
        // sqlcipher_export 复制表与数据，但不会复制 user_version；版本必须显式保留。
        connection.pragma_update(Some("exportdb"), "user_version", version)?;
        Ok(())
    })();
    let detach_result = connection.execute_batch("DETACH DATABASE exportdb");
    export_result?;
    detach_result?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(target)?
        .sync_all()?;
    Ok(())
}

fn raw_key_sql(key: &[u8; DB_KEY_LEN]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(3 + DB_KEY_LEN * 2);
    encoded.push_str("x'");
    for byte in key {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded.push('\'');
    encoded
}

pub fn schema_version(connection: &Connection) -> DbResult<u32> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

pub fn validate_database(connection: &Connection) -> DbResult<()> {
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok" {
        return Err(DbError::Integrity(integrity));
    }
    let violations: i64 =
        connection.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })?;
    if violations != 0 {
        return Err(DbError::Integrity(format!(
            "foreign_key_check 存在 {violations} 条违规"
        )));
    }
    let orphans: i64 =
        connection.query_row("SELECT count(*) FROM v_scope_orphans", [], |row| row.get(0))?;
    if orphans != 0 {
        return Err(DbError::Integrity(format!(
            "v_scope_orphans 存在 {orphans} 条孤儿记录"
        )));
    }
    Ok(())
}
