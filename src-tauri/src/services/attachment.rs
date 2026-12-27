use crate::crypto::{open, random_bytes, seal, sha256_hex, Key};
use crate::keystore::KeyStore;
use crate::services::contracts::{
    AttachmentDto, AttachmentExportDto, AttachmentExportRequest, AttachmentImportRequest,
    AttachmentLinkDto, AttachmentLinkInfoDto, AttachmentLinkRequest, AttachmentLinkedRequest,
    AttachmentListDto, AttachmentUnlinkDto, AttachmentUnlinkRequest,
};
use crate::services::error::{CoreError, Result};
use crate::services::fsutil::{atomic_replace, publish_immutable, tmp_for, write_synced};
use crate::services::repository::{AttachmentRecord, NewAttachment, Repository};
use crate::services::{iso8601_now, random_id, DataPaths};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// link_type 白名单与 001 DDL 的 CHECK 枚举一致；越界在服务层先拒绝，给出可读错误。
pub const LINK_TYPES: [&str; 12] = [
    "lesson",
    "lesson_version",
    "open_lesson",
    "open_lesson_material",
    "material",
    "admin_task",
    "admin_material",
    "observation",
    "teacher_log",
    "student",
    "case_package",
    "other",
];

pub struct AttachmentService {
    repository: Arc<dyn Repository>,
    keystore: Arc<KeyStore>,
    paths: DataPaths,
}

impl AttachmentService {
    pub fn new(repository: Arc<dyn Repository>, keystore: Arc<KeyStore>, paths: DataPaths) -> Self {
        Self {
            repository,
            keystore,
            paths,
        }
    }

    pub fn import(&self, request: AttachmentImportRequest) -> Result<AttachmentDto> {
        if request.source_path.trim().is_empty() {
            return Err(CoreError::validation("请选择要导入的附件"));
        }
        let source = PathBuf::from(&request.source_path);
        if !source.is_file() {
            return Err(CoreError::validation("附件路径不是可读取的普通文件"));
        }
        let plain = std::fs::read(&source)
            .map_err(|e| CoreError::io("读取附件失败").with_detail(e.to_string()))?;
        let sha256 = sha256_hex(&plain);
        let file_name = request
            .file_name
            .or_else(|| {
                source
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| CoreError::validation("附件文件名不能为空"))?;
        if file_name.len() > 255
            || file_name.contains('/')
            || file_name.contains('\\')
            || file_name == "."
            || file_name == ".."
        {
            return Err(CoreError::validation("附件文件名不合法"));
        }
        if request.mime.as_ref().is_some_and(|mime| mime.len() > 255) {
            return Err(CoreError::validation("附件 MIME 类型过长"));
        }

        let key = self.keystore.attachment_key()?;
        let encrypted = seal(&key, &plain)?;
        let target = self.paths.attachment_path(&sha256);
        self.install_ciphertext(&target, &encrypted, &key, &sha256, plain.len() as u64)?;

        let record = NewAttachment {
            id: random_id("att"),
            sha256,
            file_name,
            mime: request.mime,
            size_bytes: plain.len() as u64,
            created_at: iso8601_now(),
        };
        let (stored, deduplicated) = self.repository.put_attachment(&record)?;
        Ok(to_dto(stored, deduplicated))
    }

    pub fn export(&self, request: AttachmentExportRequest) -> Result<AttachmentExportDto> {
        if request.target_path.trim().is_empty() {
            return Err(CoreError::validation("请选择附件导出位置"));
        }
        let record = self.repository.attachment_by_id(&request.attachment_id)?;
        let encrypted_path = self.paths.attachment_path(&record.sha256);
        let encrypted = std::fs::read(&encrypted_path)
            .map_err(|e| CoreError::io("附件密文不存在或不可读").with_detail(e.to_string()))?;
        let plain = open(&self.keystore.attachment_key()?, &encrypted)
            .map_err(|_| CoreError::corrupt("附件解密或认证失败，请从备份恢复"))?;
        verify_plain(&record.sha256, record.size_bytes, &plain)?;

        let target = PathBuf::from(request.target_path);
        let temp = tmp_for(&target, &hex::encode(random_bytes(8)));
        write_synced(&temp, &plain)?;
        if let Err(error) = atomic_replace(&temp, &target) {
            let _ = std::fs::remove_file(temp);
            return Err(error);
        }
        Ok(AttachmentExportDto {
            attachment_id: record.id,
            path: target.to_string_lossy().into_owned(),
            size_bytes: record.size_bytes,
            sha256: record.sha256,
        })
    }

    /// T7：把附件挂到业务实体上。link_type 必须在白名单内。
    pub fn link(&self, request: AttachmentLinkRequest) -> Result<AttachmentLinkDto> {
        let link_type = request.link_type.trim();
        if !LINK_TYPES.contains(&link_type) {
            return Err(CoreError::validation(format!(
                "附件关联类型不合法，允许：{}",
                LINK_TYPES.join(", ")
            )));
        }
        if request.attachment_id.trim().is_empty() || request.link_id.trim().is_empty() {
            return Err(CoreError::validation("附件与目标实体 ID 不能为空"));
        }
        let link_id = self
            .repository
            .link_attachment(request.attachment_id.trim(), link_type, request.link_id.trim())?;
        Ok(AttachmentLinkDto { link_id })
    }

    pub fn unlink(&self, request: AttachmentUnlinkRequest) -> Result<AttachmentUnlinkDto> {
        if request.link_id.trim().is_empty() {
            return Err(CoreError::validation("链接 ID 不能为空"));
        }
        let removed = self.repository.unlink_attachment(request.link_id.trim())?;
        Ok(AttachmentUnlinkDto { removed })
    }

    /// 列出挂在某业务实体上的全部附件（含去重后的真实文件信息）。
    pub fn linked(&self, request: AttachmentLinkedRequest) -> Result<Vec<AttachmentDto>> {
        let link_type = request.link_type.trim();
        if !LINK_TYPES.contains(&link_type) {
            return Err(CoreError::validation("附件关联类型不合法"));
        }
        if request.link_id.trim().is_empty() {
            return Err(CoreError::validation("目标实体 ID 不能为空"));
        }
        let records = self
            .repository
            .attachments_linked_to(link_type, request.link_id.trim())?;
        Ok(records.into_iter().map(|record| to_dto(record, false)).collect())
    }

    /// 附件库全量列表：从数据库读取，重启后仍在；每个附件带上它的全部挂载关系。
    pub fn list(&self) -> Result<Vec<AttachmentListDto>> {
        let rows = self.repository.attachment_links()?;
        let mut order: Vec<String> = Vec::new();
        let mut by_id: std::collections::HashMap<String, AttachmentListDto> = std::collections::HashMap::new();
        for row in rows {
            let entry = by_id.entry(row.attachment.id.clone()).or_insert_with(|| {
                order.push(row.attachment.id.clone());
                AttachmentListDto {
                    id: row.attachment.id.clone(),
                    sha256: row.attachment.sha256.clone(),
                    file_name: row.attachment.file_name.clone(),
                    mime: row.attachment.mime.clone(),
                    size_bytes: row.attachment.size_bytes,
                    created_at: row.attachment.created_at.clone(),
                    links: Vec::new(),
                }
            });
            if !row.link_id.is_empty() {
                entry.links.push(AttachmentLinkInfoDto {
                    link_id: row.link_id,
                    link_type: row.link_type,
                    target_id: row.target_id,
                    target_label: row.target_label,
                });
            }
        }
        Ok(order
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect())
    }

    pub(crate) fn install_ciphertext(
        &self,
        target: &Path,
        encrypted: &[u8],
        key: &Key,
        expected_sha: &str,
        expected_size: u64,
    ) -> Result<()> {
        if target.exists() {
            let existing = std::fs::read(target)
                .map_err(|e| CoreError::io("读取既有附件密文失败").with_detail(e.to_string()))?;
            let plain = open(key, &existing)
                .map_err(|_| CoreError::conflict("既有附件密文已损坏，未覆盖原文件"))?;
            verify_plain(expected_sha, expected_size, &plain)?;
            return Ok(());
        }
        let temp = tmp_for(target, &hex::encode(random_bytes(8)));
        write_synced(&temp, encrypted)?;
        publish_immutable(&temp, target)?;
        let published = std::fs::read(target)
            .map_err(|e| CoreError::io("复核附件密文失败").with_detail(e.to_string()))?;
        let plain =
            open(key, &published).map_err(|_| CoreError::corrupt("新写入附件未能通过解密复核"))?;
        verify_plain(expected_sha, expected_size, &plain)
    }
}

pub(crate) fn verify_plain(expected_sha: &str, expected_size: u64, plain: &[u8]) -> Result<()> {
    if plain.len() as u64 != expected_size || sha256_hex(plain) != expected_sha {
        return Err(CoreError::corrupt("附件明文大小或 SHA-256 与元数据不一致"));
    }
    Ok(())
}

fn to_dto(record: AttachmentRecord, deduplicated: bool) -> AttachmentDto {
    AttachmentDto {
        id: record.id,
        sha256: record.sha256,
        file_name: record.file_name,
        mime: record.mime,
        size_bytes: record.size_bytes,
        created_at: record.created_at,
        deduplicated,
    }
}
