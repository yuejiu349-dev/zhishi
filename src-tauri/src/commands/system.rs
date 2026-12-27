use crate::commands::error::{envelope, ApiResponse};
use crate::commands::state::CoreState;
use crate::services::contracts::AppInfo;
use tauri::State;

#[tauri::command]
pub fn app_info(state: State<'_, CoreState>) -> ApiResponse<AppInfo> {
    envelope(Ok(state.app_info.clone()))
}
