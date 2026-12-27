use std::fmt::{Display, Formatter};

pub type DbResult<T> = Result<T, DbError>;

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    Locked,
    Closed,
    Backup(String),
    InvalidInput(String),
    Conflict(String),
    ScopeDenied(String),
    NotFound(String),
    InvalidMigration(String),
    ChecksumMismatch { version: u32 },
    FutureVersion { found: u32, supported: u32 },
    VersionMismatch(String),
    Integrity(String),
}

impl Display for DbError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "数据库操作失败: {error}"),
            Self::Io(error) => write!(f, "数据库文件操作失败: {error}"),
            Self::Locked => write!(f, "数据库连接正被占用；禁止嵌套读写事务"),
            Self::Closed => write!(f, "数据库连接已关闭，正在等待恢复提交"),
            Self::Backup(message) => write!(f, "迁移前备份失败: {message}"),
            Self::InvalidInput(message) => write!(f, "输入不合法: {message}"),
            Self::Conflict(message) => write!(f, "数据冲突: {message}"),
            Self::ScopeDenied(message) => write!(f, "无权访问该学生或班级: {message}"),
            Self::NotFound(message) => write!(f, "记录不存在或已不可写: {message}"),
            Self::InvalidMigration(message) => write!(f, "迁移定义不合法: {message}"),
            Self::ChecksumMismatch { version } => {
                write!(f, "迁移 V{version:03} 的 checksum 与已应用记录不符")
            }
            Self::FutureVersion { found, supported } => {
                write!(
                    f,
                    "数据库版本 V{found:03} 高于当前支持的 V{supported:03}，请升级应用"
                )
            }
            Self::VersionMismatch(message) => write!(f, "数据库版本标记不一致: {message}"),
            Self::Integrity(message) => write!(f, "数据库完整性检查失败: {message}"),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

impl From<std::io::Error> for DbError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}
