//! 外部迁移包（可跨设备的加密备份）的写出与恢复。
//!
//! 包结构（T0 用目录形式便于逐文件核验；生产打包为单文件 zip，见设计文档）：
//!   <pkg>/manifest.json
//!   <pkg>/payload/data.db.enc            用包内 DEK 加密的整库
//!   <pkg>/payload/attachments/a1.bin     每个附件独立 AES-256-GCM
//!
//! 密钥层次：
//!   password --Argon2id--> KEK --AES-GCM 解包--> DEK
//!   DEK 解密数据库页；DEK --HKDF--> ATTK 解密附件
//!   DEK 与 KEK 都是**每次导出新生成**，与源设备的 DPAPI/MK 无任何关系 → 换机可恢复
//!
//! 明确不做的事：
//!   * 包里不放 MK、不放 DPAPI 密文、不放 AI API Key（见 manifest.excluded）
//!   * 不提供"密码找回"。口令丢失 = 包永久不可解，这一点在 UI 文案里必须直说。

use crate::crypto::{argon2id, hex_to_key, hkdf, open, random_bytes, random_key, seal, sha256_hex,
                    Argon2Params, KEY_LEN, SALT_LEN};
use crate::db;
use crate::fsutil::{atomic_replace, copy_synced, tmp_for, write_synced};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FORMAT: &str = "zhishi-migration";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct KdfInfo {
    pub alg: String,
    pub version: u32,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WrapInfo {
    pub alg: String,
    /// 非口令包裹的 DEK（nonce||ct||tag 的 hex）
    pub ciphertext: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DbEntry {
    pub file: String,
    pub sha256: String,
    pub size: u64,
    pub integrity_check: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AttEntry {
    pub id: String,
    pub path: String,
    pub plain_sha256: String,
    pub plain_size: u64,
    pub cipher_sha256: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub schema_version: String,
    pub app_version: String,
    pub created_at: String,
    pub source_install_id: String,
    pub kdf: KdfInfo,
    pub wrap: WrapInfo,
    pub db: DbEntry,
    pub attachments: Vec<AttEntry>,
    pub excluded: Vec<String>,
    pub checksum_alg: String,
}

pub fn manifest_path(pkg: &Path) -> PathBuf {
    pkg.join("manifest.json")
}

// ---------- 时间（不引 chrono，ISO-8601 UTC） ----------
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn iso8601_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

// ---------- 导出 ----------
pub struct ExportInput<'a> {
    pub conn: &'a Connection,
    pub pkg_dir: &'a Path,
    pub password: &'a str,
    pub schema_version: &'a str,
    /// (附件 id, 明文)
    pub attachments: &'a [(String, Vec<u8>)],
    pub params: Argon2Params,
}

pub struct ExportOutput {
    pub manifest: Manifest,
    /// 供测试断言：DTK（导出过程中真实用到的包密钥）
    pub dek: [u8; KEY_LEN],
    pub elapsed_ms: u128,
    pub argon2_ms: u128,
}

pub fn export_package(input: ExportInput<'_>) -> Result<ExportOutput, String> {
    let started = std::time::Instant::now();
    std::fs::create_dir_all(input.pkg_dir.join("payload/attachments"))
        .map_err(|e| format!("创建包目录失败: {e}"))?;

    // 1) 包密钥：每次导出全新生成，与源设备无关
    let dek = random_key();
    let salt = random_bytes(SALT_LEN);

    // 2) 口令 → KEK（慢，这是防暴力破解的唯一屏障）
    let t0 = std::time::Instant::now();
    let kek = argon2id(input.password.as_bytes(), &salt, input.params)?;
    let argon2_ms = t0.elapsed().as_millis();

    // 3) KEK 包裹 DEK。口令错误时 AES-GCM 认证必然失败，不存在"解出半个密钥"
    let wrapped = seal(&kek, &dek)?;

    // 4) 整库导出（用 DEK 重新加密）
    let db_rel = "payload/data.db.enc";
    let db_path = input.pkg_dir.join(db_rel);
    db::export_encrypted(input.conn, &db_path, &dek)?;
    let db_bytes = std::fs::read(&db_path).map_err(|e| format!("读导出库失败: {e}"))?;
    let db_sha = sha256_hex(&db_bytes);

    // 5) 导出库自检：用 DEK 打得开、完整性 ok —— 不检查就发出去的备份等于没有备份
    let verify = db::open_encrypted(&db_path, &dek)?;
    let integrity = db::integrity_ok(&verify)?;
    let n_tables = db::table_count(&verify)?;
    drop(verify);
    if integrity != "ok" {
        return Err(format!("导出库 integrity_check 未通过: {integrity}"));
    }
    if n_tables < 40 {
        return Err(format!("导出库表数异常（{n_tables}），疑似导出未完成"));
    }

    // 6) 附件：用途分离的子密钥
    let attk = hkdf(&dek, &salt, b"zhishi/att/v1");
    let mut att_entries = Vec::new();
    for (id, plain) in input.attachments {
        let blob = seal(&attk, plain)?;
        let rel = format!("payload/attachments/{id}.bin");
        write_synced(&input.pkg_dir.join(&rel), &blob)
            .map_err(|e| format!("写附件 {id} 失败: {e}"))?;
        att_entries.push(AttEntry {
            id: id.clone(),
            path: rel,
            plain_sha256: sha256_hex(plain),
            plain_size: plain.len() as u64,
            cipher_sha256: sha256_hex(&blob),
        });
    }

    let manifest = Manifest {
        format: FORMAT.to_string(),
        format_version: FORMAT_VERSION,
        schema_version: input.schema_version.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at: iso8601_now(),
        source_install_id: "install-A".to_string(),
        kdf: KdfInfo {
            alg: "argon2id".into(),
            version: 19,
            m_cost: input.params.m_cost,
            t_cost: input.params.t_cost,
            p_cost: input.params.p_cost,
            salt: hex::encode(&salt),
        },
        wrap: WrapInfo { alg: "aes-256-gcm".into(), ciphertext: hex::encode(&wrapped) },
        db: DbEntry {
            file: db_rel.to_string(),
            sha256: db_sha,
            size: db_bytes.len() as u64,
            integrity_check: integrity,
        },
        attachments: att_entries,
        excluded: vec![
            "device_master_key(MK)".into(),
            "dpapi_blobs".into(),
            "ai_api_keys".into(),
            "local_auto_backup_copies".into(),
        ],
        checksum_alg: "sha256".into(),
    };

    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| format!("manifest 序列化失败: {e}"))?;
    write_synced(&manifest_path(input.pkg_dir), &json).map_err(|e| format!("写 manifest 失败: {e}"))?;

    Ok(ExportOutput { manifest, dek, elapsed_ms: started.elapsed().as_millis(), argon2_ms })
}

// ---------- 读取与解密 ----------
pub fn read_manifest(pkg: &Path) -> Result<Manifest, String> {
    let raw = std::fs::read(manifest_path(pkg))
        .map_err(|e| format!("读 manifest 失败（包不完整？）: {e}"))?;
    let m: Manifest = serde_json::from_slice(&raw).map_err(|e| format!("manifest 解析失败: {e}"))?;
    if m.format != FORMAT {
        return Err(format!("不是知师迁移包（format={}）", m.format));
    }
    if m.format_version > FORMAT_VERSION {
        return Err(format!(
            "包版本 {} 高于本程序支持的 {}，请升级软件后再恢复",
            m.format_version, FORMAT_VERSION
        ));
    }
    Ok(m)
}

/// 先验完整性，再谈解密：文件被改动一字节，就在这一步被拦住。
pub fn verify_package(pkg: &Path, m: &Manifest) -> Result<(), String> {
    let db_path = pkg.join(&m.db.file);
    let bytes = std::fs::read(&db_path).map_err(|e| format!("读数据库负载失败: {e}"))?;
    if bytes.len() as u64 != m.db.size {
        return Err(format!(
            "数据库负载大小不符：manifest {} 字节，实际 {} 字节",
            m.db.size,
            bytes.len()
        ));
    }
    let got = sha256_hex(&bytes);
    if got != m.db.sha256 {
        return Err(format!(
            "数据库负载 SHA-256 不匹配（文件损坏或被篡改）：期望 {}…，实际 {}…",
            &m.db.sha256[..16],
            &got[..16]
        ));
    }
    for a in &m.attachments {
        let p = pkg.join(&a.path);
        let b = std::fs::read(&p).map_err(|e| format!("读附件 {} 失败: {e}", a.id))?;
        let got = sha256_hex(&b);
        if got != a.cipher_sha256 {
            return Err(format!("附件 {} 校验失败（损坏或被篡改）", a.id));
        }
    }
    Ok(())
}

/// 用口令解出包密钥。口令错误 → 认证失败，明确报错。
pub fn unwrap_dek(m: &Manifest, password: &str) -> Result<[u8; KEY_LEN], String> {
    let salt = hex::decode(&m.kdf.salt).map_err(|e| format!("salt 非法: {e}"))?;
    let params = Argon2Params { m_cost: m.kdf.m_cost, t_cost: m.kdf.t_cost, p_cost: m.kdf.p_cost };
    let kek = argon2id(password.as_bytes(), &salt, params)?;
    let wrapped = hex::decode(&m.wrap.ciphertext).map_err(|e| format!("包裹数据非法: {e}"))?;
    let raw = open(&kek, &wrapped).map_err(|_| {
        "恢复口令错误（或包被篡改）：无法解出包密钥。口令无法找回，请确认是否记错".to_string()
    })?;
    hex_to_key(&hex::encode(&raw))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultPoint {
    /// 临时库已 rekey 到本机密钥，但尚未替换目标（附件也没解）
    AfterRekey,
    /// 附件已全部就位，数据库尚未替换（提交点之前）
    BeforeDbCommit,
}

#[derive(Debug)]
pub struct RestoreOutcome {
    pub db_path: PathBuf,
    pub integrity: String,
    pub tables: i64,
    pub attachments: usize,
    pub elapsed_ms: u128,
}

/// 完整恢复。提交顺序是设计的一部分：
///   校验 → 解包 → 临时 rekey → 解附件（内容寻址，不覆盖旧文件）→ **原子替换数据库**
/// 数据库替换是唯一提交点。它之前任何一步失败，目标库都还是原来那个，可以直接继续用。
/// 附件按 sha256 命名，新旧共存不冲突，因此"多解出来的孤儿文件"只是浪费空间，不会造成错误数据。
pub fn restore(
    pkg: &Path,
    password: &str,
    dest_db: &Path,
    dest_att_dir: &Path,
    new_dbk: &[u8; KEY_LEN],
    fault: Option<FaultPoint>,
) -> Result<RestoreOutcome, String> {
    let started = std::time::Instant::now();
    let m = read_manifest(pkg)?;
    verify_package(pkg, &m)?;
    let dek = unwrap_dek(&m, password)?;

    // 解到临时文件，绝不直接写目标
    let tmp_db = tmp_for(dest_db, "restore");
    let _ = std::fs::remove_file(&tmp_db);
    copy_synced(&pkg.join(&m.db.file), &tmp_db).map_err(|e| format!("复制负载到临时文件失败: {e}"))?;

    // 用包密钥打开核对 → 换绑本机密钥
    let tables = {
        let conn = db::open_encrypted(&tmp_db, &dek)?;
        let chk = db::integrity_ok(&conn)?;
        if chk != "ok" {
            let _ = std::fs::remove_file(&tmp_db);
            return Err(format!("恢复库完整性检查未通过: {chk}"));
        }
        db::rekey(&conn, new_dbk)?;
        let n = db::table_count(&conn)?;
        drop(conn);

        // 换钥后必须用新密钥能开、旧包密钥打不开
        let c2 = db::open_encrypted(&tmp_db, new_dbk)?;
        let chk2 = db::integrity_ok(&c2)?;
        if chk2 != "ok" {
            let _ = std::fs::remove_file(&tmp_db);
            return Err(format!("换钥后完整性检查未通过: {chk2}"));
        }
        if db::open_encrypted(&tmp_db, &dek).is_ok() {
            let _ = std::fs::remove_file(&tmp_db);
            return Err("换钥未生效：旧包密钥仍能打开库".into());
        }
        n
    };

    if fault == Some(FaultPoint::AfterRekey) {
        let _ = std::fs::remove_file(&tmp_db);
        return Err("[注入故障] rekey 之后、提交之前中断".into());
    }

    // 附件：先就位（内容寻址，不覆盖任何已有文件）
    let salt = hex::decode(&m.kdf.salt).map_err(|e| format!("salt 非法: {e}"))?;
    let attk = hkdf(&dek, &salt, b"zhishi/att/v1");
    std::fs::create_dir_all(dest_att_dir).map_err(|e| format!("创建附件目录失败: {e}"))?;
    let mut n_att = 0;
    for a in &m.attachments {
        let blob = std::fs::read(pkg.join(&a.path)).map_err(|e| format!("读附件失败: {e}"))?;
        let plain = open(&attk, &blob).map_err(|e| format!("附件 {} 解密失败: {e}", a.id))?;
        if sha256_hex(&plain) != a.plain_sha256 {
            let _ = std::fs::remove_file(&tmp_db);
            return Err(format!("附件 {} 明文校验失败，已中止（目标库未改动）", a.id));
        }
        let target = dest_att_dir.join(format!("{}.bin", a.plain_sha256));
        let tmp_att = tmp_for(&target, "restore");
        write_synced(&tmp_att, &plain).map_err(|e| format!("写附件临时文件失败: {e}"))?;
        atomic_replace(&tmp_att, &target)?;
        n_att += 1;
    }

    if fault == Some(FaultPoint::BeforeDbCommit) {
        let _ = std::fs::remove_file(&tmp_db);
        return Err("[注入故障] 附件已就位、数据库提交前中断".into());
    }

    // ---- 提交点：此时才动用户的库 ----
    atomic_replace(&tmp_db, dest_db)?;

    let integrity = {
        let conn = db::open_encrypted(dest_db, new_dbk)?;
        db::integrity_ok(&conn)?
    };

    Ok(RestoreOutcome {
        db_path: dest_db.to_path_buf(),
        integrity,
        tables,
        attachments: n_att,
        elapsed_ms: started.elapsed().as_millis(),
    })
}
