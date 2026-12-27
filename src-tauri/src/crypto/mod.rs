//! T0 已验证的密钥派生与 AES-256-GCM 原语，补充 AAD 与 HMAC 认证。

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

use crate::services::error::{CoreError, Result};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const SALT_LEN: usize = 16;
pub const TAG_LEN: usize = 16;
pub type Key = [u8; KEY_LEN];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Argon2Params {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for Argon2Params {
    fn default() -> Self {
        Self {
            m_cost: 65_536,
            t_cost: 3,
            p_cost: 4,
        }
    }
}

impl Argon2Params {
    pub fn validate(self) -> Result<Self> {
        if !(1_024..=262_144).contains(&self.m_cost)
            || !(1..=16).contains(&self.t_cost)
            || !(1..=16).contains(&self.p_cost)
        {
            return Err(CoreError::validation("备份口令派生参数超出安全范围"));
        }
        Ok(self)
    }
}

pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

pub fn random_key() -> Key {
    let mut key = [0u8; KEY_LEN];
    OsRng.fill_bytes(&mut key);
    key
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| CoreError::io("读取文件以计算校验值失败").with_detail(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 128 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| CoreError::io("读取文件以计算校验值失败").with_detail(e.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn hkdf(ikm: &[u8], salt: &[u8], info: &[u8]) -> Key {
    let hkdf = Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut output = [0u8; KEY_LEN];
    hkdf.expand(info, &mut output)
        .expect("HKDF-SHA256 输出 32 字节必然有效");
    output
}

pub fn argon2id(password: &[u8], salt: &[u8], params: Argon2Params) -> Result<Key> {
    params.validate()?;
    if salt.len() != SALT_LEN {
        return Err(CoreError::validation("备份 salt 长度必须为 16 字节"));
    }
    if password.len() > 1_024 {
        return Err(CoreError::validation("恢复口令过长"));
    }
    let params = Params::new(params.m_cost, params.t_cost, params.p_cost, Some(KEY_LEN))
        .map_err(|_| CoreError::validation("备份口令派生参数无效"))?;
    let algorithm = "argon2id"
        .parse::<Algorithm>()
        .map_err(|_| CoreError::internal("Argon2 算法初始化失败"))?;
    let argon = Argon2::new(algorithm, Version::V0x13, params);
    let mut output = [0u8; KEY_LEN];
    argon
        .hash_password_into(password, salt, &mut output)
        .map_err(|_| CoreError::validation("无法派生备份密钥"))?;
    Ok(output)
}

pub fn seal(key: &Key, plaintext: &[u8]) -> Result<Vec<u8>> {
    seal_with_aad(key, plaintext, &[])
}

/// 输出格式固定为 nonce(12) || ciphertext || tag(16)。
pub fn seal_with_aad(key: &Key, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| CoreError::internal("AES-256-GCM 密钥初始化失败"))?;
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CoreError::internal("AES-256-GCM 加密失败"))?;
    let mut output = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

pub fn open(key: &Key, blob: &[u8]) -> Result<Vec<u8>> {
    open_with_aad(key, blob, &[])
}

pub fn open_with_aad(key: &Key, blob: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if blob.len() < NONCE_LEN + TAG_LEN {
        return Err(CoreError::validation("密文长度不足，文件可能被截断"));
    }
    let (nonce, ciphertext) = blob.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| CoreError::internal("AES-256-GCM 密钥初始化失败"))?;
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CoreError::validation("密文认证失败：密钥错误、AAD 不符或内容被篡改"))
}

pub fn hmac_sha256(key: &Key, bytes: &[u8]) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC-SHA256 接受任意长度密钥");
    mac.update(bytes);
    hex::encode(mac.finalize().into_bytes())
}

pub fn verify_hmac_sha256(key: &Key, bytes: &[u8], expected_hex: &str) -> bool {
    let Ok(expected) = hex::decode(expected_hex) else {
        return false;
    };
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(key) else {
        return false;
    };
    mac.update(bytes);
    mac.verify_slice(&expected).is_ok()
}

pub fn hex_to_key(value: &str) -> Result<Key> {
    let bytes = hex::decode(value).map_err(|_| CoreError::validation("密钥编码无效"))?;
    let key: Key = bytes
        .try_into()
        .map_err(|_| CoreError::validation("密钥长度必须为 32 字节"))?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_params() -> Argon2Params {
        Argon2Params {
            m_cost: 1_024,
            t_cost: 1,
            p_cost: 1,
        }
    }

    #[test]
    fn aes_gcm_roundtrip_and_negative_paths() {
        let key = random_key();
        let blob = seal_with_aad(&key, b"student data", b"attachment/v1").expect("seal");
        assert_eq!(
            open_with_aad(&key, &blob, b"attachment/v1").expect("open"),
            b"student data"
        );
        assert!(open_with_aad(&key, &blob, b"wrong-aad").is_err());
        assert!(open_with_aad(&random_key(), &blob, b"attachment/v1").is_err());
        let mut changed = blob;
        changed[NONCE_LEN] ^= 1;
        assert!(open_with_aad(&key, &changed, b"attachment/v1").is_err());
    }

    #[test]
    fn hkdf_separates_database_and_attachment_keys() {
        let master = random_key();
        let db = hkdf(&master, b"zhishi-device-v1", b"zhishi/db/v1");
        let attachment = hkdf(&master, b"zhishi-device-v1", b"zhishi/att/v1");
        assert_ne!(db, attachment);
        assert_eq!(db, hkdf(&master, b"zhishi-device-v1", b"zhishi/db/v1"));
    }

    #[test]
    fn argon2_and_hmac_detect_wrong_inputs() {
        let salt = random_bytes(SALT_LEN);
        let key = argon2id(b"a sufficiently long passphrase", &salt, test_params()).expect("kdf");
        assert_ne!(
            key,
            argon2id(b"another long passphrase", &salt, test_params()).expect("kdf")
        );
        let signature = hmac_sha256(&key, b"manifest");
        assert!(verify_hmac_sha256(&key, b"manifest", &signature));
        assert!(!verify_hmac_sha256(&key, b"manifest!", &signature));
        assert!(!verify_hmac_sha256(&key, b"manifest", "not-hex"));
    }

    #[test]
    fn manifest_kdf_parameters_are_bounded() {
        assert!(argon2id(
            b"password",
            &[0u8; SALT_LEN],
            Argon2Params {
                m_cost: u32::MAX,
                t_cost: 3,
                p_cost: 4
            }
        )
        .is_err());
    }
}
