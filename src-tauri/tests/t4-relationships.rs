use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    ClassCreateRequest, ClassRoleCreateRequest, ClassRoleUpdateRequest, TeacherUpdateRequest,
    TeachingAssignmentCreateRequest, TeachingAssignmentUpdateRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

#[test]
fn relationship_history_rules_survive_direct_writes_and_database_reopen() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t4-relationships-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN)
        .try_into()
        .expect("32 byte database key");
    let db = Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh database");
    let repository = Arc::new(LocalRepository::new(db));
    let service = WorkstationService::new(repository.clone());
    let teacher = service
        .update_teacher(TeacherUpdateRequest {
            name: Some("张老师".into()),
            title: None,
        })
        .expect("create teacher");
    let year = service.years().expect("year").remove(0);
    let semester = service
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let class = service
        .create_class(ClassCreateRequest {
            academic_year_id: year.id,
            name: "初三（3）班".into(),
            grade: "初三".into(),
            class_no: Some(3),
        })
        .expect("create class");
    assert!(service
        .subjects()
        .expect("subjects")
        .iter()
        .any(|item| item.id == "sub_chem" && item.name == "化学"));

    let teaching_request = |kind: &str, end_date: Option<String>| TeachingAssignmentCreateRequest {
        teacher_id: teacher.id.clone(),
        class_id: class.id.clone(),
        subject_id: "sub_chem".into(),
        semester_id: semester.id.clone(),
        assignment_kind: kind.into(),
        start_date: semester.start_date.clone(),
        end_date,
        replaced_assignment_id: None,
        note: None,
    };
    assert_eq!(
        service
            .create_teaching_assignment(teaching_request("temporary", None))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    let mut invalid_date = teaching_request("regular", None);
    invalid_date.start_date = "2026-02-30".into();
    assert_eq!(
        service
            .create_teaching_assignment(invalid_date)
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    let first_teaching = service
        .create_teaching_assignment(teaching_request("regular", None))
        .expect("create teaching relation");
    assert_eq!(
        service
            .create_teaching_assignment(teaching_request("regular", None))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let first_role = service
        .create_class_role(ClassRoleCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: class.id.clone(),
            semester_id: semester.id.clone(),
            role: "homeroom".into(),
            is_acting: false,
            start_date: semester.start_date.clone(),
            end_date: None,
        })
        .expect("create homeroom relation");
    assert_eq!(
        service
            .create_class_role(ClassRoleCreateRequest {
                teacher_id: teacher.id.clone(),
                class_id: class.id.clone(),
                semester_id: semester.id.clone(),
                role: "homeroom".into(),
                is_acting: false,
                start_date: semester.start_date.clone(),
                end_date: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        service
            .create_class_role(ClassRoleCreateRequest {
                teacher_id: teacher.id.clone(),
                class_id: class.id.clone(),
                semester_id: semester.id.clone(),
                role: "assistant_homeroom".into(),
                is_acting: true,
                start_date: semester.start_date.clone(),
                end_date: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    service
        .create_class_role(ClassRoleCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: class.id.clone(),
            semester_id: semester.id.clone(),
            role: "assistant_homeroom".into(),
            is_acting: true,
            start_date: semester.start_date.clone(),
            end_date: Some(semester.end_date.clone()),
        })
        .expect("acting role requires and accepts end date");

    let current_class = &service.classes(None, false).expect("class summary")[0];
    assert_eq!(current_class.head_teacher_name.as_deref(), Some("张老师"));
    assert_eq!(current_class.subject_teachers.len(), 1);
    assert_eq!(current_class.subject_teachers[0].subject_name, "化学");

    let noted = service
        .update_teaching_assignment(TeachingAssignmentUpdateRequest {
            id: first_teaching.id.clone(),
            end_date: None,
            status: None,
            note: Some("本学期化学任教".into()),
        })
        .expect("update note");
    assert_eq!(noted.note.as_deref(), Some("本学期化学任教"));
    assert_eq!(
        service
            .end_teaching_assignment(&first_teaching.id, "2020-01-01")
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    let ended_teaching = service
        .end_teaching_assignment(&first_teaching.id, &semester.end_date)
        .expect("end teaching");
    assert_eq!(ended_teaching.status, "ended");
    assert_eq!(
        ended_teaching.end_date.as_deref(),
        Some(semester.end_date.as_str())
    );
    assert_eq!(
        service
            .update_teaching_assignment(TeachingAssignmentUpdateRequest {
                id: first_teaching.id.clone(),
                end_date: None,
                status: Some("active".into()),
                note: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    service
        .end_class_role(&first_role.id, &semester.end_date)
        .expect("end homeroom");
    assert_eq!(
        service
            .update_class_role(ClassRoleUpdateRequest {
                id: first_role.id.clone(),
                end_date: None,
                status: Some("active".into()),
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let mut replacement = teaching_request("regular", None);
    replacement.replaced_assignment_id = Some(first_teaching.id.clone());
    let second_teaching = service
        .create_teaching_assignment(replacement)
        .expect("new row replaces ended relation");
    let second_role = service
        .create_class_role(ClassRoleCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: class.id.clone(),
            semester_id: semester.id.clone(),
            role: "homeroom".into(),
            is_acting: false,
            start_date: semester.start_date.clone(),
            end_date: None,
        })
        .expect("new homeroom after ended relation");
    assert_eq!(
        service
            .void_teaching_assignment(&second_teaching.id, "错了")
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    service
        .void_teaching_assignment(&second_teaching.id, "班级选择错误")
        .expect("void incorrect teaching row");
    service
        .void_class_role(&second_role.id, "重复录入关系")
        .expect("void incorrect role row");
    let corrected_class = &service.classes(None, false).expect("corrected summary")[0];
    assert_eq!(corrected_class.head_teacher_name, None);
    assert!(corrected_class.subject_teachers.is_empty());

    let direct =
        rusqlite::Connection::open(&paths.database).expect("direct verification connection");
    direct
        .pragma_update(None, "key", format!("x'{}'", hex::encode(key)))
        .expect("key direct connection");
    direct
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .expect("verify direct key");
    direct
        .pragma_update(None, "foreign_keys", true)
        .expect("direct foreign keys");
    let delete_teaching = direct
        .execute(
            "DELETE FROM teaching_assignments WHERE id=?1",
            [&first_teaching.id],
        )
        .unwrap_err()
        .to_string();
    assert!(delete_teaching.contains("禁止物理删除"));
    let delete_role = direct
        .execute(
            "DELETE FROM class_management_roles WHERE id=?1",
            [&first_role.id],
        )
        .unwrap_err()
        .to_string();
    assert!(delete_role.contains("禁止物理删除"));
    let rewrite = direct
        .execute(
            "UPDATE teaching_assignments SET start_date=?2 WHERE id=?1",
            (&first_teaching.id, &semester.end_date),
        )
        .unwrap_err()
        .to_string();
    assert!(rewrite.contains("不可改写身份列"));
    let unvoid = direct
        .execute(
            "UPDATE class_management_roles SET voided_at=NULL WHERE id=?1",
            [&second_role.id],
        )
        .unwrap_err()
        .to_string();
    assert!(unvoid.contains("终态"));
    drop(direct);

    repository.close_for_restore().expect("close before reopen");
    drop(service);
    drop(repository);
    let reopened = Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen");
    let reopened_repository = Arc::new(LocalRepository::new(reopened));
    let reopened_service = WorkstationService::new(reopened_repository.clone());
    let teaching = reopened_service
        .teaching_assignments(Some(&class.id), Some(&teacher.id), Some(&semester.id))
        .expect("teaching history after reopen");
    assert_eq!(teaching.len(), 2);
    assert!(teaching.iter().any(|item| item.status == "ended"));
    assert!(teaching
        .iter()
        .any(|item| item.void_reason.as_deref() == Some("班级选择错误")));
    let roles = reopened_service
        .class_roles(Some(&class.id), Some(&semester.id))
        .expect("role history after reopen");
    assert_eq!(roles.len(), 3);
    assert!(roles.iter().any(|item| item.status == "ended"));
    assert!(roles
        .iter()
        .any(|item| item.void_reason.as_deref() == Some("重复录入关系")));

    reopened_repository
        .close_for_restore()
        .expect("final close");
    drop(reopened_service);
    drop(reopened_repository);
    std::fs::remove_dir_all(&root).expect("remove T4 fixture");
}
