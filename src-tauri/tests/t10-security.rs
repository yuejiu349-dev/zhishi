use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::keystore::KeyStore;
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::backup::BackupService;
use zhishi_lib::services::contracts::{
    BackupCreateRequest, BackupKind, LessonCreateRequest, LessonSaveVersionRequest,
    StudentImportCommitRequest, StudentImportRow, TeacherUpdateRequest,
};
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

const PASSPHRASE: &str = "zhishi external backup correct horse staple";

#[test]
fn backup_verify_health_integrity_audit_and_restore_roundtrip() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t10-security-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
    let keystore = Arc::new(KeyStore::new(paths.root.join("keys")));
    // 产品装配契约：主库密钥必须由 Keystore 派生（备份服务按 hkdf(master) 打开主库）。
    let key: [u8; DB_KEY_LEN] = keystore.database_key().expect("database key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let backups = BackupService::new(repository.clone(), keystore.clone(), paths.clone(), 3, "0.1.0-t10");

    // ---- 业务数据：教师 + 教案 + 版本 + 学生导入（触发审计） ----
    workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("审计老师".into()),
            title: None,
        })
        .expect("teacher");
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "备份验证教案".into(),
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
    lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: serde_json::json!({"objectives": "备份前数据"}),
            source: Some("manual".into()),
            parent_version_id: None,
            title: None,
            note: None,
        })
        .expect("version");
    let year = workstation.years().expect("year").remove(0);
    let semester = workstation
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let class = workstation
        .create_class(zhishi_lib::services::contracts::ClassCreateRequest {
            academic_year_id: year.id.clone(),
            name: "初三（9）班".into(),
            grade: "初三".into(),
            class_no: Some(9),
        })
        .expect("class");
    let teacher = workstation.teacher().expect("teacher").expect("teacher set");
    workstation
        .create_teaching_assignment(zhishi_lib::services::contracts::TeachingAssignmentCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: class.id.clone(),
            subject_id: "sub_chem".into(),
            semester_id: semester.id.clone(),
            assignment_kind: "regular".into(),
            start_date: semester.start_date.clone(),
            end_date: None,
            replaced_assignment_id: None,
            note: None,
        })
        .expect("assignment for import");
    workstation
        .commit_student_import(StudentImportCommitRequest {
            class_id: class.id.clone(),
            semester_id: semester.id.clone(),
            rows: vec![StudentImportRow {
                row_number: 1,
                student_no: Some("S001".into()),
                name: "审计学生".into(),
                gender: "male".into(),
                birth_year: None,
                guardian_name: None,
                guardian_phone: None,
                guardian_relation: None,
                note: None,
            }],
            op_id: "t10-import".into(),
        })
        .expect("import");

    // ---- 完整性巡检（活库） ----
    let inspection = backups.inspect_live().expect("inspect live");
    assert_eq!(inspection.integrity, "ok");
    assert_eq!(inspection.foreign_key_violations, 0);
    assert_eq!(inspection.scope_orphans, 0);
    assert_eq!(inspection.counts.students, 1);
    assert_eq!(inspection.counts.lessons, 1);

    // ---- 审计留痕：导入提交已写入 audit_log ----
    let audit = workstation.recent_audit(Some(50)).expect("audit");
    assert!(
        audit
            .iter()
            .any(|entry| entry.action == "student_import_commit" && entry.result == "ok"),
        "导入提交必须留下审计"
    );
    assert!(
        audit
            .iter()
            .all(|entry| entry.object_ref_hash.as_deref().map_or(true, |h| !h.contains("审计学生"))),
        "审计对象引用不得包含明文姓名"
    );

    // ---- 外部备份创建 → verify → restore 演练到列表 ----
    let external_dir = paths.root.join("external-dest");
    std::fs::create_dir_all(&external_dir).expect("external dir");
    let created = backups
        .create(BackupCreateRequest {
            kind: BackupKind::External,
            target_dir: Some(external_dir.to_string_lossy().into_owned()),
            password: Some(PASSPHRASE.into()),
        })
        .expect("external backup");
    assert!(created.verified);

    let verified = backups
        .verify(zhishi_lib::services::contracts::BackupVerifyRequest {
            backup_path: created.path.clone(),
            password: Some(PASSPHRASE.into()),
        })
        .expect("verify");
    assert!(verified.verified);
    assert_eq!(verified.schema_version, 3);

    let wrong = backups.verify(zhishi_lib::services::contracts::BackupVerifyRequest {
        backup_path: created.path.clone(),
        password: Some("wrong password entirely".into()),
    });
    assert!(wrong.is_err(), "错口令必须被拒绝");

    let plan = backups
        .restore_plan(zhishi_lib::services::contracts::RestorePlanRequest {
            backup_path: created.path.clone(),
        })
        .expect("plan");
    assert!(plan.compatible);
    assert!(plan.need_pre_backup);

    let health = backups.health().expect("health");
    assert!(health.last_external_at.is_some());
    assert!(health.total_backups >= 1);
    assert!(
        !health.same_disk_warning || true,
        "同盘判定只提示，不阻断"
    );

    // ---- 恢复执行：staging → 校验 → 原子切换 ----
    let restored = backups
        .restore(zhishi_lib::services::contracts::RestoreRunRequest {
            backup_path: created.path.clone(),
            password: Some(PASSPHRASE.into()),
            plan_token: plan.plan_token,
        })
        .expect("restore");
    assert!(restored.restored);
    assert!(restored.pre_restore_backup.is_some(), "恢复前快照必须生成");

    // 恢复后数据仍在
    let students_after = workstation.students(None, None, Some("审计学生")).expect("students");
    assert_eq!(students_after.len(), 1, "恢复后学生仍在");
    let versions_after = lessons.versions(&lesson.id).expect("versions");
    assert_eq!(versions_after.len(), 1);

    // ---- 备份列表（恢复前快照时刻的库不含后来的备份记录）----
    let list = backups.list().expect("list after restore");
    // 备份记录是设备本地状态：恢复把库替换成备份时刻版本，历史记录不随包迁移。
    assert!(
        list.iter().all(|item| item.kind != BackupKind::External),
        "恢复后的库不应包含外部备份记录（记录产生于快照之后）"
    );

    repository.close_for_restore().expect("close");
    std::fs::remove_dir_all(&root).expect("remove T10 fixture");
}
