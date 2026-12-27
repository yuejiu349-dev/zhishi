mod dpapi;

use crate::crypto::{hkdf, random_bytes, random_key, Key};
use crate::services::error::{CoreError, Result};
use crate::services::fsutil::{atomic_replace, tmp_for, write_synced};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MASTER_KEY_FILE: &str = "master.dpapi";
const DEVICE_SALT: &[u8] = b"zhishi-device-v1";
const DB_INFO: &[u8] = b"zhishi/db/v1";
const ATTACHMENT_INFO: &[u8] = b"zhishi/att/v1";

pub struct KeyStore {
    dir: PathBuf,
    lock: Mutex<()>,
}

impl KeyStore {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
            lock: Mutex::new(()),
        }
    }

    fn master_path(&self) -> PathBuf {
        self.dir.join(MASTER_KEY_FILE)
    }

    pub fn load_or_create_master(&self) -> Result<Key> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| CoreError::internal("密钥库锁已失效"))?;
        let path = self.master_path();
        if path.exists() {
            let encrypted = std::fs::read(&path)
                .map_err(|e| CoreError::io("读取设备主密钥失败").with_detail(e.to_string()))?;
            let plain = dpapi::unprotect_current_user(&encrypted)?;
            return plain
                .as_slice()
                .try_into()
                .map_err(|_| CoreError::corrupt("设备主密钥长度异常，请从外部迁移备份恢复"));
        }

        std::fs::create_dir_all(&self.dir)
            .map_err(|e| CoreError::io("创建密钥目录失败").with_detail(e.to_string()))?;
        let master = random_key();
        let encrypted = dpapi::protect_current_user(&master)?;
        let temp = tmp_for(&path, &hex::encode(random_bytes(8)));
        write_synced(&temp, &encrypted)?;
        atomic_replace(&temp, &path)?;
        Ok(master)
    }

    pub fn database_key(&self) -> Result<Key> {
        Ok(hkdf(&self.load_or_create_master()?, DEVICE_SALT, DB_INFO))
    }

    pub fn attachment_key(&self) -> Result<Key> {
        Ok(hkdf(
            &self.load_or_create_master()?,
            DEVICE_SALT,
            ATTACHMENT_INFO,
        ))
    }

    fn ai_path(&self, provider: &str) -> Result<PathBuf> {
        if provider.is_empty()
            || provider.len() > 64
            || !provider
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(CoreError::validation(
                "AI 服务商标识只能包含字母、数字、连字符和下划线",
            ));
        }
        Ok(self.dir.join(format!("ai.{provider}.dpapi")))
    }

    /// AI Key 只单独经 CurrentUser DPAPI 落盘，不从 MK 派生，也不进入备份文件集合。
    pub fn set_ai_key(&self, provider: &str, api_key: &str) -> Result<()> {
        if api_key.is_empty() || api_key.len() > 16_384 {
            return Err(CoreError::validation("AI Key 为空或长度异常"));
        }
        let _guard = self
            .lock
            .lock()
            .map_err(|_| CoreError::internal("密钥库锁已失效"))?;
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| CoreError::io("创建密钥目录失败").with_detail(e.to_string()))?;
        let path = self.ai_path(provider)?;
        let encrypted = dpapi::protect_current_user(api_key.as_bytes())?;
        let temp = tmp_for(&path, &hex::encode(random_bytes(8)));
        write_synced(&temp, &encrypted)?;
        atomic_replace(&temp, &path)
    }

    pub fn ai_key(&self, provider: &str) -> Result<String> {
        let path = self.ai_path(provider)?;
        let encrypted =
            std::fs::read(&path).map_err(|_| CoreError::not_found("该 AI 服务尚未配置密钥"))?;
        let plain = dpapi::unprotect_current_user(&encrypted)?;
        String::from_utf8(plain).map_err(|_| CoreError::corrupt("AI 密钥内容编码异常"))
    }

    /// 只判断密钥文件是否存在，不读取内容（供服务商列表的 hasKey 展示）。
    pub fn has_ai_key(&self, provider: &str) -> bool {
        self.ai_path(provider)
            .map(|path| path.is_file())
            .unwrap_or(false)
    }

    pub fn remove_ai_key(&self, provider: &str) -> Result<()> {
        let path = self.ai_path(provider)?;
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| CoreError::io("删除 AI 密钥失败").with_detail(e.to_string()))?;
        }
        Ok(())
    }

    pub fn clear_ai_keys(&self) -> Result<usize> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| CoreError::internal("密钥库锁已失效"))?;
        if !self.dir.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.dir)
            .map_err(|e| CoreError::io("读取密钥目录失败").with_detail(e.to_string()))?
        {
            let entry =
                entry.map_err(|e| CoreError::io("读取密钥文件失败").with_detail(e.to_string()))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("ai.")
                && name.ends_with(".dpapi")
                && entry.file_type().map(|t| t.is_file()).unwrap_or(false)
            {
                std::fs::remove_file(entry.path())
                    .map_err(|e| CoreError::io("清除旧 AI 密钥失败").with_detail(e.to_string()))?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "zhishi-keystore-{name}-{}",
            hex::encode(random_bytes(8))
        ))
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_master_and_ai_keys_roundtrip_separately() {
        let dir = test_dir("roundtrip");
        let store = KeyStore::new(&dir);
        let master = store.load_or_create_master().expect("master");
        assert_eq!(
            store.load_or_create_master().expect("stored master"),
            master
        );
        assert_ne!(
            store.database_key().expect("db key"),
            store.attachment_key().expect("att key")
        );
        store
            .set_ai_key("deepseek", "sk-test-never-back-up")
            .expect("AI key");
        assert_eq!(
            store.ai_key("deepseek").expect("read AI key"),
            "sk-test-never-back-up"
        );
        assert_eq!(store.clear_ai_keys().expect("clear"), 1);
        assert!(store.ai_key("deepseek").is_err());
        assert_eq!(
            store.load_or_create_master().expect("master survives"),
            master
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn provider_name_cannot_escape_key_directory() {
        let store = KeyStore::new(test_dir("validation"));
        assert!(store.ai_key("../outside").is_err());
        assert!(store.set_ai_key("bad/provider", "secret").is_err());
    }
}
