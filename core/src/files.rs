//! 附件中心（内容寻址 + AES-256-GCM 加密落盘）与加密备份包（Argon2id 口令派生 + sqlcipher_export）
use crate::{hex_decode, hex_encode, new_id, now_ts, sha256_hex, Core, CoreError, Result};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand_core::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub sha256: String,
    pub file_name: String,
    pub mime: Option<String>,
    pub size_bytes: i64,
    pub created_at: i64,
}

fn encrypt_blob(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut nonce = [0u8; 12];
    rand_core::OsRng.fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: &[] })
        .map_err(|_| CoreError::new("E_CRYPTO", "附件加密失败"))?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(out)
}

fn decrypt_blob(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 13 {
        return Err(CoreError::new("E_CRYPTO", "附件密文损坏"));
    }
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    cipher
        .decrypt(Nonce::from_slice(&data[..12]), Payload { msg: &data[12..], aad: &[] })
        .map_err(|_| CoreError::new("E_CRYPTO", "附件解密失败（密钥不对或文件损坏）"))
}

fn guess_mime(name: &str) -> Option<String> {
    let ext = name.rsplit('.').next()?.to_lowercase();
    let mime = match ext.as_str() {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "txt" | "md" => "text/plain",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => return None,
    };
    Some(mime.to_string())
}

impl Core {
    fn blob_path(&self, sha: &str) -> PathBuf {
        self.attachments_dir().join(format!("{sha}.bin"))
    }

    /// 导入文件：读明文 → SHA-256 内容寻址 → 加密落盘 → 建行（同内容去重）
    pub fn import_attachment(&self, source_path: &str) -> Result<Attachment> {
        let path = Path::new(source_path);
        if !path.is_file() {
            return Err(CoreError::new("E_NOT_FOUND", format!("文件不存在或无法读取：{source_path}")));
        }
        let plain = std::fs::read(path)?;
        let sha = sha256_hex(&plain);
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名文件".into());
        let conn = self.conn.lock().unwrap();
        let existing: Option<Attachment> = conn
            .query_row(
                "SELECT id, sha256, file_name, mime, size_bytes, created_at FROM attachments WHERE sha256 = ?1 AND deleted_at IS NULL",
                [&sha],
                |r| Ok(Attachment { id: r.get(0)?, sha256: r.get(1)?, file_name: r.get(2)?, mime: r.get(3)?, size_bytes: r.get(4)?, created_at: r.get(5)? }),
            )
            .optional()?;
        if let Some(a) = existing {
            return Ok(a);
        }
        let blob = encrypt_blob(&self.att_key, &plain)?;
        drop(conn);
        std::fs::write(self.blob_path(&sha), &blob)?;
        let att = Attachment {
            id: new_id("att"),
            sha256: sha,
            file_name,
            mime: guess_mime(&path.to_string_lossy()),
            size_bytes: plain.len() as i64,
            created_at: now_ts(),
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO attachments (id, sha256, file_name, mime, size_bytes, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![att.id, att.sha256, att.file_name, att.mime, att.size_bytes, att.created_at],
        )?;
        Ok(att)
    }

    pub fn list_attachments(&self) -> Result<Vec<Attachment>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sha256, file_name, mime, size_bytes, created_at FROM attachments WHERE deleted_at IS NULL ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok(Attachment { id: r.get(0)?, sha256: r.get(1)?, file_name: r.get(2)?, mime: r.get(3)?, size_bytes: r.get(4)?, created_at: r.get(5)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn link_attachment(&self, attachment_id: &str, link_type: &str, link_id: &str) -> Result<String> {
        let id = new_id("lnk");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO attachment_links (id, attachment_id, link_type, link_id, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![id, attachment_id, link_type, link_id, now_ts()],
        )?;
        let real: String = conn.query_row(
            "SELECT id FROM attachment_links WHERE attachment_id = ?1 AND link_type = ?2 AND link_id = ?3",
            params![attachment_id, link_type, link_id],
            |r| r.get(0),
        )?;
        Ok(real)
    }

    pub fn list_attachment_links(&self, attachment_id: &str) -> Result<Vec<(String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, link_type, link_id FROM attachment_links WHERE attachment_id = ?1 ORDER BY created_at")?;
        let rows = stmt.query_map([attachment_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 解除关联：真正删除 attachment_links 行（不是只改前端显示）
    pub fn unlink_attachment(&self, link_id_row: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute("DELETE FROM attachment_links WHERE id = ?1", [link_id_row])?;
        if n == 0 {
            return Err(CoreError::not_found("关联记录不存在"));
        }
        Ok(())
    }

    /// 导出附件为明文文件，并校验 SHA-256 与库内一致
    pub fn export_attachment(&self, attachment_id: &str, dest_path: &str) -> Result<String> {
        let conn = self.conn.lock().unwrap();
        let att: Option<Attachment> = conn
            .query_row(
                "SELECT id, sha256, file_name, mime, size_bytes, created_at FROM attachments WHERE id = ?1 AND deleted_at IS NULL",
                [attachment_id],
                |r| Ok(Attachment { id: r.get(0)?, sha256: r.get(1)?, file_name: r.get(2)?, mime: r.get(3)?, size_bytes: r.get(4)?, created_at: r.get(5)? }),
            )
            .optional()?;
        let att = att.ok_or_else(|| CoreError::not_found("附件不存在"))?;
        drop(conn);
        let blob = std::fs::read(self.blob_path(&att.sha256))?;
        let plain = decrypt_blob(&self.att_key, &blob)?;
        if sha256_hex(&plain) != att.sha256 {
            return Err(CoreError::new("E_CRYPTO", "导出校验失败：文件哈希与库内不一致"));
        }
        std::fs::write(dest_path, &plain)?;
        Ok(dest_path.to_string())
    }

    // ---------- 加密备份包 ----------
    fn derive_pkg_key(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
        if password.len() < 6 {
            return Err(CoreError::validation("备份口令至少 6 位"));
        }
        let params = Params::new(65536, 3, 1, Some(32)).map_err(|e| CoreError::new("E_CRYPTO", e.to_string()))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut key = [0u8; 32];
        argon
            .hash_password_into(password.as_bytes(), salt, &mut key)
            .map_err(|e| CoreError::new("E_CRYPTO", e.to_string()))?;
        Ok(key)
    }

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("zhishi-{tag}-{}.db", new_id("tmp")))
    }

    /// 导出备份包（zip）：口令 → Argon2id → 包密钥 → sqlcipher_export 出包数据库 + 附件密文 + manifest
    pub fn export_backup(&self, dest_zip: &str, password: &str) -> Result<String> {
        let mut salt = [0u8; 16];
        rand_core::OsRng.fill_bytes(&mut salt);
        let pkg_key = Self::derive_pkg_key(password, &salt)?;
        let pkg_key_hex = hex_encode(&pkg_key);
        let tmp_db = Self::temp_file("pkg");
        {
            let conn = self.conn.lock().unwrap();
            let tmp_str = tmp_db.to_string_lossy().replace('\'', "''");
            conn.execute_batch(&format!(
                "ATTACH DATABASE '{tmp_str}' AS pkg KEY \"x'{pkg_key_hex}'\"; SELECT sqlcipher_export('pkg'); DETACH DATABASE pkg;"
            ))?;
        }
        let manifest = serde_json::json!({
            "format": 1,
            "app": "zhishi",
            "schemaVersion": crate::SCHEMA_VERSION,
            "salt": hex_encode(&salt),
            "createdAt": now_ts(),
        });
        let file = std::fs::File::create(dest_zip)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts)?;
        zip.write_all(manifest.to_string().as_bytes())?;
        let db_bytes = std::fs::read(&tmp_db)?;
        zip.start_file("data.db", opts)?;
        zip.write_all(&db_bytes)?;
        let att_dir = self.attachments_dir();
        if att_dir.is_dir() {
            for entry in std::fs::read_dir(&att_dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".bin") {
                    zip.start_file(format!("attachments/{name}"), opts)?;
                    zip.write_all(&std::fs::read(entry.path())?)?;
                }
            }
        }
        zip.finish()?;
        let _ = std::fs::remove_file(&tmp_db);
        Ok(dest_zip.to_string())
    }

    /// 从备份包恢复到新目录（口令错误会在打开包数据库时失败）；返回打开后的 Core
    pub fn restore_backup(zip_path: &str, password: &str, dir: &Path, passphrase: &str) -> Result<Self> {
        let file = std::fs::File::open(zip_path)?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| CoreError::new("E_VALIDATION", format!("备份包打不开：{e}")))?;
        let manifest: serde_json::Value = {
            let mut entry = archive.by_name("manifest.json").map_err(|_| CoreError::new("E_VALIDATION", "备份包缺少 manifest.json"))?;
            let mut text = String::new();
            entry.read_to_string(&mut text)?;
            serde_json::from_str(&text)?
        };
        let salt_hex = manifest["salt"].as_str().ok_or_else(|| CoreError::new("E_VALIDATION", "备份包 manifest 缺少 salt"))?;
        let salt = hex_decode(salt_hex)?;
        let pkg_key = Self::derive_pkg_key(password, &salt)?;
        let pkg_key_hex = hex_encode(&pkg_key);
        // 取出包数据库到临时文件
        let tmp_pkg = Self::temp_file("restore");
        {
            let mut entry = archive.by_name("data.db").map_err(|_| CoreError::new("E_VALIDATION", "备份包缺少 data.db"))?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            std::fs::write(&tmp_pkg, &bytes)?;
        }
        std::fs::create_dir_all(dir)?;
        std::fs::create_dir_all(dir.join("attachments"))?;
        // 附件密文直接还原（附件密钥随数据库内的 app_meta 一起恢复）
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_string();
            if let Some(rest) = name.strip_prefix("attachments/") {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                std::fs::write(dir.join("attachments").join(rest), &bytes)?;
            }
        }
        // 打开包数据库（口令错 → 这里失败），再 export 成新口令的主库
        let main_key_hex = crate::db_key_hex(passphrase);
        {
            let pkg_conn = Connection::open(&tmp_pkg)?;
            pkg_conn.execute_batch(&format!("PRAGMA key = \"x'{pkg_key_hex}'\";"))?;
            pkg_conn
                .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
                .map_err(|_| CoreError::new("E_CRYPTO", "备份口令不正确或备份包已损坏"))?;
            let main_path = Self::db_path(dir);
            let _ = std::fs::remove_file(&main_path);
            let main_str = main_path.to_string_lossy().replace('\'', "''");
            pkg_conn.execute_batch(&format!(
                "ATTACH DATABASE '{main_str}' AS maindb KEY \"x'{main_key_hex}'\"; SELECT sqlcipher_export('maindb'); DETACH DATABASE maindb;"
            ))?;
        }
        let _ = std::fs::remove_file(&tmp_pkg);
        Self::open(dir, passphrase)
    }
}
