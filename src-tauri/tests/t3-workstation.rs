use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    ClassCreateRequest, SchoolUpsertRequest, TeacherUpdateRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::policy::{AccessPolicy, Action, LocalSessionPolicy};
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

#[test]
fn teacher_class_and_three_workspace_types_survive_database_reopen() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t3-workstation-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN)
        .try_into()
        .expect("32 byte database key");
    let db = Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh database");
    let repository = Arc::new(LocalRepository::new(db));
    let service = WorkstationService::new(repository.clone());
    let policy = LocalSessionPolicy::new(None);

    assert!(service.teacher().expect("empty teacher").is_none());
    assert_eq!(
        policy.ensure(Action::BusinessWrite).unwrap_err().code,
        ErrorCode::Forbidden
    );
    assert_eq!(
        service
            .create_class(ClassCreateRequest {
                academic_year_id: "missing".into(),
                name: "初三（1）班".into(),
                grade: "初三".into(),
                class_no: Some(1),
            })
            .unwrap_err()
            .code,
        ErrorCode::Forbidden
    );
    assert_eq!(
        service
            .update_teacher(TeacherUpdateRequest {
                name: Some("  ".into()),
                title: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    let teacher = service
        .update_teacher(TeacherUpdateRequest {
            name: Some("张老师".into()),
            title: Some("一级教师".into()),
        })
        .expect("create local teacher");
    policy
        .activate(teacher.id.clone())
        .expect("activate session");
    policy
        .ensure(Action::BusinessWrite)
        .expect("write after onboarding");

    let years = service.years().expect("initialized year");
    assert_eq!(years.len(), 1);
    assert!(years[0].is_current);
    let semesters = service.semesters(Some(&years[0].id)).expect("semesters");
    assert_eq!(semesters.len(), 2);
    assert_eq!(semesters.iter().filter(|item| item.is_current).count(), 1);

    service
        .upsert_school(SchoolUpsertRequest {
            id: None,
            name: "知师实验中学".into(),
            region: Some("本地测试".into()),
        })
        .expect("create school");
    let class = service
        .create_class(ClassCreateRequest {
            academic_year_id: years[0].id.clone(),
            name: "初三（2）班".into(),
            grade: "初三".into(),
            class_no: Some(2),
        })
        .expect("create class");
    assert_eq!(class.student_count, 0);
    assert_eq!(class.head_teacher_name, None);

    let duplicate = service
        .create_class(ClassCreateRequest {
            academic_year_id: years[0].id.clone(),
            name: "初三（2）班".into(),
            grade: "初三".into(),
            class_no: Some(2),
        })
        .unwrap_err();
    assert_eq!(duplicate.code, ErrorCode::Conflict);

    let workspaces = service.workspaces().expect("three workspace types");
    assert_eq!(workspaces.len(), 3);
    for scope in ["personal", "class", "school"] {
        assert!(workspaces.iter().any(|item| item.scope_type == scope));
    }

    let updated = service
        .update_teacher(TeacherUpdateRequest {
            name: None,
            title: Some("高级教师".into()),
        })
        .expect("partial teacher update");
    assert_eq!(updated.name, "张老师");
    assert_eq!(updated.title.as_deref(), Some("高级教师"));
    let cleared = service
        .update_teacher(TeacherUpdateRequest {
            name: None,
            title: Some("  ".into()),
        })
        .expect("clear optional title");
    assert_eq!(cleared.name, "张老师");
    assert_eq!(cleared.title, None);

    repository
        .close_for_restore()
        .expect("close before restart");
    drop(service);
    drop(repository);
    let reopened =
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen database");
    let reopened_repository = Arc::new(LocalRepository::new(reopened));
    let reopened_service = WorkstationService::new(reopened_repository.clone());
    assert_eq!(
        reopened_service.teacher().expect("teacher after restart"),
        Some(cleared)
    );
    assert_eq!(
        reopened_service
            .classes(None, false)
            .expect("classes after restart")[0]
            .id,
        class.id
    );
    assert_eq!(
        reopened_service
            .workspaces()
            .expect("workspaces after restart")
            .len(),
        3
    );

    reopened_repository
        .close_for_restore()
        .expect("close after restart");
    drop(reopened_service);
    drop(reopened_repository);
    std::fs::remove_dir_all(&root).expect("remove T3 fixture");
}
