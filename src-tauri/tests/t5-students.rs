use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    ClassCreateRequest, StudentImportCommitRequest, StudentUpdateRequest, TeacherUpdateRequest,
    TeachingAssignmentCreateRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

#[test]
fn student_import_undo_move_graduate_and_scope_survive_reopen() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t5-students-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let service = WorkstationService::new(repository.clone());
    let teacher = service
        .update_teacher(TeacherUpdateRequest {
            name: Some("张老师".into()),
            title: None,
        })
        .expect("teacher");
    let year = service.years().expect("year").remove(0);
    let semester = service
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let make_class = |name: &str, number: i64| ClassCreateRequest {
        academic_year_id: year.id.clone(),
        name: name.into(),
        grade: "初三".into(),
        class_no: Some(number),
    };
    let first = service
        .create_class(make_class("初三（1）班", 1))
        .expect("first class");
    let second = service
        .create_class(make_class("初三（2）班", 2))
        .expect("second class");
    let unrelated = service
        .create_class(make_class("初三（3）班", 3))
        .expect("unrelated class");
    for class in [&first, &second] {
        service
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
            .expect("class scope");
    }

    let raw = "学号,姓名,性别,出生年份,家长电话,备注\n001,张三,男,2011,13800000000,含,逗号\n002,李四,女,2012,,\n001,重复行,男,2011,,\n003,,男,2012,,";
    let preview = service
        .preview_student_import(&first.id, &semester.id, raw)
        .expect("preview");
    assert_eq!(preview.parsed.len(), 2);
    assert_eq!(preview.duplicates.len(), 1);
    assert_eq!(preview.invalid.len(), 1);
    assert!(service
        .students(None, None, None)
        .expect("preview is read only")
        .is_empty());
    assert_eq!(
        service
            .preview_student_import(&unrelated.id, &semester.id, "001,张三")
            .unwrap_err()
            .code,
        ErrorCode::ScopeDenied
    );

    let import = StudentImportCommitRequest {
        class_id: first.id.clone(),
        semester_id: semester.id.clone(),
        rows: preview.parsed.clone(),
        op_id: "t5-import-main".into(),
    };
    let result = service.commit_student_import(import).expect("commit");
    assert_eq!((result.created, result.updated, result.skipped), (2, 0, 0));
    let repeated = service
        .commit_student_import(StudentImportCommitRequest {
            class_id: first.id.clone(),
            semester_id: semester.id.clone(),
            rows: preview.parsed.clone(),
            op_id: "t5-import-main".into(),
        })
        .expect("idempotent retry");
    assert_eq!(repeated, result);
    assert_eq!(
        service
            .students(None, None, None)
            .expect("two students")
            .len(),
        2
    );

    let zhang = service
        .students(Some(&first.id), Some(&semester.id), Some("张三"))
        .expect("find zhang")
        .remove(0);
    service
        .update_student(StudentUpdateRequest {
            id: zhang.id.clone(),
            student_no: None,
            name: None,
            gender: None,
            birth_year: None,
            guardian_name: None,
            guardian_phone: None,
            guardian_relation: None,
            note: Some("导入后的后续编辑".into()),
        })
        .expect("later edit");
    assert_eq!(
        service
            .undo_student_import("t5-import-main")
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        service
            .students(None, None, None)
            .expect("rollback undo")
            .len(),
        2
    );

    let li = service
        .students(Some(&first.id), Some(&semester.id), Some("李四"))
        .expect("find li")
        .remove(0);
    let mut updated_row = preview
        .parsed
        .iter()
        .find(|row| row.student_no.as_deref() == Some("002"))
        .unwrap()
        .clone();
    updated_row.guardian_phone = Some("13900000000".into());
    let update_result = service
        .commit_student_import(StudentImportCommitRequest {
            class_id: first.id.clone(),
            semester_id: semester.id.clone(),
            rows: vec![updated_row.clone()],
            op_id: "t5-import-update".into(),
        })
        .expect("update existing");
    assert_eq!((update_result.created, update_result.updated), (0, 1));
    assert_eq!(
        service
            .students(None, None, Some("李四"))
            .expect("updated phone")[0]
            .guardian_phone
            .as_deref(),
        Some("13900000000")
    );
    assert_eq!(
        service
            .undo_student_import("t5-import-update")
            .expect("undo update"),
        1
    );
    assert_eq!(
        service
            .students(None, None, Some("李四"))
            .expect("restored phone")[0]
            .guardian_phone,
        None
    );

    let extra_row = zhishi_lib::services::contracts::StudentImportRow {
        row_number: 2,
        student_no: Some("004".into()),
        name: "王五".into(),
        gender: "unknown".into(),
        birth_year: None,
        guardian_name: None,
        guardian_phone: None,
        guardian_relation: None,
        note: None,
    };
    service
        .commit_student_import(StudentImportCommitRequest {
            class_id: first.id.clone(),
            semester_id: semester.id.clone(),
            rows: vec![extra_row],
            op_id: "t5-import-extra".into(),
        })
        .expect("create extra");
    assert_eq!(
        service
            .undo_student_import("t5-import-extra")
            .expect("undo create"),
        1
    );
    assert!(service
        .students(None, None, Some("王五"))
        .expect("deleted after undo")
        .is_empty());

    let other_class_preview = service
        .preview_student_import(&second.id, &semester.id, "学号,姓名\n002,李四")
        .expect("other class duplicate");
    assert!(other_class_preview.parsed.is_empty());
    assert_eq!(other_class_preview.duplicates[0].disposition, "skipped");

    let moved = service
        .move_student(&zhang.id, &second.id, &semester.id, "学校统一调班")
        .expect("move student");
    assert!(!moved.history_id.is_empty());
    let moved_student = service
        .students(Some(&second.id), Some(&semester.id), Some("张三"))
        .expect("target class student")
        .remove(0);
    assert_eq!(
        moved_student.current_class_id.as_deref(),
        Some(second.id.as_str())
    );
    assert_eq!(moved_student.history.len(), 2);
    assert_eq!(moved_student.history[1].class_id, first.id);
    assert_eq!(moved_student.history[1].reason, "transfer_out");
    assert_eq!(moved_student.history[0].reason, "transfer_in");
    assert_eq!(
        service
            .move_student(&zhang.id, &second.id, &semester.id, "重复转入本班")
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let direct = rusqlite::Connection::open(&paths.database).expect("direct connection");
    direct
        .pragma_update(None, "key", format!("x'{}'", hex::encode(key)))
        .expect("direct key");
    direct
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .expect("verify key");
    let delete_error = direct
        .execute(
            "DELETE FROM student_class_history WHERE id=?1",
            [&moved.history_id],
        )
        .unwrap_err()
        .to_string();
    assert!(delete_error.contains("append-only"));
    drop(direct);

    assert_eq!(
        service
            .graduate_students(&second.id, &semester.id)
            .expect("graduate"),
        1
    );
    let graduated = service
        .students(Some(&second.id), Some(&semester.id), Some("张三"))
        .expect("graduated history remains listed")
        .remove(0);
    assert_eq!(graduated.enrolled_status, "graduated");
    assert_eq!(graduated.current_class_id, None);
    assert!(graduated
        .history
        .iter()
        .any(|item| item.reason == "graduate"));

    repository.close_for_restore().expect("close");
    drop(service);
    drop(repository);
    let reopened_repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen"),
    ));
    let reopened = WorkstationService::new(reopened_repository.clone());
    let persisted = reopened
        .students(Some(&second.id), Some(&semester.id), Some("张三"))
        .expect("read after reopen")
        .remove(0);
    assert_eq!(persisted.history.len(), 2);
    assert_eq!(persisted.history[1].class_id, first.id);
    assert_eq!(persisted.history[0].reason, "graduate");
    assert_eq!(persisted.enrolled_status, "graduated");
    assert_eq!(li.name, "李四");

    reopened_repository
        .close_for_restore()
        .expect("final close");
    drop(reopened);
    drop(reopened_repository);
    std::fs::remove_dir_all(&root).expect("remove T5 fixture");
}
