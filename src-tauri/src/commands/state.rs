use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::services::ai::AiProviderService;
use crate::services::attachment::AttachmentService;
use crate::services::backup::BackupService;
use crate::services::contracts::AppInfo;
use crate::services::lesson::LessonService;
use crate::services::policy::LocalSessionPolicy;
use crate::services::profile::ProfileService;
use crate::services::textbook::TextbookService;
use crate::services::workbench::WorkbenchService;
use crate::services::workstation::WorkstationService;
use crate::services::workspace::WorkspaceService;
use crate::services::DataPaths;
use std::sync::Arc;

/// Tauri 托管状态只暴露服务与策略；Repository 和 KeyStore 不泄漏到命令函数签名。
pub struct CoreState {
    pub(crate) app_info: AppInfo,
    pub(crate) policy: Arc<LocalSessionPolicy>,
    pub(crate) profile: Arc<ProfileService>,
    pub(crate) workstations: Arc<WorkstationService>,
    pub(crate) lessons: Arc<LessonService>,
    pub(crate) textbooks: Arc<TextbookService>,
    pub(crate) workspace: Arc<WorkspaceService>,
    pub(crate) workbench: Arc<WorkbenchService>,
    pub(crate) ai: Arc<AiProviderService>,
    pub(crate) attachments: Arc<AttachmentService>,
    pub(crate) backups: Arc<BackupService>,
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
        let policy = Arc::new(LocalSessionPolicy::new(self_teacher_id));
        Self {
            app_info,
            profile: Arc::new(ProfileService::new(
                repository.clone(),
                keystore.clone(),
                policy.clone(),
            )),
            policy,
            workstations: Arc::new(WorkstationService::new(repository.clone())),
            lessons: Arc::new(LessonService::new(repository.clone())),
            textbooks: Arc::new(TextbookService::new(repository.clone())),
            workspace: Arc::new(WorkspaceService::new(repository.clone())),
            workbench: Arc::new(WorkbenchService::new(repository.clone())),
            ai: Arc::new(AiProviderService::new(repository.clone(), keystore.clone())),
            attachments: Arc::new(AttachmentService::new(
                repository.clone(),
                keystore.clone(),
                paths.clone(),
            )),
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
