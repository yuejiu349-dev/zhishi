//! 文件系统原语：原子替换、关闭时刷盘。
//!
//! 恢复流程绝不能"直接覆盖正在用的库"。做法固定为：
//!   写 xxx.tmp → fsync → 原子 rename 到目标。
//! Windows 的 std::fs::rename 在目标存在时会失败，所以走 MoveFileExW
//! （MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH）。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> i32;
    }

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn replace(from: &Path, to: &Path) -> Result<(), String> {
        let a = wide(from);
        let b = wide(to);
        let ok = unsafe {
            MoveFileExW(
                a.as_ptr(),
                b.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(format!(
                "MoveFileExW 失败: {}",
                std::io::Error::last_os_error()
            ));
        }
        let _ = std::mem::size_of::<*const c_void>();
        Ok(())
    }
}

/// 写文件并 fsync，保证断电后内容完整
pub fn write_synced(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = File::create(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

pub fn copy_synced(from: &Path, to: &Path) -> std::io::Result<u64> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let n = std::fs::copy(from, to)?;
    // Windows 上只读句柄调用 FlushFileBuffers 会返回 ACCESS_DENIED，
    // 必须以写方式重新打开才能确保内容真正落盘。
    std::fs::OpenOptions::new().write(true).open(to)?.sync_all()?;
    Ok(n)
}

/// 原子替换：把 tmp 换到 target。失败时 target 保持原样。
pub fn atomic_replace(tmp: &Path, target: &Path) -> Result<(), String> {
    if !tmp.exists() {
        return Err(format!("临时文件不存在: {}", tmp.display()));
    }
    #[cfg(windows)]
    {
        // 先确保 tmp 落盘（写句柄，否则 Windows 会拒绝 FlushFileBuffers）
        std::fs::OpenOptions::new()
            .write(true)
            .open(tmp)
            .and_then(|f| f.sync_all())
            .map_err(|e| format!("同步临时文件失败: {e}"))?;
        win::replace(tmp, target)
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(tmp, target).map_err(|e| format!("rename 失败: {e}"))
    }
}

pub fn tmp_for(target: &Path, tag: &str) -> PathBuf {
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("restore");
    target.with_file_name(format!(".{name}.{tag}.tmp"))
}

/// 在字节流里搜索明文串（用于证明加密库里没有明文学生姓名）
pub fn contains_bytes(haystack: &[u8], needle: &str) -> bool {
    let n = needle.as_bytes();
    if n.is_empty() || haystack.len() < n.len() {
        return false;
    }
    haystack.windows(n.len()).any(|w| w == n)
}

/// 递归复制目录（T11/T14 需要"包的一份副本"，且要能独立篡改）
pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}
