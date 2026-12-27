mod package;

#[cfg(test)]
mod tests;

use crate::crypto::{
    hkdf, random_bytes, random_key, seal, seal_with_aad, sha256_file, sha256_hex, Argon2Params,
    Key, SALT_LEN,
};
use crate::keystore::KeyStore;
use crate::services::attachment::verify_plain;
use crate::services::contracts::*;
use crate::services::error::{CoreError, Result};
use crate::services::fsutil::{atomic_replace, publish_immutable, tmp_for, write_synced};
use crate::services::repository::{
    DatabaseCounts, DatabaseInspection, NewBackupRecord, Repository,
};
use crate::services::{iso8601_after, iso8601_now, random_id, DataPaths};
use package::{
    AttachmentEntry, BackupCounts, DbEntry, Encryption, KdfInfo, Manifest, MissingAttachment,
    WrapInfo,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PLAN_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_FAILED_PASSPHRASES: u8 = 5;

#[derive(Clone)]
struct RestorePlan {
    path: PathBuf,
    package_sha256: String,
    created: Instant,
    failures: u8,
}

struct StagingGuard(PathBuf);

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestoreFault {
    AfterRekey,
    BeforeDatabaseCommit,
}

pub struct BackupService {
    repository: Arc<dyn Repository>,
    keystore: Arc<KeyStore>,
    paths: DataPaths,
    current_schema_version: u32,
    app_version: String,
    operation: Mutex<()>,
    plans: Mutex<HashMap<String, RestorePlan>>,
}

impl BackupService {
    pub fn new(
        repository: Arc<dyn Repository>,
        keystore: Arc<KeyStore>,
        paths: DataPaths,
        current_schema_version: u32,
        app_version: impl Into<String>,
    ) -> Self {
        Self {
            repository,
            keystore,
            paths,
            current_schema_version,
            app_version: app_version.into(),
            operation: Mutex::new(()),
            plans: Mutex::new(HashMap::new()),
        }
    }

    pub fn create(&self, request: BackupCreateRequest) -> Result<BackupCreateDto> {
        let _guard = self
            .operation
            .lock()
            .map_err(|_| CoreError::internal("备份锁已失效"))?;
        self.create_locked(request)
    }

    fn create_locked(&self, request: BackupCreateRequest) -> Result<BackupCreateDto> {
        let (encryption, password) = encryption_for_request(&request)?;
        if matches!(encryption, Encryption::Passphrase) {
            validate_passphrase(password.as_deref().expect("checked above"))?;
        }
        let master = self.keystore.load_or_create_master()?;
        let local_db_key = hkdf(&master, b"zhishi-device-v1", b"zhishi/db/v1");
        let local_attachment_key = hkdf(&master, b"zhishi-device-v1", b"zhishi/att/v1");
        let source = self
            .repository
            .inspect_database(&self.paths.database, &local_db_key)?;
        ensure_healthy(&source)?;

        let backup_id = random_id("backup");
        let staging = self.paths.staging.join(&backup_id);
        let _staging_guard = StagingGuard(staging.clone());
        std::fs::create_dir_all(&staging)
            .map_err(|e| CoreError::io("创建备份暂存目录失败").with_detail(e.to_string()))?;
        let staged_db = staging.join("data.db.enc");
        let (database_key, attachment_key, kdf, wrap, hmac_key) = match encryption {
            Encryption::MachineKey => {
                self.repository.snapshot_database(&staged_db, None)?;
                (local_db_key, local_attachment_key, None, None, master)
            }
            Encryption::Passphrase => {
                let dek = random_key();
                let salt = random_bytes(SALT_LEN);
                let params = Argon2Params::default();
                let kek = crate::crypto::argon2id(
                    password.as_deref().expect("checked").as_bytes(),
                    &salt,
                    params,
                )?;
                let wrapped = seal_with_aad(&kek, &dek, package::WRAP_AAD)?;
                self.repository.snapshot_database(&staged_db, Some(&dek))?;
                (
                    dek,
                    hkdf(&dek, &salt, b"zhishi/att/v1"),
                    Some(KdfInfo {
                        alg: "argon2id".into(),
                        version: 19,
                        m_cost: params.m_cost,
                        t_cost: params.t_cost,
                        p_cost: params.p_cost,
                        salt: hex::encode(&salt),
                    }),
                    Some(WrapInfo {
                        alg: "aes-256-gcm".into(),
                        ciphertext: hex::encode(wrapped),
                    }),
                    kek,
                )
            }
        };
        let exported = self
            .repository
            .inspect_database(&staged_db, &database_key)?;
        ensure_healthy(&exported)?;
        if exported.counts != source.counts || exported.schema_version != source.schema_version {
            return Err(CoreError::corrupt("导出数据库的计数或 schema 与源库不一致"));
        }

        let mut entries = Vec::new();
        let mut files = Vec::new();
        let mut missing = Vec::new();
        for record in self.repository.attachments_for_backup()? {
            validate_attachment_record(&record)?;
            let source_path = self.paths.attachment_path(&record.sha256);
            let encrypted = match std::fs::read(&source_path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    missing.push(MissingAttachment {
                        id: record.id,
                        sha256: record.sha256,
                        file_name: record.file_name,
                    });
                    continue;
                }
                Err(error) => {
                    return Err(
                        CoreError::io("读取附件以创建备份失败").with_detail(error.to_string())
                    );
                }
            };
            let plain = crate::crypto::open(&local_attachment_key, &encrypted)
                .map_err(|_| CoreError::corrupt(format!("附件 {} 无法通过解密校验", record.id)))?;
            verify_plain(&record.sha256, record.size_bytes, &plain)?;
            let packaged = match encryption {
                Encryption::MachineKey => encrypted,
                Encryption::Passphrase => seal(&attachment_key, &plain)?,
            };
            let relative = format!("payload/attachments/{}.zsa", record.sha256);
            let staged_attachment = staging
                .join("attachments")
                .join(format!("{}.zsa", record.sha256));
            write_synced(&staged_attachment, &packaged)?;
            entries.push(AttachmentEntry {
                id: record.id,
                path: relative.clone(),
                plain_sha256: record.sha256,
                plain_size: record.size_bytes,
                cipher_sha256: sha256_hex(&packaged),
                cipher_size: packaged.len() as u64,
            });
            files.push((relative, staged_attachment));
        }
        let consistency = if missing.is_empty() {
            "consistent"
        } else {
            "best-effort"
        }
        .to_owned();
        let created_at = iso8601_now();
        let manifest = Manifest {
            format: package::FORMAT.into(),
            format_version: package::FORMAT_VERSION,
            backup_id: backup_id.clone(),
            kind: request.kind,
            schema_version: source.schema_version,
            app_version: self.app_version.clone(),
            created_at: created_at.clone(),
            encryption,
            kdf,
            wrap,
            db: DbEntry {
                file: "payload/data.db.enc".into(),
                sha256: sha256_file(&staged_db)?,
                size: std::fs::metadata(&staged_db)
                    .map_err(|e| CoreError::io("读取导出库大小失败").with_detail(e.to_string()))?
                    .len(),
                integrity_check: exported.integrity.clone(),
            },
            attachments: entries,
            counts: to_package_counts(&source.counts),
            consistency: consistency.clone(),
            missing,
            excluded: vec![
                "device_master_key(MK)".into(),
                "dpapi_blobs".into(),
                "ai_api_keys".into(),
                "local_auto_backup_copies".into(),
            ],
            checksum_alg: "sha256".into(),
        };

        let target_dir = request
            .target_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.backups.join(kind_name(request.kind)));
        if target_dir.as_os_str().is_empty() {
            return Err(CoreError::validation("备份目标目录不能为空"));
        }
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| CoreError::io("创建备份目标目录失败").with_detail(e.to_string()))?;
        let final_path = target_dir.join(format!(
            "zhishi-{}-{}.zsbak",
            kind_name(request.kind),
            backup_id.trim_start_matches("backup-")
        ));
        let temporary = tmp_for(&final_path, &hex::encode(random_bytes(8)));
        let write_result = (|| {
            package::write_archive(&temporary, &manifest, &hmac_key, &staged_db, &files)?;
            let raw = package::read_manifest(&temporary)?;
            let unlocked = package::unlock(raw, password.as_deref(), &master)?;
            package::verify_payload_hashes(&temporary, &unlocked)?;
            atomic_replace(&temporary, &final_path)
        })();
        if let Err(error) = write_result {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }

        let sha256 = sha256_file(&final_path)?;
        let size_bytes = std::fs::metadata(&final_path)
            .map_err(|e| CoreError::io("读取备份包大小失败").with_detail(e.to_string()))?
            .len();
        self.repository.record_backup(&NewBackupRecord {
            id: backup_id.clone(),
            kind: request.kind,
            target_kind: target_kind(&target_dir).into(),
            path: final_path.to_string_lossy().into_owned(),
            size_bytes,
            sha256,
            schema_version: source.schema_version,
            encryption: match encryption {
                Encryption::MachineKey => "machine_key".into(),
                Encryption::Passphrase => "passphrase".into(),
            },
            includes_media: true,
            consistency,
            verified_at: created_at.clone(),
            created_at,
            note: None,
        })?;
        Ok(BackupCreateDto {
            backup_id,
            path: final_path.to_string_lossy().into_owned(),
            verified: true,
        })
    }

    pub fn list(&self) -> Result<Vec<BackupDto>> {
        self.repository.list_backups()
    }

    /// T10：完整性与计数巡检（integrity_check 命令的数据源）。
    pub fn inspect_live(&self) -> Result<DatabaseInspection> {
        self.repository.inspect_live_database()
    }

    /// T10：数据安全页红条数据源。同一磁盘判定：备份目标与数据库同盘根。
    pub fn health(&self) -> Result<BackupHealthDto> {
        let backups = self.repository.list_backups()?;
        let mut last_local_at: Option<String> = None;
        let mut last_external_at: Option<String> = None;
        for backup in &backups {
            match backup.kind {
                BackupKind::Auto | BackupKind::Manual | BackupKind::PreRestore => {
                    if last_local_at
                        .as_ref()
                        .is_none_or(|old| backup.created_at.as_str() > old.as_str())
                    {
                        last_local_at = Some(backup.created_at.clone());
                    }
                }
                BackupKind::External => {
                    if last_external_at
                        .as_ref()
                        .is_none_or(|old| backup.created_at.as_str() > old.as_str())
                    {
                        last_external_at = Some(backup.created_at.clone());
                    }
                }
            }
        }
        let database_disk: Option<char> = self
            .paths
            .database
            .to_string_lossy()
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase());
        let same_disk_warning = last_external_at.is_some()
            && database_disk.is_some()
            && backups.iter().any(|backup| {
                backup.kind == BackupKind::External
                    && backup
                        .path
                        .chars()
                        .next()
                        .map(|c| c.to_ascii_uppercase())
                        == database_disk
            });
        let stale_days = last_local_at.as_deref().and_then(|last| {
            let last_date = last.get(0..10)?.to_owned();
            let today = iso8601_now();
            let today_date = today.get(0..10)?.to_owned();
            days_between(&today_date, &last_date)
        });
        Ok(BackupHealthDto {
            last_local_at,
            last_external_at,
            same_disk_warning,
            stale_days,
            total_backups: backups.len(),
        })
    }

    pub fn restore_plan(&self, request: RestorePlanRequest) -> Result<RestorePlanDto> {
        let path = canonical_package_path(&request.backup_path)?;
        let raw = package::read_manifest(&path)?;
        if raw.manifest.schema_version > self.current_schema_version {
            return Err(CoreError::version_gate(format!(
                "备份 schema {} 高于当前支持的 {}，请先升级软件",
                raw.manifest.schema_version, self.current_schema_version
            )));
        }
        let token = hex::encode(random_bytes(32));
        let warnings = missing_warnings(&raw.manifest);
        let plan = RestorePlan {
            package_sha256: package::archive_sha256(&path)?,
            path,
            created: Instant::now(),
            failures: 0,
        };
        let mut plans = self
            .plans
            .lock()
            .map_err(|_| CoreError::internal("恢复计划锁已失效"))?;
        plans.retain(|_, plan| plan.created.elapsed() <= PLAN_TTL);
        plans.insert(token.clone(), plan);
        Ok(RestorePlanDto {
            plan_token: token,
            compatible: true,
            need_pre_backup: self.paths.database.is_file(),
            backup_schema_version: raw.manifest.schema_version,
            current_schema_version: self.current_schema_version,
            attachment_count: raw.manifest.attachments.len(),
            warnings,
            expires_at: iso8601_after(PLAN_TTL.as_secs()),
        })
    }

    pub fn restore(&self, request: RestoreRunRequest) -> Result<RestoreDto> {
        self.restore_internal(request, None)
    }

    #[cfg(test)]
    pub(crate) fn restore_with_fault(
        &self,
        request: RestoreRunRequest,
        fault: RestoreFault,
    ) -> Result<RestoreDto> {
        self.restore_internal(request, Some(fault))
    }

    fn restore_internal(
        &self,
        request: RestoreRunRequest,
        fault: Option<RestoreFault>,
    ) -> Result<RestoreDto> {
        let _guard = self
            .operation
            .lock()
            .map_err(|_| CoreError::internal("恢复锁已失效"))?;
        if !self.paths.database.is_file() {
            return Err(CoreError::conflict("本地数据中心尚未初始化，不能执行恢复"));
        }
        let path = canonical_package_path(&request.backup_path)?;
        let plan = {
            let plans = self
                .plans
                .lock()
                .map_err(|_| CoreError::internal("恢复计划锁已失效"))?;
            let plan = plans
                .get(&request.plan_token)
                .ok_or_else(|| CoreError::validation("恢复计划不存在，请重新选择备份包"))?;
            if plan.created.elapsed() > PLAN_TTL {
                return Err(CoreError::validation("恢复计划已过期，请重新确认"));
            }
            if plan.failures >= MAX_FAILED_PASSPHRASES {
                return Err(CoreError::passphrase());
            }
            if plan.path != path {
                return Err(CoreError::validation("恢复计划与备份路径不匹配"));
            }
            plan.clone()
        };
        if package::archive_sha256(&path)? != plan.package_sha256 {
            return Err(CoreError::validation(
                "备份包在确认后发生变化，请重新生成恢复计划",
            ));
        }

        let raw = package::read_manifest(&path)?;
        if raw.manifest.schema_version > self.current_schema_version {
            return Err(CoreError::version_gate(
                "备份版本已变化，请升级软件后再恢复",
            ));
        }
        let master = self.keystore.load_or_create_master()?;
        let new_db_key = hkdf(&master, b"zhishi-device-v1", b"zhishi/db/v1");
        let new_attachment_key = hkdf(&master, b"zhishi-device-v1", b"zhishi/att/v1");
        let package = match package::unlock(raw, request.password.as_deref(), &master) {
            Ok(package) => package,
            Err(error) => {
                if error.code == crate::services::error::ErrorCode::Passphrase {
                    self.record_passphrase_failure(&request.plan_token)?;
                }
                return Err(error);
            }
        };
        package::verify_payload_hashes(&path, &package)?;

        let staging = self.paths.staging.join(random_id("restore"));
        let _staging_guard = StagingGuard(staging.clone());
        std::fs::create_dir_all(&staging)
            .map_err(|e| CoreError::io("创建恢复暂存目录失败").with_detail(e.to_string()))?;
        let staged_db = staging.join("zhishi.db");
        package::extract_database(&path, &package, &staged_db)?;
        let inspected = self
            .repository
            .inspect_database(&staged_db, &package.database_key)?;
        validate_against_manifest(&inspected, &package.raw.manifest)?;
        self.repository
            .rekey_database(&staged_db, &package.database_key, &new_db_key)?;
        let rekeyed = self.repository.inspect_database(&staged_db, &new_db_key)?;
        validate_against_manifest(&rekeyed, &package.raw.manifest)?;
        if package.database_key != new_db_key
            && self
                .repository
                .inspect_database(&staged_db, &package.database_key)
                .is_ok()
        {
            return Err(CoreError::corrupt("数据库换钥未生效：旧包密钥仍可打开"));
        }
        if fault == Some(RestoreFault::AfterRekey) {
            return Err(CoreError::internal("测试故障：rekey 后、附件处理前中断"));
        }

        // 先验证并解密全部附件；内容寻址发布不覆盖已有文件。此阶段数据库尚未改动。
        package::for_each_decrypted_attachment(&path, &package, |entry, plain| {
            let target = self.paths.attachment_path(&entry.plain_sha256);
            if target.exists() {
                let existing = std::fs::read(&target)
                    .map_err(|e| CoreError::io("读取既有附件失败").with_detail(e.to_string()))?;
                let existing_plain = crate::crypto::open(&new_attachment_key, &existing)
                    .map_err(|_| CoreError::conflict("既有附件密文损坏，恢复已中止且未覆盖"))?;
                return verify_plain(&entry.plain_sha256, entry.plain_size, &existing_plain);
            }
            let encrypted = seal(&new_attachment_key, plain)?;
            let temp = tmp_for(&target, &hex::encode(random_bytes(8)));
            write_synced(&temp, &encrypted)?;
            publish_immutable(&temp, &target)?;
            let published = std::fs::read(&target)
                .map_err(|e| CoreError::io("复核恢复附件失败").with_detail(e.to_string()))?;
            let published_plain = crate::crypto::open(&new_attachment_key, &published)
                .map_err(|_| CoreError::corrupt("恢复附件写入后未通过解密复核"))?;
            verify_plain(&entry.plain_sha256, entry.plain_size, &published_plain)
        })?;
        if fault == Some(RestoreFault::BeforeDatabaseCommit) {
            return Err(CoreError::internal(
                "测试故障：附件就绪后、数据库提交前中断",
            ));
        }

        let pre_restore = self.create_locked(BackupCreateRequest {
            kind: BackupKind::PreRestore,
            target_dir: Some(
                self.paths
                    .backups
                    .join("pre_restore")
                    .to_string_lossy()
                    .into_owned(),
            ),
            password: None,
        })?;
        let rollback_db = staging.join("rollback.db");
        self.repository.snapshot_database(&rollback_db, None)?;

        // 唯一提交点。此前所有失败路径都没有替换主数据库。
        self.repository.close_for_restore()?;
        if let Err(error) = atomic_replace(&staged_db, &self.paths.database) {
            let reopen = self.repository.reopen_after_restore();
            return match reopen {
                Ok(()) => Err(error),
                Err(reopen) => Err(error.with_detail(format!(
                    "数据库未替换，但连接重开失败：{}；{}",
                    reopen.message,
                    reopen.detail.unwrap_or_default()
                ))),
            };
        }
        if let Err(error) = self.repository.reopen_after_restore() {
            return Err(self.rollback_after_commit(
                &rollback_db,
                &new_db_key,
                CoreError::corrupt("恢复后无法重开数据库").with_detail(error.message),
                &pre_restore.path,
            ));
        }
        let post_check = self
            .repository
            .inspect_database(&self.paths.database, &new_db_key);
        match post_check {
            Ok(inspection)
                if validate_against_manifest(&inspection, &package.raw.manifest).is_ok() => {}
            Ok(error) => {
                return Err(self.rollback_after_commit(
                    &rollback_db,
                    &new_db_key,
                    CoreError::corrupt("恢复后数据库复检失败").with_detail(format!("{error:?}")),
                    &pre_restore.path,
                ));
            }
            Err(error) => {
                return Err(self.rollback_after_commit(
                    &rollback_db,
                    &new_db_key,
                    CoreError::corrupt("恢复后数据库复检失败").with_detail(error.message),
                    &pre_restore.path,
                ));
            }
        }

        if let Ok(mut plans) = self.plans.lock() {
            plans.remove(&request.plan_token);
        }
        let mut warnings = missing_warnings(&package.raw.manifest);
        if let Err(error) = self.keystore.clear_ai_keys() {
            warnings.push(format!(
                "数据已恢复，但旧 AI Key 清理失败，请手动重新配置：{}",
                error.message
            ));
        }
        Ok(RestoreDto {
            restored: true,
            pre_restore_backup: Some(pre_restore.path),
            ai_key_reset_required: true,
            warnings,
        })
    }

    fn rollback_after_commit(
        &self,
        rollback_db: &Path,
        new_db_key: &Key,
        original: CoreError,
        pre_restore_path: &str,
    ) -> CoreError {
        let rollback: Result<()> = (|| {
            let _ = self.repository.close_for_restore();
            atomic_replace(rollback_db, &self.paths.database)?;
            self.repository.reopen_after_restore()?;
            let inspection = self
                .repository
                .inspect_database(&self.paths.database, new_db_key)?;
            ensure_healthy(&inspection)?;
            Ok(())
        })();
        match rollback {
            Ok(()) => original.with_hint("已自动回滚到恢复前数据库；恢复前备份也已保留"),
            Err(error) => CoreError::internal("恢复复检失败，且自动回滚未成功")
                .with_detail(format!(
                    "原错误：{}；回滚错误：{}",
                    original.message, error.message
                ))
                .with_hint(format!(
                    "请勿继续写入，使用恢复前备份进行恢复：{pre_restore_path}"
                )),
        }
    }

    fn record_passphrase_failure(&self, token: &str) -> Result<()> {
        let mut plans = self
            .plans
            .lock()
            .map_err(|_| CoreError::internal("恢复计划锁已失效"))?;
        if let Some(plan) = plans.get_mut(token) {
            plan.failures = plan.failures.saturating_add(1);
        }
        Ok(())
    }

    pub fn verify(&self, request: BackupVerifyRequest) -> Result<BackupVerifyDto> {
        let _guard = self
            .operation
            .lock()
            .map_err(|_| CoreError::internal("备份校验锁已失效"))?;
        let path = canonical_package_path(&request.backup_path)?;
        let raw = package::read_manifest(&path)?;
        if raw.manifest.schema_version > self.current_schema_version {
            return Err(CoreError::version_gate(
                "备份 schema 高于当前软件，无法执行恢复演练",
            ));
        }
        let master = self.keystore.load_or_create_master()?;
        let package = package::unlock(raw, request.password.as_deref(), &master)?;
        package::verify_payload_hashes(&path, &package)?;
        let staging = self.paths.staging.join(random_id("verify"));
        let _staging_guard = StagingGuard(staging.clone());
        let database = staging.join("zhishi.db");
        package::extract_database(&path, &package, &database)?;
        let inspection = self
            .repository
            .inspect_database(&database, &package.database_key)?;
        validate_against_manifest(&inspection, &package.raw.manifest)?;
        package::for_each_decrypted_attachment(&path, &package, |entry, plain| {
            verify_plain(&entry.plain_sha256, entry.plain_size, plain)
        })?;
        Ok(BackupVerifyDto {
            verified: true,
            schema_version: inspection.schema_version,
            attachment_count: package.raw.manifest.attachments.len(),
            consistency: package.raw.manifest.consistency.clone(),
            warnings: missing_warnings(&package.raw.manifest),
        })
    }
}

fn encryption_for_request(request: &BackupCreateRequest) -> Result<(Encryption, Option<String>)> {
    match request.kind {
        BackupKind::Auto | BackupKind::PreRestore => {
            if request.password.is_some() {
                return Err(CoreError::validation("本机自动备份不需要口令"));
            }
            Ok((Encryption::MachineKey, None))
        }
        BackupKind::External => request
            .password
            .clone()
            .filter(|password| !password.is_empty())
            .map(|password| (Encryption::Passphrase, Some(password)))
            .ok_or_else(|| CoreError::validation("外部迁移备份必须设置恢复口令")),
        BackupKind::Manual => Ok(match request.password.clone() {
            Some(password) if !password.is_empty() => (Encryption::Passphrase, Some(password)),
            _ => (Encryption::MachineKey, None),
        }),
    }
}

fn validate_passphrase(password: &str) -> Result<()> {
    let characters = password.chars().count();
    let words = password.split_whitespace().count();
    if characters < 10 && words < 6 {
        return Err(CoreError::validation(
            "恢复口令至少 10 个字符，或至少 6 个单词",
        ));
    }
    if characters > 1_024 {
        return Err(CoreError::validation("恢复口令过长"));
    }
    Ok(())
}

/// ISO 日期差（today - last），仅用于陈旧度提示；解析失败返回 None 语义由调用方兜底。
fn days_between(today: &str, last: &str) -> Option<i64> {
    let parse = |value: &str| -> Option<(i64, u32, u32)> {
        if value.len() != 10 || value.as_bytes()[4] != b'-' || value.as_bytes()[7] != b'-' {
            return None;
        }
        let year: i64 = value.get(0..4)?.parse().ok()?;
        let month: u32 = value.get(5..7)?.parse().ok()?;
        let day: u32 = value.get(8..10)?.parse().ok()?;
        Some((year, month, day))
    };
    let (ty, tm, td) = parse(today)?;
    let (ly, lm, ld) = parse(last)?;
    fn to_days(year: i64, month: u32, day: u32) -> i64 {
        let y = year
            - if month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = ((month as i64) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + (day as i64) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    Some(to_days(ty, tm, td) - to_days(ly, lm, ld))
}

fn ensure_healthy(inspection: &DatabaseInspection) -> Result<()> {
    if inspection.integrity != "ok" {
        return Err(CoreError::corrupt("数据库 integrity_check 未通过"));
    }
    if inspection.foreign_key_violations != 0 {
        return Err(CoreError::corrupt("数据库 foreign_key_check 存在违规记录"));
    }
    if inspection.scope_orphans != 0 {
        return Err(CoreError::corrupt("数据库存在孤儿空间记录"));
    }
    Ok(())
}

fn validate_against_manifest(inspection: &DatabaseInspection, manifest: &Manifest) -> Result<()> {
    ensure_healthy(inspection)?;
    if inspection.schema_version != manifest.schema_version
        || to_package_counts(&inspection.counts) != manifest.counts
    {
        return Err(CoreError::corrupt(
            "数据库 schema 或实体计数与备份清单不一致",
        ));
    }
    if inspection.counts.attachments as usize != manifest.attachments.len() + manifest.missing.len()
    {
        return Err(CoreError::corrupt("数据库附件计数与备份附件清单不一致"));
    }
    Ok(())
}

fn validate_attachment_record(
    record: &crate::services::repository::AttachmentRecord,
) -> Result<()> {
    if record.sha256.len() != 64
        || hex::decode(&record.sha256)
            .map(|bytes| bytes.len() != 32)
            .unwrap_or(true)
        || record.sha256.bytes().any(|b| b.is_ascii_uppercase())
    {
        return Err(CoreError::corrupt("附件元数据中的 SHA-256 无效"));
    }
    Ok(())
}

fn to_package_counts(counts: &DatabaseCounts) -> BackupCounts {
    BackupCounts {
        teachers: counts.teachers,
        classes: counts.classes,
        students: counts.students,
        lessons: counts.lessons,
        attachments: counts.attachments,
    }
}

fn canonical_package_path(value: &str) -> Result<PathBuf> {
    if value.trim().is_empty() {
        return Err(CoreError::validation("请选择备份包"));
    }
    let path = PathBuf::from(value);
    if !path.is_file() {
        return Err(CoreError::validation("备份包不是可读取的普通文件"));
    }
    std::fs::canonicalize(&path)
        .map_err(|e| CoreError::io("解析备份包路径失败").with_detail(e.to_string()))
}

fn missing_warnings(manifest: &Manifest) -> Vec<String> {
    if manifest.missing.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "备份缺少 {} 个附件；数据库可恢复，但这些文件无法打开",
            manifest.missing.len()
        )]
    }
}

fn kind_name(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Auto => "auto",
        BackupKind::Manual => "manual",
        BackupKind::External => "external",
        BackupKind::PreRestore => "pre_restore",
    }
}

fn target_kind(path: &Path) -> &'static str {
    let value = path.to_string_lossy();
    if value.starts_with("\\\\") || value.starts_with("//") {
        "network"
    } else {
        "local"
    }
}
