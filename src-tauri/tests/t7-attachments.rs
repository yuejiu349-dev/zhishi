use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::attachment::AttachmentService;
use zhishi_lib::services::contracts::{
    AttachmentLinkRequest, AttachmentLinkedRequest, AttachmentImportRequest,
    AttachmentUnlinkRequest, LessonCreateRequest, TeacherUpdateRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

struct Fixture {
    paths: DataPaths,
    key: [u8; DB_KEY_LEN],
    repository: Option<Arc<LocalRepository>>,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "zhishi-t7-attachments-{name}-{}",
            hex::encode(random_bytes(8))
        ));
        let paths = DataPaths::new(&root);
        std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
        let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
        let repository = Arc::new(LocalRepository::new(
            Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
        ));
        Self {
            paths,
            key,
            repository: Some(repository),
        }
    }

    fn repository(&self) -> Arc<LocalRepository> {
        self.repository.as_ref().expect("alive").clone()
    }

    fn close(mut self) -> (DataPaths, [u8; DB_KEY_LEN]) {
        self.repository
            .take()
            .expect("alive")
            .close_for_restore()
            .expect("close");
        (self.paths, self.key)
    }
}

fn write_source(dir: &std::path::Path, name: &str, bytes: &[u8]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write source file");
    path.to_string_lossy().into_owned()
}

#[test]
fn attachment_import_link_export_and_reopen() {
    let fixture = Fixture::new("main");
    let repository = fixture.repository();
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let attachments = AttachmentService::new(
        repository.clone(),
        Arc::new(zhishi_lib::keystore::KeyStore::new(fixture.paths.root.join("keys"))),
        fixture.paths.clone(),
    );

    // ---- 教师 + 教案作为链接目标 ----
    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("王老师".into()),
            title: None,
        })
        .expect("teacher");
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "氧气的实验室制法".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: None,
            textbook_id: None,
            chapter_id: None,
            semester_id: None,
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("lesson");

    // ---- 导入附件（真实明文 → AES-256-GCM 密文落盘）----
    let payload = b"ZHISHI T7 attachment payload \xe6\x95\x99\xe6\xa1\x88";
    let source_path = write_source(&fixture.paths.root, "courseware.bin", payload);
    let imported = attachments
        .import(AttachmentImportRequest {
            source_path,
            file_name: Some("课件.bin".into()),
            mime: Some("application/octet-stream".into()),
        })
        .expect("import");
    assert!(!imported.deduplicated);
    assert_eq!(imported.size_bytes, payload.len() as u64);
    let ciphertext_path = fixture.paths.attachment_path(&imported.sha256);
    let ciphertext = std::fs::read(&ciphertext_path).expect("ciphertext exists");
    assert_ne!(
        ciphertext, payload,
        "落盘内容必须是密文，不得是明文"
    );
    assert!(!std::fs::read(&ciphertext_path)
        .unwrap()
        .windows(payload.len())
        .any(|window| window == payload));

    // ---- link_type 白名单 ----
    assert_eq!(
        attachments
            .link(AttachmentLinkRequest {
                attachment_id: imported.id.clone(),
                link_type: "not-a-type".into(),
                link_id: lesson.id.clone(),
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        attachments
            .link(AttachmentLinkRequest {
                attachment_id: "att-missing".into(),
                link_type: "lesson".into(),
                link_id: lesson.id.clone(),
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // ---- 链接到教案 ----
    let link = attachments
        .link(AttachmentLinkRequest {
            attachment_id: imported.id.clone(),
            link_type: "lesson".into(),
            link_id: lesson.id.clone(),
        })
        .expect("link");
    assert!(!link.link_id.is_empty());

    // 重复链接 → UNIQUE(attachment_id,link_type,link_id) 冲突
    assert_eq!(
        attachments
            .link(AttachmentLinkRequest {
                attachment_id: imported.id.clone(),
                link_type: "lesson".into(),
                link_id: lesson.id.clone(),
            })
            .unwrap_err()
            .code,
        ErrorCode::Internal,
        "唯一约束冲突映射为 E_INTERNAL（数据库层兜底）"
    );

    // ---- 教案视角的附件列表 ----
    let linked = attachments
        .linked(AttachmentLinkedRequest {
            link_type: "lesson".into(),
            link_id: lesson.id.clone(),
        })
        .expect("linked list");
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].id, imported.id);
    assert_eq!(linked[0].file_name, "课件.bin");

    // ---- 导出还原：字节级一致 ----
    let export_target = fixture.paths.root.join("exported.bin");
    let exported = attachments
        .export(zhishi_lib::services::contracts::AttachmentExportRequest {
            attachment_id: imported.id.clone(),
            target_path: export_target.to_string_lossy().into_owned(),
        })
        .expect("export");
    assert_eq!(exported.sha256, imported.sha256);
    let restored = std::fs::read(&export_target).expect("exported bytes");
    assert_eq!(restored, payload, "导出明文必须与导入明文一致");

    // ---- 解链后列表为空 ----
    let removed = attachments
        .unlink(AttachmentUnlinkRequest {
            link_id: link.link_id.clone(),
        })
        .expect("unlink");
    assert_eq!(removed.removed, 1);
    assert!(attachments
        .linked(AttachmentLinkedRequest {
            link_type: "lesson".into(),
            link_id: lesson.id.clone(),
        })
        .expect("linked after unlink")
        .is_empty());
    assert_eq!(
        attachments
            .unlink(AttachmentUnlinkRequest {
                link_id: link.link_id,
            })
            .expect("unlink again")
            .removed,
        0
    );

    // ---- 关闭重开：附件元数据仍在，密文仍可解 ----
    let (paths, key) = fixture.close();
    drop(attachments);
    drop(lessons);
    drop(workstation);
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen"),
    ));
    let attachments = AttachmentService::new(
        repository.clone(),
        Arc::new(zhishi_lib::keystore::KeyStore::new(paths.root.join("keys"))),
        paths.clone(),
    );
    let relinked = attachments
        .link(AttachmentLinkRequest {
            attachment_id: imported.id.clone(),
            link_type: "lesson".into(),
            link_id: lesson.id.clone(),
        })
        .expect("link after reopen");
    assert!(!relinked.link_id.is_empty());
    let export_target2 = paths.root.join("exported2.bin");
    attachments
        .export(zhishi_lib::services::contracts::AttachmentExportRequest {
            attachment_id: imported.id.clone(),
            target_path: export_target2.to_string_lossy().into_owned(),
        })
        .expect("export after reopen");
    assert_eq!(
        std::fs::read(&export_target2).expect("bytes after reopen"),
        payload
    );

    repository.close_for_restore().expect("final close");
    std::fs::remove_dir_all(&paths.root).expect("remove T7 fixture");
}

#[test]
fn duplicate_import_deduplicates_by_content_hash() {
    let fixture = Fixture::new("dedup");
    let repository = fixture.repository();
    let attachments = AttachmentService::new(
        repository.clone(),
        Arc::new(zhishi_lib::keystore::KeyStore::new(fixture.paths.root.join("keys"))),
        fixture.paths.clone(),
    );

    let payload = b"identical content";
    let first_path = write_source(&fixture.paths.root, "a.bin", payload);
    let second_path = write_source(&fixture.paths.root, "b.bin", payload);

    let first = attachments
        .import(AttachmentImportRequest {
            source_path: first_path,
            file_name: Some("a.bin".into()),
            mime: None,
        })
        .expect("first import");
    let second = attachments
        .import(AttachmentImportRequest {
            source_path: second_path,
            file_name: Some("b.bin".into()),
            mime: None,
        })
        .expect("second import");
    assert!(second.deduplicated, "同内容第二次导入必须去重");
    assert_eq!(first.sha256, second.sha256);
    assert_eq!(first.id, second.id, "去重返回既有元数据行");

    repository.close_for_restore().expect("close");
    std::fs::remove_dir_all(&fixture.paths.root).expect("remove dedup fixture");
}
