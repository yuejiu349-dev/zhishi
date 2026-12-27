use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    ClassCreateRequest, LessonCreateRequest, LessonListRequest, LessonSaveVersionRequest,
    LessonSetCurrentVersionRequest, TeacherUpdateRequest, TeachingAssignmentCreateRequest,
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
    workstation: Option<Arc<WorkstationService>>,
    lessons: Option<Arc<LessonService>>,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "zhishi-t6-lessons-{}",
            hex::encode(random_bytes(8))
        ));
        let paths = DataPaths::new(&root);
        let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
        let repository = Arc::new(LocalRepository::new(
            Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
        ));
        let workstation = Arc::new(WorkstationService::new(repository.clone()));
        let lessons = Arc::new(LessonService::new(repository.clone()));
        Self {
            paths,
            key,
            repository: Some(repository),
            workstation: Some(workstation),
            lessons: Some(lessons),
        }
    }

    fn workstation(&self) -> Arc<WorkstationService> {
        self.workstation.as_ref().expect("workstation alive").clone()
    }

    fn lessons(&self) -> Arc<LessonService> {
        self.lessons.as_ref().expect("lessons alive").clone()
    }

    fn close(self) -> (DataPaths, [u8; DB_KEY_LEN]) {
        let repository = self.repository.expect("repository alive");
        repository.close_for_restore().expect("close");
        drop(self.lessons);
        drop(self.workstation);
        drop(repository);
        (self.paths, self.key)
    }
}

fn content(objective: &str) -> serde_json::Value {
    serde_json::json!({
        "objectives": objective,
        "keyPoints": ["氧气的物理性质", "氧气的化学性质"],
        "stages": [{ "name": "导入", "minutes": 5 }],
        "homework": "课本 P42 习题 1-3"
    })
}

#[test]
fn lesson_version_lifecycle_scope_and_reopen() {
    let fixture = Fixture::new();
    let workstation = fixture.workstation();
    let lessons = fixture.lessons();

    // ---- 教师建档 + 学年学期 + 班级与任教 ----
    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("李老师".into()),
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
            name: "初三（1）班".into(),
            grade: "初三".into(),
            class_no: Some(1),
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

    // ---- 引用完整性：不存在的章节/模板/学期被拒绝 ----
    let bad_chapter = lessons
        .create(LessonCreateRequest {
            title: "氧气的性质".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: None,
            textbook_id: None,
            chapter_id: Some("chapter-missing".into()),
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: Some("2026-12-01".into()),
            visibility: None,
        })
        .unwrap_err();
    assert_eq!(bad_chapter.code, ErrorCode::NotFound);

    // ---- 创建个人教案 ----
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "氧气的性质".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: Some("初三".into()),
            textbook_id: None,
            chapter_id: None,
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: Some("2026-12-01".into()),
            visibility: None,
        })
        .expect("lesson created");
    assert_eq!(lesson.author_teacher_id, teacher.id);
    assert_eq!(lesson.scope_type, "personal");
    assert_eq!(lesson.current_version_id, None);
    assert_eq!(lesson.version_count, 0);
    assert_eq!(lesson.status, "draft");

    // ---- 非法日期在服务层被拒 ----
    assert_eq!(
        lessons
            .create(LessonCreateRequest {
                lesson_date: Some("2026-02-30".into()),
                title: "日期不合法".into(),
                subject_id: "sub_chem".into(),
                scope_type: None,
                scope_id: None,
                grade: None,
                textbook_id: None,
                chapter_id: None,
                semester_id: None,
                teaching_assignment_id: None,
                template_id: None,
                visibility: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    // ---- 版本追加：manual → ai_draft → manual，版本号连续，旧版本不变 ----
    let v1 = lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: content("第一版：认识氧气的物理性质"),
            source: Some("manual".into()),
            parent_version_id: None,
            title: None,
            note: Some("初稿".into()),
        })
        .expect("v1");
    assert_eq!(v1.version_no, 1);

    let v2 = lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: content("第二版：补充化学性质实验"),
            source: Some("ai_draft".into()),
            parent_version_id: Some(v1.version_id.clone()),
            title: Some("AI 草稿".into()),
            note: None,
        })
        .expect("v2");
    assert_eq!(v2.version_no, 2);

    let v3 = lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: content("第三版：合并教师批注"),
            source: Some("manual".into()),
            parent_version_id: Some(v2.version_id.clone()),
            title: None,
            note: None,
        })
        .expect("v3");
    assert_eq!(v3.version_no, 3);

    // 非法 source / 非对象 content
    assert_eq!(
        lessons
            .save_version(LessonSaveVersionRequest {
                lesson_id: lesson.id.clone(),
                content: content("x"),
                source: Some("bogus".into()),
                parent_version_id: None,
                title: None,
                note: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        lessons
            .save_version(LessonSaveVersionRequest {
                lesson_id: lesson.id.clone(),
                content: serde_json::json!("不是对象"),
                source: Some("manual".into()),
                parent_version_id: None,
                title: None,
                note: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    // ---- 版本列表与单版本读取 ----
    let versions = lessons.versions(&lesson.id).expect("version list");
    assert_eq!(versions.len(), 3);
    assert_eq!(versions[0].version_no, 3, "最新版本排在最前");
    assert_eq!(versions[2].source, "manual");
    let v2_id = versions
        .iter()
        .find(|item| item.version_no == 2)
        .expect("v2 row")
        .id
        .clone();
    let fetched = lessons.version(&lesson.id, &v2_id).expect("get v2");
    assert_eq!(
        fetched.content["objectives"],
        "第二版：补充化学性质实验",
        "旧版本内容不被覆盖"
    );
    assert_eq!(
        lessons
            .version(&lesson.id, "lesson-version-does-not-exist")
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // ---- 设当前版本 ----
    lessons
        .set_current_version(LessonSetCurrentVersionRequest {
            lesson_id: lesson.id.clone(),
            version_id: v2_id.clone(),
        })
        .expect("set current v2");
    let listed = lessons.list(LessonListRequest::default()).expect("lesson list");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].current_version_id.as_deref(),
        Some(v2_id.as_str())
    );

    // ---- 空间准入 ----
    let class_lesson = lessons
        .create(LessonCreateRequest {
            title: "班级共备教案".into(),
            subject_id: "sub_chem".into(),
            scope_type: Some("class".into()),
            scope_id: Some(class.id.clone()),
            grade: None,
            textbook_id: None,
            chapter_id: None,
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("class lesson");
    assert_eq!(class_lesson.scope_type, "class");

    // 班级空间只要求班级真实存在；教师是否在这个班任教不作限制
    let missing_class = lessons
        .create(LessonCreateRequest {
            title: "班级不存在".into(),
            subject_id: "sub_chem".into(),
            scope_type: Some("class".into()),
            scope_id: Some("class-no-relation".into()),
            grade: None,
            textbook_id: None,
            chapter_id: None,
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .unwrap_err();
    assert_eq!(missing_class.code, ErrorCode::NotFound, "{}", missing_class.message);
    assert!(missing_class.message.contains("班级档案不存在"), "{}", missing_class.message);

    assert_eq!(
        lessons
            .create(LessonCreateRequest {
                title: "冒用他人个人空间".into(),
                subject_id: "sub_chem".into(),
                scope_type: Some("personal".into()),
                scope_id: Some("teacher-someone-else".into()),
                grade: None,
                textbook_id: None,
                chapter_id: None,
                semester_id: None,
                teaching_assignment_id: None,
                template_id: None,
                lesson_date: None,
                visibility: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    // ---- keyword 过滤 ----
    let hit = lessons
        .list(LessonListRequest {
            keyword: Some("班级共备".into()),
            ..LessonListRequest::default()
        })
        .expect("keyword hit");
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].id, class_lesson.id);

    // ---- 关闭重开 SQLCipher：教案、版本、current_version 全部持久 ----
    let (paths, key) = fixture.close();
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen"),
    ));
    let reopened = LessonService::new(repository.clone());
    let persisted = reopened
        .list(LessonListRequest::default())
        .expect("list after reopen");
    assert_eq!(persisted.len(), 2, "个人 + 班级教案都在");
    let old = persisted
        .iter()
        .find(|item| item.id == lesson.id)
        .expect("original lesson");
    assert_eq!(
        old.current_version_id.as_deref(),
        Some(v2_id.as_str()),
        "current_version 指针跨库重开不丢"
    );
    assert_eq!(old.version_count, 3);
    let versions_after = reopened.versions(&lesson.id).expect("versions after reopen");
    assert_eq!(versions_after.len(), 3);
    let v1_after = versions_after
        .iter()
        .find(|item| item.version_no == 1)
        .expect("v1 row")
        .id
        .clone();
    let get_after = reopened.version(&lesson.id, &v1_after).expect("get v1 after reopen");
    assert_eq!(get_after.content["objectives"], "第一版：认识氧气的物理性质");

    repository.close_for_restore().expect("final close");
    std::fs::remove_dir_all(&paths.root).expect("remove T6 fixture");
}
