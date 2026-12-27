//! 设备口令保管：Windows 用 DPAPI(CurrentUser) 加密后落盘；其他平台为开发用明文文件回退。
//! 注意：回退实现仅用于非 Windows 开发环境，正式 Windows 构建走 DPAPI 分支。
use std::path::{Path, PathBuf};

fn store_path(dir: &Path) -> PathBuf {
    dir.join("keystore.bin")
}

pub fn remember(dir: &Path, passphrase: &str) -> std::io::Result<()> {
    let data = protect(passphrase.as_bytes())?;
    std::fs::write(store_path(dir), data)
}

pub fn recall(dir: &Path) -> Option<String> {
    let data = std::fs::read(store_path(dir)).ok()?;
    let plain = unprotect(&data).ok()?;
    String::from_utf8(plain).ok()
}

#[cfg(windows)]
fn protect(data: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::ffi::c_void;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let result = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe { windows_sys::Win32::Foundation::LocalFree(output.pbData as *mut c_void) };
    Ok(result)
}

#[cfg(windows)]
fn unprotect(data: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::ffi::c_void;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let result = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe { windows_sys::Win32::Foundation::LocalFree(output.pbData as *mut c_void) };
    Ok(result)
}

#[cfg(not(windows))]
fn protect(data: &[u8]) -> std::io::Result<Vec<u8>> {
    // 开发回退：加固定前缀标记，不做加密（正式环境为 Windows/DPAPI）
    let mut out = b"DEVPLAIN:".to_vec();
    out.extend_from_slice(data);
    Ok(out)
}

#[cfg(not(windows))]
fn unprotect(data: &[u8]) -> std::io::Result<Vec<u8>> {
    data.strip_prefix(b"DEVPLAIN:")
        .map(|s| s.to_vec())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "keystore 格式不对"))
}
