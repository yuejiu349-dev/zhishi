use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::services::ai::AiService;
use crate::services::attachment::AttachmentService;
use crate::services::backup::BackupService;
use crate::services::contracts::AppInfo;
use crate::services::lesson::LessonService;
use crate::services::library::LibraryService;
use crate::services::schedule::ScheduleService;
use crate::services::policy::LocalSessionPolicy;
use crate::services::workstation::WorkstationService;
use crate::services::workspace::WorkspaceService;
use crate::services::DataPaths;
use std::sync::Arc;

/// Tauri 托管状态只暴露服务与策略；Repository 和 KeyStore 不泄漏到命令函数签名。
pub struct CoreState {
    pub(crate) app_info: AppInfo,
    pub(crate) policy: Arc<LocalSessionPolicy>,
    pub(crate) workstations: Arc<WorkstationService>,
    pub(crate) lessons: Arc<LessonService>,
    pub(crate) workspace: Arc<WorkspaceService>,
    pub(crate) attachments: Arc<AttachmentService>,
    pub(crate) backups: Arc<BackupService>,
    pub(crate) schedule: Arc<ScheduleService>,
    pub(crate) library: Arc<LibraryService>,
    pub(crate) ai: Arc<AiService>,
}

impl CoreState {
    pub fn new(
        repository: Arc<LocalRepository>,
        keystore: Arc<KeyStore>,
        paths: DataPaths,
        current_schema_version: u32,
        app_version: impl Into<String>,
        self_teacher_id: Option<String>,
        app_info: AppInfo,
    ) -> Self {
        Self {
            app_info,
            policy: Arc::new(LocalSessionPolicy::new(self_teacher_id)),
            workstations: Arc::new(WorkstationService::new(repository.clone())),
            lessons: Arc::new(LessonService::new(repository.clone())),
            workspace: Arc::new(WorkspaceService::new(repository.clone())),
            attachments: Arc::new(AttachmentService::new(
                repository.clone(),
                keystore.clone(),
                paths.clone(),
            )),
            schedule: Arc::new(ScheduleService::new(repository.clone())),
            library: Arc::new(LibraryService::new(repository.clone())),
            ai: Arc::new(AiService::new(repository.clone(), keystore.clone())),
            backups: Arc::new(BackupService::new(
                repository,
                keystore,
                paths,
                current_schema_version,
                app_version,
            )),
        }
    }
}
