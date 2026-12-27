//! 原生文件选择对话框：只把用户选中的路径返回给前端，不读写任何文件。

use crate::commands::error::{envelope, ApiResponse};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePickRequest {
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilePickDto {
    /// 用户取消时为 null。
    pub path: Option<String>,
}

/// 对话框里的“常用资料”筛选组；另给一组“所有文件”，不限制可导入的类型。
const COMMON_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "ppt", "pptx", "xls", "xlsx", "txt", "md", "csv", "jpg", "jpeg", "png",
    "gif", "webp", "mp3", "mp4", "zip",
];

/// 弹出系统“打开文件”对话框。对话框在独立线程里运行，不阻塞界面线程。
#[tauri::command]
pub async fn dialog_pick_file(request: FilePickRequest) -> ApiResponse<FilePickDto> {
    let title = request
        .title
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "选择要导入的文件".to_owned());
    let picked = rfd::AsyncFileDialog::new()
        .add_filter("常用资料", COMMON_EXTENSIONS)
        .add_filter("所有文件", &["*"])
        .set_title(&title)
        .pick_file()
        .await;
    envelope(Ok(FilePickDto {
        path: picked.map(|file| file.path().to_string_lossy().into_owned()),
    }))
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSaveRequest {
    pub title: Option<String>,
    /// 建议的文件名，教师可在对话框里改。
    pub file_name: Option<String>,
}

/// 弹出系统“另存为”对话框，只返回目标路径；是否覆盖已有文件由系统对话框确认。
#[tauri::command]
pub async fn dialog_pick_save(request: FileSaveRequest) -> ApiResponse<FilePickDto> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(
        request
            .title
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "选择保存位置".to_owned()),
    );
    if let Some(name) = request.file_name.filter(|value| !value.trim().is_empty()) {
        dialog = dialog.set_file_name(&name);
    }
    let picked = dialog.save_file().await;
    envelope(Ok(FilePickDto {
        path: picked.map(|file| file.path().to_string_lossy().into_owned()),
    }))
}
