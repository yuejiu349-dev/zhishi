pub mod commands;
pub mod crypto;
pub mod db;
pub mod keystore;
pub mod repositories;
pub mod services;

use crate::commands::CoreState;
use crate::db::{snapshot_database_file, Db};
use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::services::contracts::AppInfo;
use crate::services::DataPaths;
use std::sync::Arc;
use tauri::{App, Manager};

fn build_core_state(app: &App) -> Result<CoreState, String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("无法确定本机数据目录：{error}"))?;
    let paths = DataPaths::new(root);
    for directory in [&paths.attachments, &paths.backups, &paths.staging] {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("创建本机数据目录失败：{error}"))?;
    }

    let keystore = Arc::new(KeyStore::new(paths.root.join("keys")));
    let database_key = keystore
        .database_key()
        .map_err(|error| format!("初始化设备密钥失败：{}", error.message))?;
    let backup_dir = paths.backups.join("pre_upgrade");
    let source_database = paths.database.clone();
    let db = Db::open_with_backup(&paths.database, &database_key, |version| {
        let target = backup_dir.join(format!(
            "zhishi-v{version}-{}.db",
            hex::encode(crypto::random_bytes(8))
        ));
        snapshot_database_file(&source_database, &database_key, &target, None)
    })
    .map_err(|error| format!("初始化本地数据中心失败：{error}"))?;

    let repository = Arc::new(LocalRepository::new(db));
    let schema_version = repository
        .schema_version()
        .map_err(|error| format!("读取数据库版本失败：{}", error.message))?;
    let self_teacher_id = repository
        .self_teacher_id()
        .map_err(|error| format!("读取本地教师身份失败：{}", error.message))?;
    let app_info = AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        schema_version,
        data_dir: paths.root.join("data").to_string_lossy().into_owned(),
        encrypted: true,
    };
    Ok(CoreState::new(
        repository,
        keystore,
        paths,
        schema_version,
        env!("CARGO_PKG_VERSION"),
        self_teacher_id,
        app_info,
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = build_core_state(app)
                .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(register_core_commands!())
        .run(tauri::generate_context!())
        .expect("error while running ZHISHI");
}
