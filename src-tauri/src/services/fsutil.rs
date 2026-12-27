use crate::services::error::{CoreError, Result};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod windows {
    use crate::services::error::{CoreError, Result};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> i32;
    }

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn replace(from: &Path, to: &Path) -> Result<()> {
        let from = wide(from);
        let to = wide(to);
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(CoreError::io("原子替换文件失败")
                .with_detail(std::io::Error::last_os_error().to_string()));
        }
        Ok(())
    }
}

pub fn write_synced(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CoreError::io("创建文件目录失败").with_detail(e.to_string()))?;
    }
    let mut file =
        File::create(path).map_err(|e| CoreError::io("创建文件失败").with_detail(e.to_string()))?;
    file.write_all(bytes)
        .map_err(|e| CoreError::io("写入文件失败").with_detail(e.to_string()))?;
    file.sync_all()
        .map_err(|e| CoreError::io("文件落盘失败").with_detail(e.to_string()))?;
    Ok(())
}

pub fn copy_synced(from: &Path, to: &Path) -> Result<u64> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CoreError::io("创建文件目录失败").with_detail(e.to_string()))?;
    }
    let copied = std::fs::copy(from, to)
        .map_err(|e| CoreError::io("复制文件失败").with_detail(e.to_string()))?;
    // T0 实测：Windows 只读句柄 sync_all 会 ACCESS_DENIED，必须重新打开写句柄。
    OpenOptions::new()
        .write(true)
        .open(to)
        .and_then(|file| file.sync_all())
        .map_err(|e| CoreError::io("复制文件落盘失败").with_detail(e.to_string()))?;
    Ok(copied)
}

pub fn atomic_replace(temp: &Path, target: &Path) -> Result<()> {
    if !temp.is_file() {
        return Err(CoreError::io("原子替换所需的临时文件不存在"));
    }
    OpenOptions::new()
        .write(true)
        .open(temp)
        .and_then(|file| file.sync_all())
        .map_err(|e| CoreError::io("临时文件落盘失败").with_detail(e.to_string()))?;
    #[cfg(windows)]
    {
        windows::replace(temp, target)
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(temp, target)
            .map_err(|e| CoreError::io("原子替换文件失败").with_detail(e.to_string()))
    }
}

/// 内容寻址附件发布不覆盖既有文件。硬链接在同一目录内原子生效，竞争失败者保留先完成的内容。
pub fn publish_immutable(temp: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        let _ = std::fs::remove_file(temp);
        return Ok(());
    }
    OpenOptions::new()
        .write(true)
        .open(temp)
        .and_then(|file| file.sync_all())
        .map_err(|e| CoreError::io("附件临时文件落盘失败").with_detail(e.to_string()))?;
    match std::fs::hard_link(temp, target) {
        Ok(()) => {
            std::fs::remove_file(temp)
                .map_err(|e| CoreError::io("清理附件临时文件失败").with_detail(e.to_string()))?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(error) => Err(CoreError::io("发布附件密文失败").with_detail(error.to_string())),
    }
}

pub fn tmp_for(target: &Path, tag: &str) -> PathBuf {
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    target.with_file_name(format!(".{name}.{tag}.tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::random_bytes;

    #[test]
    fn immutable_publish_never_overwrites_existing_content() {
        let root = std::env::temp_dir().join(format!("zhishi-fs-{}", hex::encode(random_bytes(8))));
        std::fs::create_dir_all(&root).expect("mkdir");
        let target = root.join("attachment.zsa");
        write_synced(&target, b"original").expect("original");
        let temp = root.join("new.tmp");
        write_synced(&temp, b"replacement").expect("temp");
        publish_immutable(&temp, &target).expect("publish");
        assert_eq!(std::fs::read(&target).expect("read"), b"original");
        assert!(!temp.exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
