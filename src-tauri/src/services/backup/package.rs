use crate::crypto::{
    argon2id, hkdf, hmac_sha256, open_with_aad, sha256_file, sha256_hex, verify_hmac_sha256,
    Argon2Params, Key, KEY_LEN, SALT_LEN,
};
use crate::services::contracts::BackupKind;
use crate::services::error::{CoreError, Result};
use crate::services::fsutil::write_synced;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const FORMAT: &str = "zhishi-migration";
pub const FORMAT_VERSION: u32 = 1;
pub const WRAP_AAD: &[u8] = b"zhishi.backup.dek.v1";
const MANIFEST_FILE: &str = "manifest.json";
const HMAC_FILE: &str = "hmac.sig";
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 200_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Encryption {
    MachineKey,
    Passphrase,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfInfo {
    pub alg: String,
    pub version: u32,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WrapInfo {
    pub alg: String,
    pub ciphertext: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DbEntry {
    pub file: String,
    pub sha256: String,
    pub size: u64,
    pub integrity_check: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentEntry {
    pub id: String,
    pub path: String,
    pub plain_sha256: String,
    pub plain_size: u64,
    pub cipher_sha256: String,
    pub cipher_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingAttachment {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupCounts {
    pub teachers: u64,
    pub classes: u64,
    pub students: u64,
    pub lessons: u64,
    pub attachments: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub backup_id: String,
    pub kind: BackupKind,
    pub schema_version: u32,
    pub app_version: String,
    pub created_at: String,
    pub encryption: Encryption,
    pub kdf: Option<KdfInfo>,
    pub wrap: Option<WrapInfo>,
    pub db: DbEntry,
    pub attachments: Vec<AttachmentEntry>,
    pub counts: BackupCounts,
    pub consistency: String,
    pub missing: Vec<MissingAttachment>,
    pub excluded: Vec<String>,
    pub checksum_alg: String,
}

pub struct RawPackage {
    pub manifest: Manifest,
    manifest_bytes: Vec<u8>,
    hmac_hex: String,
}

pub struct UnlockedPackage {
    pub raw: RawPackage,
    pub database_key: Key,
    pub attachment_key: Key,
}

pub fn write_archive(
    output: &Path,
    manifest: &Manifest,
    hmac_key: &Key,
    database: &Path,
    attachments: &[(String, PathBuf)],
) -> Result<()> {
    let manifest_bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|_| CoreError::internal("备份清单序列化失败"))?;
    let signature = hmac_sha256(hmac_key, &manifest_bytes);
    let file = File::create(output)
        .map_err(|e| CoreError::io("创建备份包临时文件失败").with_detail(e.to_string()))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    write_zip_bytes(&mut zip, options, MANIFEST_FILE, &manifest_bytes)?;
    write_zip_bytes(&mut zip, options, HMAC_FILE, signature.as_bytes())?;
    write_zip_file(&mut zip, options, &manifest.db.file, database)?;
    for (name, path) in attachments {
        if !manifest.attachments.iter().any(|entry| &entry.path == name) {
            return Err(CoreError::internal("备份附件清单与实际文件集合不一致"));
        }
        write_zip_file(&mut zip, options, name, path)?;
    }
    let file = zip
        .finish()
        .map_err(|e| CoreError::io("完成备份包写入失败").with_detail(e.to_string()))?;
    file.sync_all()
        .map_err(|e| CoreError::io("备份包落盘失败").with_detail(e.to_string()))?;
    Ok(())
}

fn write_zip_bytes(
    zip: &mut ZipWriter<File>,
    options: SimpleFileOptions,
    name: &str,
    bytes: &[u8],
) -> Result<()> {
    validate_archive_name(name)?;
    zip.start_file(name, options)
        .map_err(|e| CoreError::io("写入备份包条目失败").with_detail(e.to_string()))?;
    zip.write_all(bytes)
        .map_err(|e| CoreError::io("写入备份包内容失败").with_detail(e.to_string()))
}

fn write_zip_file(
    zip: &mut ZipWriter<File>,
    options: SimpleFileOptions,
    name: &str,
    path: &Path,
) -> Result<()> {
    validate_archive_name(name)?;
    zip.start_file(name, options)
        .map_err(|e| CoreError::io("写入备份包条目失败").with_detail(e.to_string()))?;
    let mut file = File::open(path)
        .map_err(|e| CoreError::io("读取备份负载失败").with_detail(e.to_string()))?;
    std::io::copy(&mut file, zip)
        .map_err(|e| CoreError::io("写入备份负载失败").with_detail(e.to_string()))?;
    Ok(())
}

pub fn read_manifest(path: &Path) -> Result<RawPackage> {
    let file =
        File::open(path).map_err(|e| CoreError::io("打开备份包失败").with_detail(e.to_string()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| {
        CoreError::validation("不是有效的 ZHISHI 备份包").with_detail(e.to_string())
    })?;
    validate_archive_entries(&mut zip)?;
    let manifest_bytes = read_entry(&mut zip, MANIFEST_FILE, None)?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| CoreError::validation("备份清单格式无效").with_detail(e.to_string()))?;
    validate_manifest(&manifest)?;
    let hmac_raw = read_entry(&mut zip, HMAC_FILE, None)?;
    let hmac_hex = String::from_utf8(hmac_raw)
        .map_err(|_| CoreError::validation("备份包 HMAC 编码无效"))?
        .trim()
        .to_owned();

    let actual = archive_names(&mut zip)?;
    let expected: HashSet<String> = std::iter::once(MANIFEST_FILE.to_owned())
        .chain(std::iter::once(HMAC_FILE.to_owned()))
        .chain(std::iter::once(manifest.db.file.clone()))
        .chain(manifest.attachments.iter().map(|entry| entry.path.clone()))
        .collect();
    if actual != expected {
        return Err(CoreError::validation(
            "备份包含有未声明条目或缺少负载；凭据文件和未知文件一律拒绝",
        ));
    }
    Ok(RawPackage {
        manifest,
        manifest_bytes,
        hmac_hex,
    })
}

fn validate_manifest(manifest: &Manifest) -> Result<()> {
    if manifest.format != FORMAT {
        return Err(CoreError::validation("不是 ZHISHI 外部迁移备份"));
    }
    if manifest.format_version > FORMAT_VERSION {
        return Err(CoreError::version_gate(format!(
            "备份包版本 {} 高于当前支持的 {}，请先升级软件",
            manifest.format_version, FORMAT_VERSION
        )));
    }
    if manifest.format_version == 0 || manifest.checksum_alg != "sha256" {
        return Err(CoreError::validation("备份包版本或校验算法不受支持"));
    }
    validate_archive_name(&manifest.db.file)?;
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    for attachment in &manifest.attachments {
        validate_archive_name(&attachment.path)?;
        validate_sha(&attachment.plain_sha256)?;
        validate_sha(&attachment.cipher_sha256)?;
        if !ids.insert(attachment.id.clone()) || !paths.insert(attachment.path.clone()) {
            return Err(CoreError::validation("备份附件清单存在重复项"));
        }
    }
    validate_sha(&manifest.db.sha256)?;
    if manifest.consistency == "consistent" && !manifest.missing.is_empty() {
        return Err(CoreError::validation("备份一致性状态与缺失附件清单矛盾"));
    }
    if manifest.consistency == "best-effort" && manifest.missing.is_empty() {
        return Err(CoreError::validation("best-effort 备份必须列出缺失附件"));
    }
    match manifest.encryption {
        Encryption::Passphrase => {
            let kdf = manifest
                .kdf
                .as_ref()
                .ok_or_else(|| CoreError::validation("口令备份缺少 KDF 参数"))?;
            let wrap = manifest
                .wrap
                .as_ref()
                .ok_or_else(|| CoreError::validation("口令备份缺少 DEK 包裹"))?;
            if kdf.alg != "argon2id" || kdf.version != 19 || wrap.alg != "aes-256-gcm" {
                return Err(CoreError::validation("备份密钥派生或包裹算法不受支持"));
            }
            let salt =
                hex::decode(&kdf.salt).map_err(|_| CoreError::validation("备份 salt 编码无效"))?;
            if salt.len() != SALT_LEN {
                return Err(CoreError::validation("备份 salt 长度无效"));
            }
            let wrapped = hex::decode(&wrap.ciphertext)
                .map_err(|_| CoreError::validation("备份 DEK 包裹编码无效"))?;
            if !wrapped_key_length_is_valid(&wrapped) {
                return Err(CoreError::validation("备份 DEK 包裹长度无效"));
            }
            Argon2Params {
                m_cost: kdf.m_cost,
                t_cost: kdf.t_cost,
                p_cost: kdf.p_cost,
            }
            .validate()?;
        }
        Encryption::MachineKey => {
            if manifest.kdf.is_some() || manifest.wrap.is_some() {
                return Err(CoreError::validation("本机备份不应包含口令包裹参数"));
            }
        }
    }
    Ok(())
}

fn validate_archive_entries(zip: &mut ZipArchive<File>) -> Result<()> {
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(CoreError::validation("备份包条目数量异常"));
    }
    let mut names = HashSet::new();
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|e| CoreError::validation("备份包目录损坏").with_detail(e.to_string()))?;
        if entry.is_dir() {
            return Err(CoreError::validation("备份包不应包含目录条目"));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(CoreError::validation("备份包不允许符号链接"));
        }
        let name = entry.name().to_owned();
        validate_archive_name(&name)?;
        if !names.insert(name) {
            return Err(CoreError::validation("备份包存在重复文件名"));
        }
    }
    Ok(())
}

fn archive_names(zip: &mut ZipArchive<File>) -> Result<HashSet<String>> {
    let mut names = HashSet::new();
    for index in 0..zip.len() {
        names.insert(
            zip.by_index(index)
                .map_err(|e| {
                    CoreError::validation("读取备份包目录失败").with_detail(e.to_string())
                })?
                .name()
                .to_owned(),
        );
    }
    Ok(names)
}

fn validate_archive_name(name: &str) -> Result<()> {
    let path = Path::new(name);
    if name.is_empty()
        || name.contains('\\')
        || name.starts_with('/')
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(CoreError::pack_format("备份包包含不安全路径"));
    }
    Ok(())
}

fn validate_sha(value: &str) -> Result<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(CoreError::validation("备份清单中的 SHA-256 无效"));
    }
    if hex::decode(value)
        .map(|bytes| bytes.len() != 32)
        .unwrap_or(true)
    {
        return Err(CoreError::validation("备份清单中的 SHA-256 编码无效"));
    }
    Ok(())
}

pub fn unlock(
    raw: RawPackage,
    password: Option<&str>,
    master_key: &Key,
) -> Result<UnlockedPackage> {
    match raw.manifest.encryption {
        Encryption::MachineKey => {
            if !verify_hmac_sha256(master_key, &raw.manifest_bytes, &raw.hmac_hex) {
                return Err(CoreError::validation(
                    "本机备份 HMAC 校验失败，包已损坏或被篡改",
                ));
            }
            Ok(UnlockedPackage {
                database_key: hkdf(master_key, b"zhishi-device-v1", b"zhishi/db/v1"),
                attachment_key: hkdf(master_key, b"zhishi-device-v1", b"zhishi/att/v1"),
                raw,
            })
        }
        Encryption::Passphrase => {
            let password = password.ok_or_else(CoreError::passphrase)?;
            let result = (|| {
                let kdf = raw.manifest.kdf.as_ref()?;
                let wrap = raw.manifest.wrap.as_ref()?;
                let salt = hex::decode(&kdf.salt).ok()?;
                let kek = argon2id(
                    password.as_bytes(),
                    &salt,
                    Argon2Params {
                        m_cost: kdf.m_cost,
                        t_cost: kdf.t_cost,
                        p_cost: kdf.p_cost,
                    },
                )
                .ok()?;
                if !verify_hmac_sha256(&kek, &raw.manifest_bytes, &raw.hmac_hex) {
                    return None;
                }
                let wrapped = hex::decode(&wrap.ciphertext).ok()?;
                open_with_aad(&kek, &wrapped, WRAP_AAD)
                    .ok()?
                    .try_into()
                    .ok()
            })();
            let database_key: Key = result.ok_or_else(CoreError::passphrase)?;
            let salt = hex::decode(&raw.manifest.kdf.as_ref().expect("validated").salt)
                .map_err(|_| CoreError::passphrase())?;
            let attachment_key = hkdf(&database_key, &salt, b"zhishi/att/v1");
            Ok(UnlockedPackage {
                raw,
                database_key,
                attachment_key,
            })
        }
    }
}

pub fn verify_payload_hashes(path: &Path, package: &UnlockedPackage) -> Result<()> {
    let file = File::open(path)
        .map_err(|e| CoreError::io("重新打开备份包失败").with_detail(e.to_string()))?;
    let mut zip = ZipArchive::new(file)
        .map_err(|e| CoreError::validation("备份包目录损坏").with_detail(e.to_string()))?;
    let database = read_entry(
        &mut zip,
        &package.raw.manifest.db.file,
        Some(package.raw.manifest.db.size),
    )?;
    if database.len() as u64 != package.raw.manifest.db.size
        || sha256_hex(&database) != package.raw.manifest.db.sha256
    {
        return Err(CoreError::validation("数据库负载 SHA-256 不匹配，拒绝恢复"));
    }
    for attachment in &package.raw.manifest.attachments {
        let bytes = read_entry(&mut zip, &attachment.path, Some(attachment.cipher_size))?;
        if bytes.len() as u64 != attachment.cipher_size
            || sha256_hex(&bytes) != attachment.cipher_sha256
        {
            return Err(CoreError::validation(format!(
                "附件 {} 的密文校验失败",
                attachment.id
            )));
        }
    }
    Ok(())
}

pub fn extract_database(path: &Path, package: &UnlockedPackage, target: &Path) -> Result<()> {
    let file =
        File::open(path).map_err(|e| CoreError::io("打开备份包失败").with_detail(e.to_string()))?;
    let mut zip = ZipArchive::new(file)
        .map_err(|e| CoreError::validation("备份包目录损坏").with_detail(e.to_string()))?;
    let bytes = read_entry(
        &mut zip,
        &package.raw.manifest.db.file,
        Some(package.raw.manifest.db.size),
    )?;
    if sha256_hex(&bytes) != package.raw.manifest.db.sha256 {
        return Err(CoreError::validation("数据库负载在读取期间发生变化"));
    }
    write_synced(target, &bytes)
}

pub fn for_each_decrypted_attachment<F>(
    path: &Path,
    package: &UnlockedPackage,
    mut consumer: F,
) -> Result<()>
where
    F: FnMut(&AttachmentEntry, &[u8]) -> Result<()>,
{
    let file =
        File::open(path).map_err(|e| CoreError::io("打开备份包失败").with_detail(e.to_string()))?;
    let mut zip = ZipArchive::new(file)
        .map_err(|e| CoreError::validation("备份包目录损坏").with_detail(e.to_string()))?;
    for entry in &package.raw.manifest.attachments {
        let encrypted = read_entry(&mut zip, &entry.path, Some(entry.cipher_size))?;
        if encrypted.len() as u64 != entry.cipher_size
            || sha256_hex(&encrypted) != entry.cipher_sha256
        {
            return Err(CoreError::validation(format!(
                "附件 {} 密文校验失败",
                entry.id
            )));
        }
        let plain = crate::crypto::open(&package.attachment_key, &encrypted)
            .map_err(|_| CoreError::validation(format!("附件 {} 解密认证失败", entry.id)))?;
        if plain.len() as u64 != entry.plain_size || sha256_hex(&plain) != entry.plain_sha256 {
            return Err(CoreError::corrupt(format!(
                "附件 {} 明文校验失败",
                entry.id
            )));
        }
        consumer(entry, &plain)?;
    }
    Ok(())
}

pub fn archive_sha256(path: &Path) -> Result<String> {
    sha256_file(path)
}

fn read_entry(
    zip: &mut ZipArchive<File>,
    name: &str,
    expected_size: Option<u64>,
) -> Result<Vec<u8>> {
    validate_archive_name(name)?;
    let entry = zip
        .by_name(name)
        .map_err(|_| CoreError::validation(format!("备份包缺少条目 {name}")))?;
    if let Some(expected) = expected_size {
        if entry.size() != expected {
            return Err(CoreError::validation(format!(
                "备份条目 {name} 大小与清单不符"
            )));
        }
    }
    let limit = expected_size
        .unwrap_or(MAX_MANIFEST_BYTES)
        .saturating_add(1);
    let mut bytes = Vec::with_capacity(entry.size().min(16 * 1024 * 1024) as usize);
    entry
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|e| CoreError::io("读取备份包条目失败").with_detail(e.to_string()))?;
    if bytes.len() as u64 > limit.saturating_sub(1) {
        return Err(CoreError::validation(format!(
            "备份条目 {name} 超过允许大小"
        )));
    }
    Ok(bytes)
}

pub fn wrapped_key_length_is_valid(wrapped: &[u8]) -> bool {
    wrapped.len() == KEY_LEN + crate::crypto::NONCE_LEN + crate::crypto::TAG_LEN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_reject_traversal_and_windows_variants() {
        for value in ["../db", "/absolute", "C:/db", "folder\\db", "a/./b"] {
            assert!(validate_archive_name(value).is_err(), "accepted {value}");
        }
        assert!(validate_archive_name("payload/data.db.enc").is_ok());
    }

    #[test]
    fn wrapped_key_layout_matches_t0() {
        assert!(wrapped_key_length_is_valid(&[0u8; KEY_LEN + 12 + 16]));
        assert!(!wrapped_key_length_is_valid(&[0u8; KEY_LEN]));
    }
}
