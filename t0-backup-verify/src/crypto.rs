//! 密钥派生与对称加密原语。
//!
//! 全部使用成熟 crate，不自造密码学：
//!   - Argon2id 口令派生（argon2 0.5，RFC 9106）
//!   - HKDF-SHA256 子密钥派生（hkdf 0.12）
//!   - AES-256-GCM 认证加密（aes-gcm 0.10）
//!
//! 三处密钥用途分离，互不复用：
//!   DBK  = HKDF(MK,  "zhishi/db/v1")    数据库页加密
//!   ATTK = HKDF(DEK, "zhishi/att/v1")   附件加密
//!   KEK  = Argon2id(password, salt)     包裹包内 DEK

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use rand_core::{OsRng, RngCore};
use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const SALT_LEN: usize = 16;

/// Argon2id 参数。64 MiB / 3 轮 / 4 并行 —— 普通笔记本约 0.2–1s，
/// 对离线暴力破解构成实质成本，又不至于让教师等太久。实测值见测试记录。
#[derive(Clone, Copy, Debug)]
pub struct Argon2Params {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for Argon2Params {
    fn default() -> Self {
        Self { m_cost: 65536, t_cost: 3, p_cost: 4 }
    }
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    OsRng.fill_bytes(&mut buf);
    buf
}

pub fn random_key() -> [u8; KEY_LEN] {
    let mut k = [0u8; KEY_LEN];
    OsRng.fill_bytes(&mut k);
    k
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// HKDF-SHA256 单次 expand。info 用于用途分离。
pub fn hkdf(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; KEY_LEN] {
    let hk = Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut okm = [0u8; KEY_LEN];
    hk.expand(info, &mut okm).expect("hkdf expand 32B 不会失败");
    okm
}

pub fn argon2id(password: &[u8], salt: &[u8], p: Argon2Params) -> Result<[u8; KEY_LEN], String> {
    let params = Params::new(p.m_cost, p.t_cost, p.p_cost, Some(KEY_LEN))
        .map_err(|e| format!("argon2 参数非法: {e}"))?;
    let a2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    a2.hash_password_into(password, salt, &mut out)
        .map_err(|e| format!("argon2 派生失败: {e}"))?;
    Ok(out)
}

/// AES-256-GCM 加密，输出 nonce(12) || ciphertext||tag
pub fn seal(key: &[u8; KEY_LEN], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("aes key: {e}"))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| "aes-gcm 加密失败".to_string())?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// 解密 nonce(12) || ciphertext||tag。口令/密钥错误时认证失败，绝不返回垃圾明文。
pub fn open(key: &[u8; KEY_LEN], blob: &[u8]) -> Result<Vec<u8>, String> {
    if blob.len() < NONCE_LEN + 16 {
        return Err("密文长度不足，文件可能被截断".into());
    }
    let (nonce_bytes, ct) = blob.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("aes key: {e}"))?;
    cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ct)
        .map_err(|_| "认证失败：密钥或口令错误，或密文被篡改".to_string())
}

pub fn hex_to_key(h: &str) -> Result<[u8; KEY_LEN], String> {
    let raw = hex::decode(h).map_err(|e| format!("hex 解码失败: {e}"))?;
    if raw.len() != KEY_LEN {
        return Err(format!("密钥长度应为 {KEY_LEN} 字节，实得 {}", raw.len()));
    }
    let mut k = [0u8; KEY_LEN];
    k.copy_from_slice(&raw);
    Ok(k)
}
