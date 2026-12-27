//! T12 今日工作台：排课 → 唯一槽 → 调课/停课/补课/换教室 → 工作流三阶段 → 教学连续性
//! → 随手记 inbox/归类 → 今日概览 → 关闭重开持久化；以及 schema V3 新库路径与 V2→V3 升级路径。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    AdminTaskUpsertRequest, AdminTaskListRequest, ClassCreateRequest, LessonCreateRequest,
    QuickNoteCategorizeRequest, QuickNoteListRequest,
    QuickNoteUpsertRequest, ScheduleAdjustmentRequest, ScheduleOccurrenceListRequest,
    ScheduleUpsertRequest, TeacherUpdateRequest, TeachingAssignmentCreateRequest,
    WorkflowUpsertRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::workbench::WorkbenchService;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::workspace::WorkspaceService;
use zhishi_lib::services::DataPaths;

struct Fixture {
    root: PathBuf,
    paths: DataPaths,
    key: [u8; DB_KEY_LEN],
}

impl Fixture {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "zhishi-{label}-{}",
            hex::encode(random_bytes(8))
        ));
        let paths = DataPaths::new(&root);
        std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
        let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
        Self { root, paths, key }
    }

    fn open(&self) -> Arc<LocalRepository> {
        Arc::new(LocalRepository::new(
            Db::open_with_backup(&self.paths.database, &self.key, |_| Ok(()))
                .expect("open database"),
        ))
    }

    fn remove(self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn scheduled(
    semester_id: &str,
    class_id: Option<&str>,
    lesson_id: Option<&str>,
    date: &str,
    slot: i64,
) -> ScheduleUpsertRequest {
    ScheduleUpsertRequest {
        id: None,
        semester_id: semester_id.to_owned(),
        occurrence_date: date.to_owned(),
        slot,
        class_id: class_id.map(str::to_owned),
        subject_id: Some("sub_chem".to_owned()),
        lesson_id: lesson_id.map(str::to_owned),
        start_time: None,
        end_time: None,
        room: Some("实验室 3".to_owned()),
        is_recurring: None,
        weekday: None,
        notes: None,
    }
}

fn adjustment(occurrence_id: &str, kind: &str, reason: &str) -> ScheduleAdjustmentRequest {
    ScheduleAdjustmentRequest {
        occurrence_id: occurrence_id.to_owned(),
        adjustment_kind: kind.to_owned(),
        target_date: None,
        target_slot: None,
        substitute_teacher_id: None,
        new_room: None,
        reason: reason.to_owned(),
    }
}

fn note(content: &str) -> QuickNoteUpsertRequest {
    QuickNoteUpsertRequest {
        id: None,
        content: content.to_owned(),
        category: None,
        occurred_at: None,
        class_id: None,
        student_id: None,
        lesson_id: None,
        occurrence_id: None,
        task_id: None,
    }
}

#[test]
fn schedule_adjust_workflow_notes_overview_and_reopen() {
    let fixture = Fixture::new("t12-workbench");
    let repository = fixture.open();
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let workspace = WorkspaceService::new(repository.clone());
    let workbench = WorkbenchService::new(repository.clone());

    // ---- 教师 / 学期 / 班级 / 任教 / 教案 ----
    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("工作台老师".into()),
            title: None,
        })
        .expect("teacher");
    let year = workstation.years().expect("years").remove(0);
    let semester = workstation
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let class = workstation
        .create_class(ClassCreateRequest {
            academic_year_id: year.id.clone(),
            name: "初三（2）班".into(),
            grade: "初三".into(),
            class_no: Some(2),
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
        .expect("lesson");

    // ---- 排课 ----
    let first = workbench
        .upsert_schedule(scheduled(&semester.id, Some(&class.id), Some(&lesson.id), "2026-12-01", 2))
        .expect("first occurrence");
    assert_eq!(first.status, "scheduled");
    assert_eq!(first.teacher_id.as_deref(), Some(teacher.id.as_str()));
    assert_eq!(first.lesson_title.as_deref(), Some("氧气的性质"));
    assert_eq!(first.class_name.as_deref(), Some("初三（2）班"));

    // 同日期同节次唯一槽：E_CONFLICT
    assert_eq!(
        workbench
            .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-01", 2))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let second = workbench
        .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-08", 2))
        .expect("second occurrence");
    let third = workbench
        .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-10", 1))
        .expect("third occurrence");
    let fourth = workbench
        .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-11", 1))
        .expect("fourth occurrence");
    let personal = workbench
        .upsert_schedule(scheduled(&semester.id, None, None, "2026-12-20", 3))
        .expect("personal occurrence");

    // 输入校验与引用完整性
    assert_eq!(
        workbench
            .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-01", 13))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026/12/01", 5))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .upsert_schedule(scheduled(&semester.id, Some(&class.id), Some("lesson-missing"), "2026-12-01", 5))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        workbench
            .upsert_schedule(scheduled("semester-missing", None, None, "2026-12-01", 5))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    let listed = workbench
        .schedule(ScheduleOccurrenceListRequest {
            from_date: Some("2026-12-01".into()),
            to_date: Some("2026-12-08".into()),
            ..ScheduleOccurrenceListRequest::default()
        })
        .expect("schedule range");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, first.id, "按日期、节次升序");
    assert_eq!(listed[1].id, second.id);

    // ---- 换教室 ----
    let room_change = workbench
        .apply_adjustment(ScheduleAdjustmentRequest {
            new_room: Some("实验楼 201".into()),
            ..adjustment(&first.id, "room_change", "实验室 3 水管漏水")
        })
        .expect("room change");
    assert_eq!(room_change.adjustment_kind, "room_change");
    assert_eq!(room_change.new_room.as_deref(), Some("实验楼 201"));
    assert_eq!(room_change.applied_by, teacher.id, "登记人必须是当前教师");
    assert_eq!(
        find(&workbench, &first.id).expect("first").room.as_deref(),
        Some("实验楼 201")
    );

    // ---- 调课 ----
    workbench
        .apply_adjustment(ScheduleAdjustmentRequest {
            target_date: Some("2026-12-09".into()),
            target_slot: Some(5),
            ..adjustment(&second.id, "reschedule", "与教研活动冲突")
        })
        .expect("reschedule");
    let moved = find(&workbench, &second.id).expect("second after reschedule");
    assert_eq!(moved.occurrence_date, "2026-12-09");
    assert_eq!(moved.slot, 5);

    // 调课到已被占用的时段：E_CONFLICT，原课不动
    assert_eq!(
        workbench
            .apply_adjustment(ScheduleAdjustmentRequest {
                target_date: Some("2026-12-10".into()),
                target_slot: Some(1),
                ..adjustment(&fourth.id, "reschedule", "想挪到已有课的节次")
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(find(&workbench, &fourth.id).expect("fourth").slot, 1);

    // 代课教师不存在
    assert_eq!(
        workbench
            .apply_adjustment(ScheduleAdjustmentRequest {
                substitute_teacher_id: Some("teacher-missing".into()),
                ..adjustment(&fourth.id, "substitute", "外出培训")
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // 原因不足 2 字 / 非法类型 / 课程不存在
    assert_eq!(
        workbench
            .apply_adjustment(adjustment(&fourth.id, "cancel", "x"))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .apply_adjustment(adjustment(&fourth.id, "bogus", "类型不合法"))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .apply_adjustment(adjustment("sched-missing", "cancel", "课程不存在"))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // ---- 停课：原行保留，默认列表不显示，唯一槽释放 ----
    workbench
        .apply_adjustment(adjustment(&third.id, "cancel", "教室消毒停课"))
        .expect("cancel");
    assert_eq!(find(&workbench, &third.id).expect("third").status, "cancelled");
    let active = workbench
        .schedule(ScheduleOccurrenceListRequest::default())
        .expect("schedule default");
    assert!(active.iter().all(|item| item.id != third.id), "停课行默认不显示");
    let with_cancelled = workbench
        .schedule(ScheduleOccurrenceListRequest {
            include_cancelled: Some(true),
            ..ScheduleOccurrenceListRequest::default()
        })
        .expect("schedule with cancelled");
    assert!(with_cancelled.iter().any(|item| item.id == third.id));

    let replacement = workbench
        .upsert_schedule(scheduled(&semester.id, Some(&class.id), None, "2026-12-10", 1))
        .expect("cancelled 不占唯一槽，可补回");

    // ---- 补课：生成新行，原停课行保留 ----
    assert_eq!(
        workbench
            .apply_adjustment(ScheduleAdjustmentRequest {
                target_date: Some("2026-12-01".into()),
                target_slot: Some(2),
                ..adjustment(&third.id, "makeup", "补上停掉的课")
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict,
        "补课目标时段已被占用"
    );
    let makeup = workbench
        .apply_adjustment(ScheduleAdjustmentRequest {
            target_date: Some("2026-12-15".into()),
            target_slot: Some(3),
            ..adjustment(&third.id, "makeup", "补上停掉的课")
        })
        .expect("makeup");
    assert_eq!(makeup.adjustment_kind, "makeup");
    assert_ne!(makeup.id, third.id);
    let makeup_row = workbench
        .schedule(ScheduleOccurrenceListRequest {
            from_date: Some("2026-12-15".into()),
            to_date: Some("2026-12-15".into()),
            ..ScheduleOccurrenceListRequest::default()
        })
        .expect("makeup day");
    assert_eq!(makeup_row.len(), 1);
    assert_eq!(makeup_row[0].slot, 3);
    assert_eq!(makeup_row[0].class_id.as_deref(), Some(class.id.as_str()));
    assert!(makeup_row[0].notes.as_deref().unwrap_or("").contains("补课"));
    assert_eq!(find(&workbench, &third.id).expect("third").status, "cancelled", "停课行不被补课覆盖");

    // ---- 工作流：三阶段、同阶段重复保存即新版本 ----
    assert!(
        workbench.previous_workflow(&second.id).expect("previous").is_none(),
        "上一次课程还没做课后整理，不应给出上次遗留"
    );
    let pre_v1 = workbench
        .save_workflow(WorkflowUpsertRequest {
            occurrence_id: first.id.clone(),
            lesson_id: Some(lesson.id.clone()),
            stage: "pre".into(),
            content: serde_json::json!({"goals": "第一版目标", "prep": "氧气瓶 6 只"}),
        })
        .expect("pre v1");
    assert_eq!(pre_v1.workflow_version, 1);
    assert_eq!(pre_v1.stage, "pre");
    let pre_v2 = workbench
        .save_workflow(WorkflowUpsertRequest {
            occurrence_id: first.id.clone(),
            lesson_id: Some(lesson.id.clone()),
            stage: "pre".into(),
            content: serde_json::json!({"goals": "第二版目标：补充铁丝燃烧"}),
        })
        .expect("pre v2");
    assert_eq!(pre_v2.workflow_version, 2);
    workbench
        .save_workflow(WorkflowUpsertRequest {
            occurrence_id: first.id.clone(),
            lesson_id: Some(lesson.id.clone()),
            stage: "during".into(),
            content: serde_json::json!({"notes": "学生分组实验用时偏长"}),
        })
        .expect("during");
    assert_eq!(
        find(&workbench, &first.id).expect("first").status,
        "scheduled",
        "只有课后整理才会把课程标为完成"
    );
    let post = workbench
        .save_workflow(WorkflowUpsertRequest {
            occurrence_id: first.id.clone(),
            lesson_id: Some(lesson.id.clone()),
            stage: "post".into(),
            content: serde_json::json!({"leftover": "铁丝燃烧实验留到下节课演示"}),
        })
        .expect("post");
    assert_eq!(post.workflow_version, 1);
    assert_eq!(find(&workbench, &first.id).expect("first").status, "done");

    let workflows = workbench.workflows(&first.id).expect("workflows");
    assert_eq!(workflows.len(), 4, "pre 2 + during 1 + post 1");
    let kept = workflows
        .iter()
        .find(|item| item.id == pre_v1.id)
        .expect("pre v1 kept");
    assert_eq!(kept.content["goals"], "第一版目标", "历史版本不被覆盖");
    assert_eq!(
        workflows
            .iter()
            .filter(|item| item.stage == "pre")
            .map(|item| item.workflow_version)
            .max(),
        Some(2)
    );

    assert_eq!(
        workbench
            .save_workflow(WorkflowUpsertRequest {
                occurrence_id: first.id.clone(),
                lesson_id: None,
                stage: "after".into(),
                content: serde_json::json!({}),
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .save_workflow(WorkflowUpsertRequest {
                occurrence_id: first.id.clone(),
                lesson_id: None,
                stage: "pre".into(),
                content: serde_json::json!("不是对象"),
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench
            .save_workflow(WorkflowUpsertRequest {
                occurrence_id: "sched-missing".into(),
                lesson_id: None,
                stage: "pre".into(),
                content: serde_json::json!({}),
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // ---- 教学连续性：同班同学科、更早的已完成课程 ----
    assert!(workbench.previous_workflow(&first.id).expect("first").is_none());
    let carried = workbench
        .previous_workflow(&second.id)
        .expect("second previous")
        .expect("下节课应看到上次的课后整理");
    assert_eq!(carried.id, post.id);
    assert_eq!(carried.stage, "post");
    assert_eq!(carried.content["leftover"], "铁丝燃烧实验留到下节课演示");
    assert!(
        workbench.previous_workflow(&personal.id).expect("personal").is_none(),
        "没有班级归属的课程没有上次课记录"
    );
    assert_eq!(
        workbench.previous_workflow("").unwrap_err().code,
        ErrorCode::Validation
    );

    // ---- 随手记：inbox → 归类 ----
    let inbox = workbench.save_note(note("下周随堂测验要出题")).expect("inbox note");
    assert_eq!(inbox.category, "inbox");
    assert_eq!(inbox.teacher_id, teacher.id);
    assert_eq!(
        workbench
            .save_note(QuickNoteUpsertRequest {
                category: Some("bogus".into()),
                ..note("分类不合法")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        workbench.save_note(note("   ")).unwrap_err().code,
        ErrorCode::Validation
    );

    let inbox_list = workbench
        .notes(QuickNoteListRequest {
            category: Some("inbox".into()),
            ..QuickNoteListRequest::default()
        })
        .expect("inbox list");
    assert_eq!(inbox_list.len(), 1);
    assert_eq!(inbox_list[0].id, inbox.id);

    let categorized = workbench
        .categorize_note(QuickNoteCategorizeRequest {
            id: inbox.id.clone(),
            category: "teaching".into(),
            lesson_id: Some(lesson.id.clone()),
            task_id: None,
        })
        .expect("categorize");
    assert_eq!(categorized.category, "teaching");
    assert_eq!(categorized.lesson_id.as_deref(), Some(lesson.id.as_str()));
    assert_eq!(
        workbench
            .notes(QuickNoteListRequest {
                category: Some("inbox".into()),
                ..QuickNoteListRequest::default()
            })
            .expect("inbox after categorize")
            .len(),
        0
    );
    assert_eq!(
        workbench
            .notes(QuickNoteListRequest {
                lesson_id: Some(lesson.id.clone()),
                ..QuickNoteListRequest::default()
            })
            .expect("notes by lesson")
            .len(),
        1,
        "归类后可按教案检索"
    );
    assert_eq!(
        workbench
            .categorize_note(QuickNoteCategorizeRequest {
                id: "note-missing".into(),
                category: "idea".into(),
                lesson_id: None,
                task_id: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        workbench
            .categorize_note(QuickNoteCategorizeRequest {
                id: inbox.id.clone(),
                category: "bogus".into(),
                lesson_id: None,
                task_id: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    let edited = workbench
        .save_note(QuickNoteUpsertRequest {
            id: Some(inbox.id.clone()),
            content: "下周随堂测验要出题（周五前）".into(),
            category: Some("todo".into()),
            ..note("")
        })
        .expect("edit note");
    assert_eq!(edited.category, "todo");
    assert!(edited.row_version > inbox.row_version);

    // ---- 今日概览：课程数 / 待备课 / 行政任务逾期与今日待办 ----
    let grading = workspace
        .admin_types()
        .expect("admin types")
        .into_iter()
        .find(|item| item.name == "批改与成绩")
        .expect("grading type");
    workspace
        .upsert_admin_task(AdminTaskUpsertRequest {
            type_id: grading.id.clone(),
            title: "期中成绩录入".into(),
            due_at: Some("2026-12-01".into()),
            ..AdminTaskUpsertRequest::default()
        })
        .expect("overdue task");
    workspace
        .upsert_admin_task(AdminTaskUpsertRequest {
            type_id: grading.id.clone(),
            title: "整理错题本".into(),
            due_at: Some("2026-12-09".into()),
            ..AdminTaskUpsertRequest::default()
        })
        .expect("task today");

    let overview = workbench.today_overview("2026-12-09").expect("overview");
    assert_eq!(overview.today, "2026-12-09");
    assert_eq!(overview.weekday, 3);
    assert_eq!(overview.weekday_label, "周三");
    assert_eq!(overview.course_count, 1, "调到 12-09 的那一节");
    assert_eq!(overview.unscheduled_preps, 1, "这一节还没关联教案");
    assert_eq!(overview.overdue_tasks, 1, "12-01 到期的任务已逾期");
    assert_eq!(overview.todo_today, 1, "今天到期的任务");

    let first_day = workbench.today_overview("2026-12-01").expect("overview 12-01");
    assert_eq!(first_day.course_count, 1);
    assert_eq!(first_day.unscheduled_preps, 0, "已关联教案并完成");
    assert_eq!(first_day.weekday_label, "周二");

    let cancelled_day = workbench.today_overview("2026-12-10").expect("overview 12-10");
    assert_eq!(cancelled_day.course_count, 1, "停课行不计入，补回的那节计入");

    assert_eq!(
        workbench.today_overview("2026/12/01").unwrap_err().code,
        ErrorCode::Validation
    );

    // ---- 关闭重开 SQLCipher：排课、调整后的状态、工作流、随手记全部持久 ----
    repository.close_for_restore().expect("close");
    drop((workbench, lessons, workspace, workstation, repository));
    let repository = fixture.open();
    let workbench = WorkbenchService::new(repository.clone());
    let workspace = WorkspaceService::new(repository.clone());
    assert_eq!(repository.schema_version().expect("schema"), 3);

    let persisted = workbench
        .schedule(ScheduleOccurrenceListRequest {
            include_cancelled: Some(true),
            ..ScheduleOccurrenceListRequest::default()
        })
        .expect("schedule after reopen");
    assert_eq!(
        persisted.len(),
        7,
        "first + second + third(停课) + fourth + personal + 补回 + 补课"
    );
    let first_after = persisted.iter().find(|item| item.id == first.id).expect("first");
    assert_eq!(first_after.status, "done");
    assert_eq!(first_after.room.as_deref(), Some("实验楼 201"), "换教室持久");
    let second_after = persisted.iter().find(|item| item.id == second.id).expect("second");
    assert_eq!((second_after.occurrence_date.as_str(), second_after.slot), ("2026-12-09", 5), "调课持久");
    assert_eq!(
        persisted.iter().find(|item| item.id == third.id).expect("third").status,
        "cancelled"
    );
    assert!(persisted.iter().any(|item| item.id == replacement.id));
    assert!(persisted.iter().any(|item| item.id == personal.id));

    let workflows_after = workbench.workflows(&first.id).expect("workflows after reopen");
    assert_eq!(workflows_after.len(), 4);
    let carried_after = workbench
        .previous_workflow(&second.id)
        .expect("previous after reopen")
        .expect("连续性跨重开仍可追溯");
    assert_eq!(carried_after.id, post.id);

    let notes_after = workbench
        .notes(QuickNoteListRequest {
            category: Some("todo".into()),
            ..QuickNoteListRequest::default()
        })
        .expect("notes after reopen");
    assert_eq!(notes_after.len(), 1);
    assert_eq!(notes_after[0].content, "下周随堂测验要出题（周五前）");
    assert_eq!(notes_after[0].lesson_id.as_deref(), Some(lesson.id.as_str()));

    let tasks_after = workspace
        .admin_tasks(AdminTaskListRequest::default())
        .expect("tasks after reopen");
    assert_eq!(tasks_after.len(), 2);

    repository.close_for_restore().expect("final close");
    fixture.remove();
}

fn find(workbench: &WorkbenchService, occurrence_id: &str) -> Option<zhishi_lib::services::contracts::ScheduleOccurrenceDto> {
    workbench
        .schedule(ScheduleOccurrenceListRequest {
            include_cancelled: Some(true),
            ..ScheduleOccurrenceListRequest::default()
        })
        .expect("schedule lookup")
        .into_iter()
        .find(|item| item.id == occurrence_id)
}

fn raw_connection(path: &Path, key: &[u8; DB_KEY_LEN]) -> rusqlite::Connection {
    let connection = rusqlite::Connection::open(path).expect("open raw connection");
    connection
        .execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex::encode(key)))
        .expect("raw key");
    connection
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .expect("read schema with key");
    connection
}

/// 由当前 V3 结构逆向得到测试专用 V2 库（不新增、不篡改权威 DDL）。
fn downgrade_to_v2(path: &Path, key: &[u8; DB_KEY_LEN]) {
    let connection = raw_connection(path, key);
    connection.pragma_update(None, "foreign_keys", "OFF").expect("fk off");
    connection
        .execute_batch(
            "BEGIN IMMEDIATE;
             DROP TABLE lesson_workflows;
             DROP TABLE quick_notes;
             DROP TABLE schedule_adjustments;
             DROP TABLE schedule_occurrences;
             ALTER TABLE lessons DROP COLUMN is_template;
             ALTER TABLE textbooks DROP COLUMN is_archived;
             ALTER TABLE admin_tasks DROP COLUMN source_ref;
             DELETE FROM schema_migrations WHERE version = 3;
             UPDATE app_meta SET value = '2' WHERE key = 'schema_version';
             COMMIT;
             PRAGMA user_version = 2;",
        )
        .expect("downgrade fixture to V2");
    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("user_version");
    assert_eq!(version, 2);
    drop(connection);
}

#[test]
fn schema_v3_fresh_database_and_v2_upgrade_require_backup() {
    let fixture = Fixture::new("t12-schema");

    // ---- 新库路径：先落 001+002 基线（V2），再升级到 V3 ----
    // 现状记录：空库建好 V2 基线后仍走统一的升级流程，因此升级前备份回调会被调用一次（收到 2），
    // 与 connection.rs 中“全新建库不调用该回调”的注释不一致；此处只固化现状，待定夺后再改。
    let mut upgrade_from: Vec<u32> = Vec::new();
    {
        let db = Db::open_with_backup(&fixture.paths.database, &fixture.key, |version| {
            upgrade_from.push(version);
            Ok(())
        })
        .expect("open fresh");
        assert_eq!(upgrade_from, vec![2], "新库：落完 V2 基线后按升级流程回调一次（版本号 2）");
        let repository = LocalRepository::new(db);
        assert_eq!(repository.schema_version().expect("schema"), 3);
        repository.close_for_restore().expect("close");
    }

    downgrade_to_v2(&fixture.paths.database, &fixture.key);

    // ---- 升级前备份失败：迁移必须被阻止，库保持 V2 ----
    let blocked = Db::open_with_backup(
        &fixture.paths.database,
        &fixture.key,
        |_| Err(zhishi_lib::db::DbError::Backup("模拟备份失败".into())),
    );
    assert!(blocked.is_err(), "备份失败不得继续升级");
    let version: u32 = raw_connection(&fixture.paths.database, &fixture.key)
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("user_version");
    assert_eq!(version, 2, "备份失败后库仍是 V2");

    // ---- 升级前备份成功：V2 → V3，回调拿到的是升级前的版本号 ----
    let mut seen: Vec<u32> = Vec::new();
    let db = Db::open_with_backup(&fixture.paths.database, &fixture.key, |version| {
        seen.push(version);
        Ok(())
    })
    .expect("upgrade to V3");
    assert_eq!(seen, vec![2], "升级前备份回调收到旧版本号");
    let repository = Arc::new(LocalRepository::new(db));
    assert_eq!(repository.schema_version().expect("schema"), 3);
    repository.close_for_restore().expect("final close");
    drop(repository);
    // 升级后 V3 四张表齐备（空库无教师身份，故直接查结构而不走服务层）。
    let v3_tables: u32 = raw_connection(&fixture.paths.database, &fixture.key)
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN
               ('schedule_occurrences','schedule_adjustments','quick_notes','lesson_workflows')",
            [],
            |row| row.get(0),
        )
        .expect("v3 tables");
    assert_eq!(v3_tables, 4, "V3 表在升级后齐备");

    // 重开：已是最新版本，不再触发升级前备份
    let mut again: Vec<u32> = Vec::new();
    let db = Db::open_with_backup(&fixture.paths.database, &fixture.key, |version| {
        again.push(version);
        Ok(())
    })
    .expect("reopen upgraded");
    assert!(again.is_empty(), "已是 V3，不再调用升级前备份");
    let repository = LocalRepository::new(db);
    assert_eq!(repository.schema_version().expect("schema"), 3);
    repository.close_for_restore().expect("close");

    fixture.remove();
}
