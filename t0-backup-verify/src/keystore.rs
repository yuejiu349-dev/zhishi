//! 设备密钥库：设备主密钥 MK 的生成、DPAPI 保护与读取。
//!
//! 设计要点（这是"跨设备恢复"能成立的前提）：
//!   * MK 是随机 32 字节，**只在本机**，绝不出现在任何备份包里。
//!   * MK 落盘时由 Windows DPAPI（CurrentUser 范围）加密，因此：
//!     - 同一台机器同一用户可无感解密；
//!     - 换机器 / 换用户 / 重装系统后，DPAPI 密文解不开 —— 这是特性而非缺陷，
//!       正因如此"抄走 device.mk 就能读库"这条路被堵住。
//!   * 外部迁移包用**独立的恢复口令**派生 KEK，与 DPAPI 完全解耦，
//!     所以旧电脑坏掉不影响新电脑恢复。
//!
//! DPAPI 直接走 crypt32.dll，不引第三方绑定（少一个依赖，少一处版本风险）。

use crate::crypto::{random_key, KEY_LEN};
use std::path::{Path, PathBuf};

// ---------- Windows DPAPI FFI ----------
// CRYPT_INTEGER_BLOB 与 DATA_BLOB 同构：{ cbData: u32, pbData: *mut u8 }
#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct Blob {
        pub cb_data: u32,
        pub pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const Blob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const Blob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut Blob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const Blob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const Blob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut Blob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_blob = Blob { cb_data: plain.len() as u32, pb_data: plain.as_ptr() as *mut u8 };
        let mut out_blob = Blob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let ok = unsafe {
            CryptProtectData(
                &mut in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(format!("CryptProtectData 失败，err={}", std::io::Error::last_os_error()));
        }
        let v = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Ok(v)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_blob = Blob { cb_data: cipher.len() as u32, pb_data: cipher.as_ptr() as *mut u8 };
        let mut out_blob = Blob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let ok = unsafe {
            CryptUnprotectData(
                &mut in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(format!(
                "CryptUnprotectData 失败（换机/换用户/DPAPI 上下文不同），err={}",
                std::io::Error::last_os_error()
            ));
        }
        let v = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Ok(v)
    }
}

// ---------- 对外接口 ----------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    /// 真实 DPAPI（Windows）
    Dpapi,
    /// 无法使用 DPAPI 时的降级：明文文件密钥。**仅用于测试/非 Windows**，会在结果里显式告警。
    RawFile,
}

pub struct KeyStore {
    pub dir: PathBuf,
    pub protection: Protection,
}

impl KeyStore {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        #[cfg(windows)]
        let protection = Protection::Dpapi;
        #[cfg(not(windows))]
        let protection = Protection::RawFile;
        Self { dir: dir.as_ref().to_path_buf(), protection }
    }

    fn mk_path(&self) -> PathBuf {
        self.dir.join("device.mk")
    }

    /// 首次运行生成 MK；已存在则读取。返回值是设备主密钥。
    pub fn load_or_create(&self) -> Result<[u8; KEY_LEN], String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("创建密钥目录失败: {e}"))?;
        let p = self.mk_path();
        if p.exists() {
            let raw = std::fs::read(&p).map_err(|e| format!("读取 device.mk 失败: {e}"))?;
            let plain = match self.protection {
                Protection::Dpapi => dpapi_unprotect(&raw)?,
                Protection::RawFile => raw,
            };
            if plain.len() != KEY_LEN {
                return Err(format!("device.mk 长度异常: {}", plain.len()));
            }
            let mut k = [0u8; KEY_LEN];
            k.copy_from_slice(&plain);
            return Ok(k);
        }
        let mk = random_key();
        let blob = match self.protection {
            Protection::Dpapi => dpapi_protect(&mk)?,
            Protection::RawFile => mk.to_vec(),
        };
        std::fs::write(&p, blob).map_err(|e| format!("写入 device.mk 失败: {e}"))?;
        Ok(mk)
    }

    /// 模拟"设备丢失"：删除本机密钥材料。真实换机场景下等价于 target 机器上没有这个文件。
    pub fn destroy(&self) -> std::io::Result<()> {
        let p = self.mk_path();
        if p.exists() {
            std::fs::remove_file(p)?;
        }
        Ok(())
    }

    pub fn exists(&self) -> bool {
        self.mk_path().exists()
    }
}

#[cfg(windows)]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::protect(plain)
}

#[cfg(windows)]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::unprotect(cipher)
}

#[cfg(not(windows))]
fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("非 Windows 平台无 DPAPI".into())
}

#[cfg(not(windows))]
fn dpapi_unprotect(_cipher: &[u8]) -> Result<Vec<u8>, String> {
    Err("非 Windows 平台无 DPAPI".into())
}
