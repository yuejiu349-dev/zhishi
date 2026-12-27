use crate::services::error::{CoreError, Result};

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            description: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            description: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    struct LocalBlob(DataBlob);

    impl Drop for LocalBlob {
        fn drop(&mut self) {
            if !self.0.pb_data.is_null() {
                unsafe {
                    LocalFree(self.0.pb_data.cast());
                }
            }
        }
    }

    fn input(bytes: &[u8]) -> Result<DataBlob> {
        let len = u32::try_from(bytes.len())
            .map_err(|_| CoreError::validation("DPAPI 输入超过系统允许的长度"))?;
        Ok(DataBlob {
            cb_data: len,
            pb_data: bytes.as_ptr() as *mut u8,
        })
    }

    unsafe fn copy_output(output: &DataBlob) -> Result<Vec<u8>> {
        if output.cb_data == 0 {
            return Ok(Vec::new());
        }
        if output.pb_data.is_null() {
            return Err(CoreError::internal("DPAPI 返回了无效缓冲区"));
        }
        Ok(std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec())
    }

    pub(super) fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = input(plain)?;
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        let output = LocalBlob(output);
        if ok == 0 {
            return Err(CoreError::io("Windows DPAPI 加密失败")
                .with_detail(std::io::Error::last_os_error().to_string()));
        }
        unsafe { copy_output(&output.0) }
    }

    pub(super) fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
        let input = input(cipher)?;
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        let output = LocalBlob(output);
        if ok == 0 {
            return Err(
                CoreError::forbidden("无法读取本机密钥：DPAPI 仅允许原 Windows 用户解密")
                    .with_detail(std::io::Error::last_os_error().to_string())
                    .with_hint("换机或重装系统后，请使用外部迁移备份恢复"),
            );
        }
        unsafe { copy_output(&output.0) }
    }
}

#[cfg(windows)]
pub fn protect_current_user(plain: &[u8]) -> Result<Vec<u8>> {
    windows::protect(plain)
}

#[cfg(windows)]
pub fn unprotect_current_user(cipher: &[u8]) -> Result<Vec<u8>> {
    windows::unprotect(cipher)
}

#[cfg(not(windows))]
pub fn protect_current_user(_plain: &[u8]) -> Result<Vec<u8>> {
    Err(CoreError::forbidden(
        "ZHISHI MVP 0.1 的设备密钥仅支持 Windows DPAPI CurrentUser",
    ))
}

#[cfg(not(windows))]
pub fn unprotect_current_user(_cipher: &[u8]) -> Result<Vec<u8>> {
    Err(CoreError::forbidden(
        "ZHISHI MVP 0.1 的设备密钥仅支持 Windows DPAPI CurrentUser",
    ))
}
