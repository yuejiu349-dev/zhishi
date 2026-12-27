use rusqlite::params;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::Db;
use zhishi_lib::keystore::KeyStore;
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::attachment::AttachmentService;
use zhishi_lib::services::backup::BackupService;
use zhishi_lib::services::contracts::{
    AttachmentExportRequest, AttachmentImportRequest, BackupCreateRequest, BackupKind,
    RestorePlanRequest, RestoreRunRequest,
};
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::DataPaths;

const PASSWORD: &str = "correct horse battery staple zhishi";
const PLAIN: &[u8] = b"local repository and encrypted attachment roundtrip";

struct Fixture {
    root: PathBuf,
    paths: DataPaths,
    keystore: Arc<KeyStore>,
    repository: Arc<LocalRepository>,
    attachments: AttachmentService,
    backups: BackupService,
}

impl Fixture {
    fn new(label: &str, seed_teacher: bool) -> Self {
        let root = std::env::temp_dir().join(format!(
            "zhishi-local-core-{label}-{}",
            hex::encode(random_bytes(8))
        ));
        let paths = DataPaths::new(&root);
        std::fs::create_dir_all(&paths.attachments).expect("attachments directory");
        let keystore = Arc::new(KeyStore::new(root.join("keys")));
        let key = keystore.database_key().expect("database key");
        let db = Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open database");
        if seed_teacher {
            db.write(|tx| {
                tx.execute(
                    "INSERT INTO teachers
                       (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at)
                     VALUES ('teacher-local','本地教师',NULL,NULL,NULL,'active',NULL,?1,?1,NULL)",
                    params!["2026-11-25T00:00:00Z"],
                )?;
                Ok(())
            })
            .expect("seed teacher");
        }
        let repository = Arc::new(LocalRepository::new(db));
        let attachments =
            AttachmentService::new(repository.clone(), keystore.clone(), paths.clone());
        let backups = BackupService::new(
            repository.clone(),
            keystore.clone(),
            paths.clone(),
            2,
            "0.1.0-test",
        );
        Self {
            root,
            paths,
            keystore,
            repository,
            attachments,
            backups,
        }
    }

    fn database_path(&self) -> &Path {
        &self.paths.database
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.repository.close_for_restore();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn real_repository_backup_and_restore_survive_device_key_change() {
    let source = Fixture::new("source", true);
    let input = source.root.join("input.bin");
    std::fs::write(&input, PLAIN).expect("write input");
    let imported = source
        .attachments
        .import(AttachmentImportRequest {
            source_path: input.to_string_lossy().into_owned(),
            file_name: Some("lesson.bin".into()),
            mime: Some("application/octet-stream".into()),
        })
        .expect("import attachment");
    let duplicate = source
        .attachments
        .import(AttachmentImportRequest {
            source_path: input.to_string_lossy().into_owned(),
            file_name: Some("duplicate.bin".into()),
            mime: None,
        })
        .expect("deduplicate attachment");
    assert!(duplicate.deduplicated);
    assert_eq!(duplicate.id, imported.id);

    let backup = source
        .backups
        .create(BackupCreateRequest {
            kind: BackupKind::External,
            target_dir: Some(source.root.join("exports").to_string_lossy().into_owned()),
            password: Some(PASSWORD.into()),
        })
        .expect("create external backup");
    assert!(backup.verified);

    let target = Fixture::new("target", false);
    let before = std::fs::read(target.database_path()).expect("target database before restore");
    let rejected_plan = target
        .backups
        .restore_plan(RestorePlanRequest {
            backup_path: backup.path.clone(),
        })
        .expect("plan for wrong password");
    assert!(target
        .backups
        .restore(RestoreRunRequest {
            backup_path: backup.path.clone(),
            password: Some("definitely wrong password".into()),
            plan_token: rejected_plan.plan_token,
        })
        .is_err());
    assert_eq!(
        std::fs::read(target.database_path()).expect("target after rejected restore"),
        before
    );

    let plan = target
        .backups
        .restore_plan(RestorePlanRequest {
            backup_path: backup.path.clone(),
        })
        .expect("restore plan");
    let restored = target
        .backups
        .restore(RestoreRunRequest {
            backup_path: backup.path.clone(),
            password: Some(PASSWORD.into()),
            plan_token: plan.plan_token,
        })
        .expect("restore");
    assert!(restored.restored);

    let inspection = target
        .repository
        .inspect_database(
            target.database_path(),
            &target.keystore.database_key().expect("target key"),
        )
        .expect("inspect restored database");
    assert_eq!(inspection.schema_version, 3);
    assert_eq!(inspection.counts.teachers, 1);
    assert_eq!(inspection.counts.attachments, 1);

    let output = target.root.join("restored.bin");
    target
        .attachments
        .export(AttachmentExportRequest {
            attachment_id: imported.id,
            target_path: output.to_string_lossy().into_owned(),
        })
        .expect("export restored attachment");
    assert_eq!(
        std::fs::read(output).expect("read restored attachment"),
        PLAIN
    );
}
