//! 知师 ZHISHI 核心业务库：无 Tauri 依赖，全部业务逻辑在此实现并可独立测试。
pub mod ai;
pub mod base;
pub mod files;
pub mod library;
pub mod schedule;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: i64 = 1;
const SCHEMA_SQL: &str = include_str!("schema.sql");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreError {
    pub code: String,
    pub message: String,
}

impl CoreError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_string(), message: message.into() }
    }
    pub fn validation(msg: impl Into<String>) -> Self { Self::new("E_VALIDATION", msg) }
    pub fn not_found(msg: impl Into<String>) -> Self { Self::new("E_NOT_FOUND", msg) }
    pub fn referenced(msg: impl Into<String>) -> Self { Self::new("E_REFERENCED", msg) }
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}
impl std::error::Error for CoreError {}

impl From<rusqlite::Error> for CoreError {
    fn from(e: rusqlite::Error) -> Self { Self::new("E_DB", e.to_string()) }
}
impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self { Self::new("E_IO", e.to_string()) }
}
impl From<serde_json::Error> for CoreError {
    fn from(e: serde_json::Error) -> Self { Self::new("E_VALIDATION", e.to_string()) }
}
impl From<zip::result::ZipError> for CoreError {
    fn from(e: zip::result::ZipError) -> Self { Self::new("E_IO", e.to_string()) }
}

pub type Result<T> = std::result::Result<T, CoreError>;

pub fn now_ts() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if s.len() % 2 != 0 {
        return Err(CoreError::validation("十六进制长度不对"));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| CoreError::validation("十六进制内容不对")))
        .collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex_encode(&h.finalize())
}

pub fn new_id(prefix: &str) -> String {
    let mut buf = [0u8; 10];
    use rand_core::RngCore;
    rand_core::OsRng.fill_bytes(&mut buf);
    format!("{prefix}_{}", hex_encode(&buf))
}

pub(crate) fn db_key_hex(passphrase: &str) -> String {
    // SQLCipher 原始密钥：由口令 SHA-256 派生（全新工程的简化密钥层；设备口令即数据库口令）
    sha256_hex(passphrase.as_bytes())
}

fn open_encrypted(path: &Path, passphrase: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    let key = db_key_hex(passphrase);
    conn.execute_batch(&format!("PRAGMA key = \"x'{key}'\"; PRAGMA foreign_keys = ON;"))?;
    // 触发一次读，密钥不对立刻失败
    let v: Option<i64> = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
        .optional()
        .map_err(|_| CoreError::new("E_CRYPTO", "数据库密钥不正确或文件已损坏"))?;
    let _ = v;
    Ok(conn)
}

fn run_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
           version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL
         );",
    )?;
    let applied: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
        [SCHEMA_VERSION],
        |r| r.get(0),
    )?;
    if !applied {
        conn.execute_batch(SCHEMA_SQL)?;
        conn.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, '001_init_fresh', ?2)",
            rusqlite::params![SCHEMA_VERSION, now_ts()],
        )?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    Ok(())
}

pub struct Core {
    pub dir: PathBuf,
    pub(crate) conn: Mutex<Connection>,
    pub(crate) att_key: [u8; 32],
    pub(crate) passphrase: String,
}

impl Core {
    pub fn db_path(dir: &Path) -> PathBuf {
        dir.join("data.db")
    }
    pub fn attachments_dir(&self) -> PathBuf {
        self.dir.join("attachments")
    }

    /// 打开（或创建）数据目录。passphrase 是本机数据库口令。
    pub fn open(dir: &Path, passphrase: &str) -> Result<Self> {
        if passphrase.trim().is_empty() {
            return Err(CoreError::validation("数据库口令不能为空"));
        }
        std::fs::create_dir_all(dir)?;
        std::fs::create_dir_all(dir.join("attachments"))?;
        let conn = open_encrypted(&Self::db_path(dir), passphrase)?;
        run_migrations(&conn)?;
        // 附件密钥：首次生成后存入 app_meta（库本身已加密）
        let existing: Option<String> = conn
            .query_row("SELECT value FROM app_meta WHERE key = 'att_key'", [], |r| r.get(0))
            .optional()?;
        let att_key: [u8; 32] = match existing {
            Some(hex) => {
                let v = hex_decode(&hex)?;
                let mut k = [0u8; 32];
                if v.len() != 32 {
                    return Err(CoreError::new("E_CRYPTO", "附件密钥长度异常"));
                }
                k.copy_from_slice(&v);
                k
            }
            None => {
                let mut k = [0u8; 32];
                use rand_core::RngCore;
                rand_core::OsRng.fill_bytes(&mut k);
                conn.execute(
                    "INSERT INTO app_meta (key, value) VALUES ('att_key', ?1)",
                    [hex_encode(&k)],
                )?;
                k
            }
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            conn: Mutex::new(conn),
            att_key,
            passphrase: passphrase.to_string(),
        })
    }

    pub fn schema_version(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let v: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?;
        Ok(v)
    }

    pub(crate) fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let v = conn
            .query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        Ok(v)
    }
}
