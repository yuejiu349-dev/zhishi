use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::keystore::KeyStore;
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::backup::BackupService;
use zhishi_lib::services::contracts::{
    AdminTaskUpsertRequest, ClassCreateRequest, GrowthLogAddRequest, ObservationUpsertRequest,
    OpenLessonChildRequest, OpenLessonStatusRequest, OpenLessonUpsertRequest,
    ReflectionUpsertRequest, TeacherUpdateRequest, TeachingAssignmentCreateRequest,
};
use zhishi_lib::services::DataPaths;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::workspace::WorkspaceService;

const PASSPHRASE: &str = "unused in this fixture";

#[allow(dead_code)]
fn _keep_passphrase_reference() -> &'static str {
    PASSPHRASE
}

fn content() -> serde_json::Value {
    serde_json::json!({"text": "记录内容"})
}

#[test]
fn admin_openlesson_growth_lifecycle() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t11-workspace-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
    let keystore = Arc::new(KeyStore::new(paths.root.join("keys")));
    let key: [u8; DB_KEY_LEN] = keystore.database_key().expect("database key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let workstation = WorkstationService::new(repository.clone());
    let workspace = WorkspaceService::new(repository.clone());
    let _backups = BackupService::new(repository.clone(), keystore.clone(), paths.clone(), 2, "0.1.0-t11");

    // ---- 教师与班级（class 空间准入用）----
    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("工作台老师".into()),
            title: None,
        })
        .expect("teacher");
    let year = workstation.years().expect("year").remove(0);
    let semester = workstation
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let class = workstation
        .create_class(ClassCreateRequest {
            academic_year_id: year.id.clone(),
            name: "初三（8）班".into(),
            grade: "初三".into(),
            class_no: Some(8),
        })
        .expect("class");
    workstation
        .create_teaching_assignment(TeachingAssignmentCreateRequest {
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
        .expect("assignment");

    // ---- 行政事务：类型种子 + 创建 + 推进 + 归档 + 恢复 ----
    let types = workspace.admin_types().expect("admin types");
    assert_eq!(types.len(), 4, "内置四类行政任务");
    let grading = types.iter().find(|t| t.name == "批改与成绩").expect("grading type");

    let task = workspace
        .upsert_admin_task(AdminTaskUpsertRequest {
            id: None,
            type_id: grading.id.clone(),
            scope_type: Some("class".into()),
            scope_id: Some(class.id.clone()),
            title: "月考成绩录入".into(),
            description: None,
            due_at: Some("2026-12-05".into()),
            remind_at: None,
            status: Some("todo".into()),
            priority: Some(3),
            assignee_teacher_id: None,
            related_class_id: Some(class.id.clone()),
            related_student_id: None,
            source_ref: None,
        })
        .expect("create task");
    assert_eq!(task.status, "todo");
    assert_eq!(task.type_name, "批改与成绩");

    let doing = workspace
        .upsert_admin_task(AdminTaskUpsertRequest {
            id: Some(task.id.clone()),
            type_id: grading.id.clone(),
            title: "月考成绩录入".into(),
            status: Some("doing".into()),
            ..AdminTaskUpsertRequest::default()
        })
        .expect("update task");
    assert_eq!(doing.status, "doing");
    assert!(doing.row_version > task.row_version);

    let listed = workspace
        .admin_tasks(zhishi_lib::services::contracts::AdminTaskListRequest::default())
        .expect("list tasks");
    assert_eq!(listed.len(), 1);

    let archived = workspace
        .archive_admin_tasks(zhishi_lib::services::contracts::AdminArchiveRequest {
            ids: vec![task.id.clone()],
        })
        .expect("archive");
    assert_eq!(archived.archived, 1);
    let mut updated = AdminTaskUpsertRequest::default();
    updated.id = Some(task.id.clone());
    updated.type_id = grading.id.clone();
    updated.title = "篡改归档任务".into();
    assert!(
        workspace.upsert_admin_task(updated).is_err(),
        "归档后的任务必须只读"
    );
    let restored = workspace
        .restore_admin_task(zhishi_lib::services::contracts::AdminRestoreRequest {
            id: task.id.clone(),
        })
        .expect("restore");
    assert_eq!(restored.restored, 1);

    // ---- 公开课：创建 → 生命周期推进 → 评课 → 反思版本追加 ----
    let case = workspace
        .upsert_open_lesson(OpenLessonUpsertRequest {
            id: None,
            title: "氧气的性质（区级公开课）".into(),
            subject_id: "sub_chem".into(),
            scope_type: Some("class".into()),
            scope_id: Some(class.id.clone()),
            class_id: Some(class.id.clone()),
            lesson_date: Some("2026-12-10".into()),
            location: Some("录播教室".into()),
            lesson_type: Some("district".into()),
            ..OpenLessonUpsertRequest::default()
        })
        .expect("create open lesson");
    assert_eq!(case.status, "draft");
    assert_eq!(case.lesson_type, "district");

    // 非法状态跳转被拒
    assert!(
        workspace
            .update_open_lesson_status(OpenLessonStatusRequest {
                id: case.id.clone(),
                status: "reviewed".into(),
            })
            .is_err(),
        "draft 不能直接跳到 reviewed"
    );
    workspace
        .update_open_lesson_status(OpenLessonStatusRequest {
            id: case.id.clone(),
            status: "preparing".into(),
        })
        .expect("to preparing");
    workspace
        .update_open_lesson_status(OpenLessonStatusRequest {
            id: case.id.clone(),
            status: "taught".into(),
        })
        .expect("to taught");

    let observation = workspace
        .add_open_lesson_observation(
            OpenLessonChildRequest {
                open_lesson_id: case.id.clone(),
            },
            ObservationUpsertRequest {
                observer_name: "教研员王老师".into(),
                observer_org: Some("区教研室".into()),
                score: Some(serde_json::json!({"overall": 92})),
                comments: "实验环节设计合理，学生参与度高".into(),
                observed_at: None,
            },
        )
        .expect("observation");
    assert_eq!(
        observation.score.get("overall").and_then(|v| v.as_i64()),
        Some(92)
    );

    workspace
        .save_open_lesson_reflection(
            OpenLessonChildRequest {
                open_lesson_id: case.id.clone(),
            },
            ReflectionUpsertRequest {
                stage: "pre".into(),
                content: "课前：重点放在氧气化学性质".into(),
            },
        )
        .expect("pre reflection");
    let post1 = workspace
        .save_open_lesson_reflection(
            OpenLessonChildRequest {
                open_lesson_id: case.id.clone(),
            },
            ReflectionUpsertRequest {
                stage: "post".into(),
                content: "课后：实验用时偏长，下次压缩导入".into(),
            },
        )
        .expect("post reflection v1");
    let post2 = workspace
        .save_open_lesson_reflection(
            OpenLessonChildRequest {
                open_lesson_id: case.id.clone(),
            },
            ReflectionUpsertRequest {
                stage: "post".into(),
                content: "课后补充：学生分组建议两人一组".into(),
            },
        )
        .expect("post reflection v2");
    assert_eq!(post1.version_no, 1);
    assert_eq!(post2.version_no, 2);
    let reflections = workspace
        .open_lesson_reflections(OpenLessonChildRequest {
            open_lesson_id: case.id.clone(),
        })
        .expect("reflections");
    assert_eq!(reflections.len(), 3, "pre 1 + post 2");

    workspace
        .update_open_lesson_status(OpenLessonStatusRequest {
            id: case.id.clone(),
            status: "reviewed".into(),
        })
        .expect("to reviewed");

    // ---- 成长记录：写入 + 列表 ----
    let entry = workspace
        .add_growth_log(GrowthLogAddRequest {
            kind: "milestone".into(),
            title: "第一次区级公开课完成".into(),
            detail: Some(content()),
        })
        .expect("growth log");
    assert_eq!(entry.kind, "milestone");
    let bad_kind = workspace
        .add_growth_log(GrowthLogAddRequest {
            kind: "bogus".into(),
            title: "非法类型".into(),
            detail: None,
        })
        .unwrap_err();
    assert_eq!(bad_kind.code, zhishi_lib::services::error::ErrorCode::Validation);
    let log = workspace
        .growth_log(zhishi_lib::services::contracts::GrowthLogListRequest::default())
        .expect("growth list");
    assert!(log.iter().any(|item| item.id == entry.id));

    // ---- 关闭重开持久性 ----
    repository.close_for_restore().expect("close");
    drop(workspace);
    drop(workstation);
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen"),
    ));
    let workspace = WorkspaceService::new(repository.clone());
    let tasks = workspace
        .admin_tasks(zhishi_lib::services::contracts::AdminTaskListRequest {
            include_archived: Some(true),
            ..zhishi_lib::services::contracts::AdminTaskListRequest::default()
        })
        .expect("tasks after reopen");
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].status, "doing");
    let lessons = workspace
        .open_lessons(zhishi_lib::services::contracts::OpenLessonListRequest::default())
        .expect("lessons after reopen");
    assert_eq!(lessons.len(), 1);
    assert_eq!(lessons[0].status, "reviewed");
    let reflections = workspace
        .open_lesson_reflections(OpenLessonChildRequest {
            open_lesson_id: case.id.clone(),
        })
        .expect("reflections after reopen");
    assert_eq!(reflections.len(), 3);
    let log = workspace
        .growth_log(zhishi_lib::services::contracts::GrowthLogListRequest::default())
        .expect("log after reopen");
    assert_eq!(log.len(), 1);

    repository.close_for_restore().expect("final close");
    std::fs::remove_dir_all(&root).expect("remove workspace fixture");
}
