use super::*;
use crate::crypto::{open, seal};
use crate::services::error::ErrorCode;
use crate::services::repository::{
    AttachmentLinkRow, AttachmentRecord, DatabaseCounts, DatabaseInspection, NewAttachment,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

const PASSWORD: &str = "correct horse battery staple zhishi";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MockDb {
    marker: String,
    inspection: DatabaseInspection,
}

struct MockState {
    attachments: Vec<AttachmentRecord>,
    backups: Vec<NewBackupRecord>,
}

struct MockRepository {
    key: Key,
    database: PathBuf,
    state: Mutex<MockState>,
    closed: AtomicBool,
}

impl MockRepository {
    fn new(database: &Path, key: Key, marker: &str) -> Self {
        let inspection = DatabaseInspection {
            schema_version: 1,
            integrity: "ok".into(),
            foreign_key_violations: 0,
            scope_orphans: 0,
            counts: DatabaseCounts {
                teachers: 1,
                classes: 1,
                students: 3,
                lessons: 1,
                attachments: 0,
            },
        };
        let db = MockDb {
            marker: marker.into(),
            inspection,
        };
        write_database(database, &key, &db).expect("seed mock database");
        Self {
            key,
            database: database.to_path_buf(),
            state: Mutex::new(MockState {
                attachments: Vec::new(),
                backups: Vec::new(),
            }),
            closed: AtomicBool::new(false),
        }
    }

    fn marker(&self) -> String {
        read_database(&self.database, &self.key)
            .expect("read current marker")
            .marker
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.database).expect("database bytes")
    }

    fn update_attachment_count(&self, count: usize) {
        let mut db = read_database(&self.database, &self.key).expect("read for count");
        db.inspection.counts.attachments = count as u64;
        write_database(&self.database, &self.key, &db).expect("write count");
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

impl Repository for MockRepository {
    fn attachment_by_id(&self, id: &str) -> Result<AttachmentRecord> {
        self.state
            .lock()
            .expect("state")
            .attachments
            .iter()
            .find(|record| record.id == id)
            .cloned()
            .ok_or_else(|| CoreError::not_found("attachment"))
    }

    fn put_attachment(&self, attachment: &NewAttachment) -> Result<(AttachmentRecord, bool)> {
        let record = AttachmentRecord {
            id: attachment.id.clone(),
            sha256: attachment.sha256.clone(),
            file_name: attachment.file_name.clone(),
            mime: attachment.mime.clone(),
            size_bytes: attachment.size_bytes,
            created_at: attachment.created_at.clone(),
        };
        let mut state = self.state.lock().expect("state");
        if let Some(existing) = state
            .attachments
            .iter()
            .find(|item| item.sha256 == record.sha256)
        {
            return Ok((existing.clone(), true));
        }
        state.attachments.push(record.clone());
        let count = state.attachments.len();
        drop(state);
        self.update_attachment_count(count);
        Ok((record, false))
    }

    fn attachments_for_backup(&self) -> Result<Vec<AttachmentRecord>> {
        Ok(self.state.lock().expect("state").attachments.clone())
    }

    fn link_attachment(
        &self,
        _attachment_id: &str,
        _link_type: &str,
        _link_id: &str,
    ) -> Result<String> {
        Ok(format!(
            "mock-link-{}",
            hex::encode(crate::crypto::random_bytes(8))
        ))
    }

    fn unlink_attachment(&self, _link_id: &str) -> Result<usize> {
        Ok(0)
    }

    fn attachments_linked_to(
        &self,
        _link_type: &str,
        _link_id: &str,
    ) -> Result<Vec<AttachmentRecord>> {
        Ok(Vec::new())
    }

    fn attachment_links(&self) -> Result<Vec<AttachmentLinkRow>> {
        Ok(Vec::new())
    }

    fn record_backup(&self, backup: &NewBackupRecord) -> Result<()> {
        self.state
            .lock()
            .expect("state")
            .backups
            .push(backup.clone());
        Ok(())
    }

    fn list_backups(&self) -> Result<Vec<BackupDto>> {
        Ok(self
            .state
            .lock()
            .expect("state")
            .backups
            .iter()
            .map(|backup| BackupDto {
                backup_id: backup.id.clone(),
                path: backup.path.clone(),
                kind: backup.kind,
                verified: true,
                size_bytes: backup.size_bytes,
                sha256: backup.sha256.clone(),
                created_at: backup.created_at.clone(),
                consistency: backup.consistency.clone(),
                missing: Vec::new(),
                encryption: backup.encryption.clone(),
            })
            .collect())
    }

    fn snapshot_database(&self, target: &Path, new_key: Option<&Key>) -> Result<()> {
        if self.is_closed() {
            return Err(CoreError::new(ErrorCode::DbBusy, "database closed"));
        }
        let db = read_database(&self.database, &self.key)?;
        write_database(target, new_key.unwrap_or(&self.key), &db)
    }

    fn inspect_database(&self, path: &Path, key: &Key) -> Result<DatabaseInspection> {
        if self.is_closed() {
            return Err(CoreError::new(ErrorCode::DbBusy, "database closed"));
        }
        Ok(read_database(path, key)?.inspection)
    }

    fn inspect_live_database(&self) -> Result<DatabaseInspection> {
        if self.is_closed() {
            return Err(CoreError::new(ErrorCode::DbBusy, "database closed"));
        }
        Ok(read_database(&self.database, &self.key)?.inspection)
    }

    fn rekey_database(&self, path: &Path, current_key: &Key, new_key: &Key) -> Result<()> {
        let db = read_database(path, current_key)?;
        write_database(path, new_key, &db)
    }

    fn close_for_restore(&self) -> Result<()> {
        self.closed.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn reopen_after_restore(&self) -> Result<()> {
        self.closed.store(false, Ordering::SeqCst);
        Ok(())
    }
}

fn write_database(path: &Path, key: &Key, db: &MockDb) -> Result<()> {
    let plain = serde_json::to_vec(db).expect("mock db json");
    let encrypted = seal(key, &plain)?;
    write_synced(path, &encrypted)
}

fn read_database(path: &Path, key: &Key) -> Result<MockDb> {
    let encrypted = std::fs::read(path)
        .map_err(|e| CoreError::io("read mock db").with_detail(e.to_string()))?;
    let plain = open(key, &encrypted).map_err(|_| CoreError::corrupt("wrong mock key"))?;
    serde_json::from_slice(&plain)
        .map_err(|e| CoreError::corrupt("invalid mock db").with_detail(e.to_string()))
}

struct Fixture {
    root: PathBuf,
    paths: DataPaths,
    keystore: Arc<KeyStore>,
    repository: Arc<MockRepository>,
    service: BackupService,
}

impl Fixture {
    fn new(name: &str, marker: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "zhishi-backup-{name}-{}",
            hex::encode(random_bytes(8))
        ));
        let paths = DataPaths::new(&root);
        std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
        let keystore = Arc::new(KeyStore::new(root.join("keys")));
        let key = keystore.database_key().expect("database key");
        let repository = Arc::new(MockRepository::new(&paths.database, key, marker));
        let service = BackupService::new(
            repository.clone(),
            keystore.clone(),
            paths.clone(),
            1,
            "0.1.0-test",
        );
        Self {
            root,
            paths,
            keystore,
            repository,
            service,
        }
    }

    fn add_attachment(&self, contents: &[u8], file_name: &str) -> AttachmentRecord {
        let sha256 = sha256_hex(contents);
        let encrypted = seal(
            &self.keystore.attachment_key().expect("attachment key"),
            contents,
        )
        .expect("encrypt attachment");
        write_synced(&self.paths.attachment_path(&sha256), &encrypted).expect("write attachment");
        let attachment = NewAttachment {
            id: random_id("att"),
            sha256,
            file_name: file_name.into(),
            mime: Some("application/octet-stream".into()),
            size_bytes: contents.len() as u64,
            created_at: iso8601_now(),
        };
        self.repository
            .put_attachment(&attachment)
            .expect("put attachment")
            .0
    }

    fn external_backup(&self) -> BackupCreateDto {
        self.service
            .create(BackupCreateRequest {
                kind: BackupKind::External,
                target_dir: Some(self.root.join("exports").to_string_lossy().into_owned()),
                password: Some(PASSWORD.into()),
            })
            .expect("external backup")
    }

    fn plan(&self, path: &str) -> RestorePlanDto {
        self.service
            .restore_plan(RestorePlanRequest {
                backup_path: path.into(),
            })
            .expect("restore plan")
    }

    fn run_request(&self, path: &str, token: &str, password: &str) -> RestoreRunRequest {
        RestoreRunRequest {
            backup_path: path.into(),
            password: Some(password.into()),
            plan_token: token.into(),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn external_backup_restores_across_device_keys_and_excludes_ai_key() {
    let source = Fixture::new("source", "device-A");
    source
        .keystore
        .set_ai_key("deepseek", "sk-source-must-not-be-exported")
        .expect("source AI key");
    let plain = b"attachment with student data \xe5\xbc\xa0\xe4\xb8\x89";
    let attachment = source.add_attachment(plain, "lesson.bin");
    let backup = source.external_backup();
    assert!(
        source
            .service
            .verify(BackupVerifyRequest {
                backup_path: backup.path.clone(),
                password: Some(PASSWORD.into()),
            })
            .expect("verify")
            .verified
    );
    let archive = std::fs::read(&backup.path).expect("archive bytes");
    assert!(!contains(&archive, b"sk-source-must-not-be-exported"));
    assert!(!contains(&archive, b"ai.deepseek.dpapi"));

    let target = Fixture::new("target", "device-B-old-data");
    target
        .keystore
        .set_ai_key("deepseek", "sk-old-target")
        .expect("target AI key");
    let plan = target.plan(&backup.path);
    let restored = target
        .service
        .restore(target.run_request(&backup.path, &plan.plan_token, PASSWORD))
        .expect("restore");
    assert!(restored.restored);
    assert!(restored.ai_key_reset_required);
    assert!(restored
        .pre_restore_backup
        .as_ref()
        .is_some_and(|path| Path::new(path).is_file()));
    assert_eq!(target.repository.marker(), "device-A");
    assert!(!target.repository.is_closed());
    assert!(target.keystore.ai_key("deepseek").is_err());

    let restored_path = target.paths.attachment_path(&attachment.sha256);
    let encrypted = std::fs::read(restored_path).expect("restored attachment");
    assert_eq!(
        open(
            &target.keystore.attachment_key().expect("target key"),
            &encrypted
        )
        .expect("decrypt"),
        plain
    );
}

#[test]
fn wrong_password_and_post_plan_tampering_keep_database_byte_identical() {
    let source = Fixture::new("negative-source", "A");
    source.add_attachment(b"payload", "a.bin");
    let backup = source.external_backup();
    let target = Fixture::new("negative-target", "B");

    let before = target.repository.bytes();
    let plan = target.plan(&backup.path);
    let error = target
        .service
        .restore(target.run_request(&backup.path, &plan.plan_token, "definitely wrong password"))
        .expect_err("wrong password must fail");
    assert_eq!(error.code, ErrorCode::Passphrase);
    assert_eq!(target.repository.bytes(), before);

    let plan = target.plan(&backup.path);
    let mut tampered = std::fs::read(&backup.path).expect("archive");
    let middle = tampered.len() / 2;
    tampered[middle] ^= 0xff;
    std::fs::write(&backup.path, tampered).expect("tamper archive");
    assert!(target
        .service
        .restore(target.run_request(&backup.path, &plan.plan_token, PASSWORD))
        .is_err());
    assert_eq!(target.repository.bytes(), before);
    assert_eq!(target.repository.marker(), "B");
}

#[test]
fn both_pre_commit_faults_preserve_original_database() {
    let source = Fixture::new("fault-source", "A");
    let attachment = source.add_attachment(b"fault attachment", "a.bin");
    let backup = source.external_backup();
    let target = Fixture::new("fault-target", "B");
    let before = target.repository.bytes();

    for fault in [RestoreFault::AfterRekey, RestoreFault::BeforeDatabaseCommit] {
        let plan = target.plan(&backup.path);
        assert!(target
            .service
            .restore_with_fault(
                target.run_request(&backup.path, &plan.plan_token, PASSWORD),
                fault
            )
            .is_err());
        assert_eq!(target.repository.bytes(), before);
        assert_eq!(target.repository.marker(), "B");
        assert!(!target.repository.is_closed());
    }
    // 第二个故障点允许留下内容寻址孤儿密文，但它不是已提交数据库的引用。
    let orphan = target.paths.attachment_path(&attachment.sha256);
    assert!(orphan.is_file());
    let encrypted = std::fs::read(orphan).expect("orphan");
    assert_eq!(
        open(&target.keystore.attachment_key().expect("key"), &encrypted).expect("open"),
        b"fault attachment"
    );
}

#[test]
fn missing_attachment_is_explicit_best_effort_and_restores_with_warning() {
    let source = Fixture::new("missing-source", "A");
    let attachment = source.add_attachment(b"will be missing", "missing.bin");
    std::fs::remove_file(source.paths.attachment_path(&attachment.sha256))
        .expect("remove source attachment");
    let backup = source.external_backup();
    let verified = source
        .service
        .verify(BackupVerifyRequest {
            backup_path: backup.path.clone(),
            password: Some(PASSWORD.into()),
        })
        .expect("best effort verify");
    assert_eq!(verified.consistency, "best-effort");
    assert_eq!(verified.warnings.len(), 1);

    let target = Fixture::new("missing-target", "B");
    let plan = target.plan(&backup.path);
    assert_eq!(plan.warnings.len(), 1);
    let restored = target
        .service
        .restore(target.run_request(&backup.path, &plan.plan_token, PASSWORD))
        .expect("restore best effort");
    assert_eq!(restored.warnings.len(), 1);
    assert!(!target.paths.attachment_path(&attachment.sha256).exists());
}

#[test]
fn weak_or_missing_external_password_is_rejected_before_backup() {
    let fixture = Fixture::new("password", "A");
    for password in [None, Some("short".to_owned())] {
        let result = fixture.service.create(BackupCreateRequest {
            kind: BackupKind::External,
            target_dir: None,
            password,
        });
        assert_eq!(
            result.expect_err("password must be rejected").code,
            ErrorCode::Validation
        );
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
