use crate::crypto::Key;
use crate::services::contracts::{BackupDto, BackupKind};
use crate::services::error::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRecord {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
    pub mime: Option<String>,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAttachment {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
    pub mime: Option<String>,
    pub size_bytes: u64,
    pub created_at: String,
}

/// 附件库列表用：一条挂载关系 + 所属附件 + 被挂载对象的名称。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentLinkRow {
    pub attachment: AttachmentRecord,
    pub link_id: String,
    pub link_type: String,
    pub target_id: String,
    pub target_label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseCounts {
    pub teachers: u64,
    pub classes: u64,
    pub students: u64,
    pub lessons: u64,
    pub attachments: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseInspection {
    pub schema_version: u32,
    pub integrity: String,
    pub foreign_key_violations: usize,
    pub scope_orphans: usize,
    pub counts: DatabaseCounts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBackupRecord {
    pub id: String,
    pub kind: BackupKind,
    pub target_kind: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub schema_version: u32,
    pub encryption: String,
    pub includes_media: bool,
    pub consistency: String,
    pub verified_at: String,
    pub created_at: String,
    pub note: Option<String>,
}

/// 数据访问唯一入口。实现属于 repo/infra 层；service 与 command 中不得出现 SQL。
/// 所有方法在调用方持有备份/恢复互斥锁时执行，恢复期间实现必须阻止新写入。
pub trait Repository: Send + Sync {
    fn attachment_by_id(&self, id: &str) -> Result<AttachmentRecord>;
    fn put_attachment(&self, attachment: &NewAttachment) -> Result<(AttachmentRecord, bool)>;
    fn attachments_for_backup(&self) -> Result<Vec<AttachmentRecord>>;

    /// T7：附件链接（引用计数的数据基础）。link_type 受 001 DDL CHECK 约束。
    fn link_attachment(
        &self,
        attachment_id: &str,
        link_type: &str,
        link_id: &str,
    ) -> Result<String>;
    fn unlink_attachment(&self, link_id: &str) -> Result<usize>;
    fn attachments_linked_to(&self, link_type: &str, link_id: &str) -> Result<Vec<AttachmentRecord>>;
    /// 附件库全量：每条挂载关系一行，没有任何挂载的附件也占一行（link_id 为空串）。
    fn attachment_links(&self) -> Result<Vec<AttachmentLinkRow>>;

    fn record_backup(&self, backup: &NewBackupRecord) -> Result<()>;
    fn list_backups(&self) -> Result<Vec<BackupDto>>;
    /// T10：对当前活动库做完整性与计数巡检（integrity_check + foreign_key_check + 孤儿视图）。
    fn inspect_live_database(&self) -> Result<DatabaseInspection>;

    /// None = VACUUM INTO 保留本机密钥；Some = sqlcipher_export 到指定 raw key。
    fn snapshot_database(&self, target: &Path, new_key: Option<&Key>) -> Result<()>;
    fn inspect_database(&self, path: &Path, key: &Key) -> Result<DatabaseInspection>;
    fn rekey_database(&self, path: &Path, current_key: &Key, new_key: &Key) -> Result<()>;

    /// 仅恢复提交阶段调用。关闭期间不得接受其他业务读写。
    fn close_for_restore(&self) -> Result<()>;
    fn reopen_after_restore(&self) -> Result<()>;
}
