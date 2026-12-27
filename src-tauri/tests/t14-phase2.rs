//! T14 第二阶段：固定课程按学期展开（含单双周、时段冲突跳过）→ 整学期批量修改 →
//! 删除保护（已有记录不可删）→ 调整历史 → 同教案授课记录 → 待办关联课节
//! → 教案 / 教材删除保护 → 附件库列表与真实解除关联。

use std::path::PathBuf;
use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    AdminTaskUpsertRequest, ChapterDeleteRequest, ChapterUpsertRequest, ClassCreateRequest,
    LessonCreateRequest, LessonDeleteRequest, LessonListRequest, ScheduleAdjustmentListRequest,
    ScheduleAdjustmentRequest, ScheduleOccurrenceListRequest,
    ScheduleSeriesCreateRequest, ScheduleSeriesUpdateRequest, ScheduleUpsertRequest,
    ClassRoleCreateRequest, TeacherUpdateRequest, TeachingAssignmentCreateRequest, TextbookDeleteRequest,
    TextbookListRequest, TextbookUpsertRequest, WorkflowUpsertRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::repository::{NewAttachment, Repository};
use zhishi_lib::services::textbook::TextbookService;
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

// ---- 日期工具（测试内自带，不依赖第三方库）----

fn ymd_to_days(value: &str) -> i64 {
    let year: i64 = value[0..4].parse().unwrap();
    let month: i64 = value[5..7].parse().unwrap();
    let day: i64 = value[8..10].parse().unwrap();
    let adjusted = if month <= 2 { year - 1 } else { year };
    let era = adjusted.div_euclid(400);
    let year_of_era = adjusted - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn days_to_ymd(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

fn weekday(value: &str) -> i64 {
    (ymd_to_days(value) + 3).rem_euclid(7) + 1
}

/// 学期内每个匹配 weekday 的日期（升序）。
fn matching_dates(start: &str, end: &str, target: i64) -> Vec<String> {
    let mut dates = Vec::new();
    let mut days = ymd_to_days(start);
    let last = ymd_to_days(end);
    while days <= last {
        if (days + 3).rem_euclid(7) + 1 == target {
            dates.push(days_to_ymd(days));
        }
        days += 1;
    }
    dates
}

fn series(semester_id: &str, weekday: i64, slot: i64, class_id: Option<&str>, lesson_id: Option<&str>, parity: &str) -> ScheduleSeriesCreateRequest {
    ScheduleSeriesCreateRequest {
        semester_id: semester_id.to_owned(),
        weekday,
        slot,
        periods: None,
        class_id: class_id.map(str::to_owned),
        subject_id: Some("sub_chem".to_owned()),
        lesson_id: lesson_id.map(str::to_owned),
        start_time: Some("08:00".to_owned()),
        end_time: Some("08:45".to_owned()),
        room: Some("本班教室".to_owned()),
        notes: None,
        week_parity: Some(parity.to_owned()),
        from_date: None,
        to_date: None,
    }
}

fn whole_semester(semester_id: &str) -> ScheduleOccurrenceListRequest {
    ScheduleOccurrenceListRequest {
        semester_id: Some(semester_id.to_owned()),
        only_my_classes: Some(false),
        ..ScheduleOccurrenceListRequest::default()
    }
}

#[test]
fn fixed_course_series_bulk_edit_delete_and_history() {
    let fixture = Fixture::new("t14-phase2");
    let repository = fixture.open();
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let workbench = WorkbenchService::new(repository.clone());

    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("第二阶段老师".into()),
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
            name: "初二（1）班".into(),
            grade: "初二".into(),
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
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "氧气的性质".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: None,
            textbook_id: None,
            chapter_id: None,
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("lesson");

    // ---- 固定课程：整个学期按星期展开 ----
    let target = weekday(&semester.start_date);
    let weekly = matching_dates(&semester.start_date, &semester.end_date, target);
    assert!(weekly.len() >= 6, "学期内至少 6 个上课日");
    let created = workbench
        .create_series(series(&semester.id, target, 3, Some(&class.id), Some(&lesson.id), "all"))
        .expect("create weekly series");
    assert_eq!(created.affected, weekly.len(), "每个上课日一行");
    assert_eq!((created.skipped, created.skipped_dates.len()), (0, 0));

    let listed = workbench.schedule(whole_semester(&semester.id)).expect("list schedule");
    assert_eq!(listed.len(), weekly.len());
    let listed: Vec<_> = listed.into_iter().filter(|item| item.slot == 3).collect();
    assert!(listed.iter().all(|item| item.is_recurring));
    assert_eq!(
        listed.iter().map(|item| item.occurrence_date.as_str()).collect::<Vec<_>>(),
        weekly
    );
    assert_eq!(listed[0].lesson_title.as_deref(), Some("氧气的性质"));
    assert_eq!(listed[0].room.as_deref(), Some("本班教室"));
    assert_eq!(listed[0].class_name.as_deref(), Some("初二（1）班"));

    // ---- 单周课程（同学期同星期，另一节次）----
    let odd_dates: Vec<String> = weekly.iter().step_by(2).cloned().collect();
    let odd = workbench
        .create_series(series(&semester.id, target, 4, Some(&class.id), None, "odd"))
        .expect("create odd-week series");
    assert_eq!(odd.affected, odd_dates.len(), "单周只排第 1、3、5… 周");

    // ---- 时段被占用：全部跳过时没有任何写入 ----
    let mut blocked = series(&semester.id, target, 3, None, None, "all");
    blocked.from_date = Some(weekly[1].clone());
    blocked.to_date = Some(weekly[1].clone());
    let conflict = workbench.create_series(blocked).unwrap_err();
    assert_eq!(conflict.code, ErrorCode::Conflict);

    // ---- 修改整个学期：换节次 + 换教室，命中全部单周实例 ----
    let odd_slot = workbench
        .update_series(ScheduleSeriesUpdateRequest {
            semester_id: semester.id.clone(),
            weekday: target,
            slot: 4,
            from_date: Some(semester.start_date.clone()),
            new_slot: Some(5),
            room: Some("实验楼 201".to_owned()),
            ..ScheduleSeriesUpdateRequest::default()
        })
        .expect("update series");
    assert_eq!(odd_slot.affected, odd_dates.len());
    assert_eq!(odd_slot.skipped, 0);
    let moved: Vec<_> = workbench
        .schedule(whole_semester(&semester.id))
        .expect("list")
        .into_iter()
        .filter(|item| item.slot == 5)
        .collect();
    assert_eq!(moved.len(), odd_dates.len());
    assert!(moved.iter().all(|item| item.room.as_deref() == Some("实验楼 201")));

    // 目标节次整学期都被占：一行都改不动，实例保持原样
    let all_taken = workbench
        .update_series(ScheduleSeriesUpdateRequest {
            semester_id: semester.id.clone(),
            weekday: target,
            slot: 5,
            new_slot: Some(3),
            ..ScheduleSeriesUpdateRequest::default()
        })
        .unwrap_err();
    assert_eq!(all_taken.code, ErrorCode::NotFound);
    let still = workbench
        .schedule(whole_semester(&semester.id))
        .expect("list")
        .into_iter()
        .filter(|item| item.slot == 5)
        .count();
    assert_eq!(still, odd_dates.len());

    // ---- 只改某一天：普通 upsert 只动这一行 ----
    let one = &listed[1];
    let edited = workbench
        .upsert_schedule(ScheduleUpsertRequest {
            id: Some(one.id.clone()),
            semester_id: semester.id.clone(),
            occurrence_date: one.occurrence_date.clone(),
            slot: one.slot,
            class_id: Some(class.id.clone()),
            subject_id: Some("sub_chem".to_owned()),
            lesson_id: Some(lesson.id.clone()),
            start_time: None,
            end_time: None,
            room: Some("临时换到机房".to_owned()),
            is_recurring: None,
            weekday: None,
            notes: Some("只改这一天".to_owned()),
        })
        .expect("edit one occurrence");
    assert_eq!(edited.room.as_deref(), Some("临时换到机房"));
    let others = workbench
        .schedule(whole_semester(&semester.id))
        .expect("list")
        .into_iter()
        .filter(|item| item.slot == 3 && item.id != one.id)
        .collect::<Vec<_>>();
    assert_eq!(others.len(), weekly.len() - 1);
    assert!(others.iter().all(|item| item.room.as_deref() == Some("本班教室")));

    // ---- 删除：未上课的课节直接可删；已有课前记录的先给风险说明，确认后可删 ----
    let doomed = listed[2].id.clone();
    let deleted = workbench
        .delete_occurrence(&doomed, false)
        .expect("delete planned occurrence");
    assert_eq!(deleted, 1);
    assert!(
        !workbench
            .schedule(whole_semester(&semester.id))
            .expect("list")
            .iter()
            .any(|item| item.id == doomed),
        "软删除后不再出现在课表里"
    );

    let recorded = listed[3].id.clone();
    workbench
        .save_workflow(WorkflowUpsertRequest {
            occurrence_id: recorded.clone(),
            lesson_id: Some(lesson.id.clone()),
            stage: "pre".into(),
            content: serde_json::json!({"goals": "先做预习检测"}),
        })
        .expect("pre");
    let risk = workbench.delete_occurrence(&recorded, false).unwrap_err();
    assert_eq!(risk.code, ErrorCode::Conflict, "已有课前记录的课节：不直接删，先提示风险");
    let risk = risk.risk.expect("带风险说明");
    assert!(risk.impact.iter().any(|line| line.contains("1 条")), "{}", risk.impact.join("；"));
    assert!(risk.advice.contains("停课"), "推荐改用停课");
    assert!(
        workbench
            .schedule(whole_semester(&semester.id))
            .expect("list")
            .iter()
            .any(|item| item.id == recorded),
        "没确认前课节还在"
    );
    assert_eq!(workbench.delete_occurrence(&recorded, true).expect("force delete"), 1);
    assert!(
        !workbench
            .schedule(whole_semester(&semester.id))
            .expect("list")
            .iter()
            .any(|item| item.id == recorded),
        "确认后课节从课表移除"
    );
    assert_eq!(
        workbench.workflows(&recorded).expect("records kept").len(),
        1,
        "授课记录没有被级联删除"
    );

    // ---- 调整历史 ----
    let shifted = listed[4].id.clone();
    let target_date = days_to_ymd(ymd_to_days(&weekly[4]) + 1);
    workbench
        .apply_adjustment(ScheduleAdjustmentRequest {
            occurrence_id: shifted,
            adjustment_kind: "reschedule".into(),
            target_date: Some(target_date.clone()),
            target_slot: Some(2),
            substitute_teacher_id: None,
            new_room: None,
            reason: "教研活动".to_owned(),
        })
        .expect("reschedule");
    let history = workbench
        .adjustments(ScheduleAdjustmentListRequest::default())
        .expect("adjustment history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].adjustment_kind, "reschedule");
    assert_eq!(history[0].target_date.as_deref(), Some(target_date.as_str()));
    assert_eq!(history[0].subject_name.as_deref(), Some("化学"));
    assert_eq!(history[0].class_name.as_deref(), Some("初二（1）班"));

    // ---- 同教案授课记录：只认已保存的工作流快照 ----
    let before = workbench
        .lesson_workflow_history(&lesson.id, None)
        .expect("lesson history");
    assert_eq!(before.len(), 1, "只有 recorded 那一节有课前记录");
    assert_eq!(before[0].stage, "pre");
    assert_eq!(before[0].content["goals"], "先做预习检测");

    fixture.remove();
}

#[test]
fn todo_links_lesson_and_deletes_are_guarded() {
    let fixture = Fixture::new("t14-phase2-deletes");
    let repository = fixture.open();
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let workspace = WorkspaceService::new(repository.clone());
    let workbench = WorkbenchService::new(repository.clone());
    let textbooks = TextbookService::new(repository.clone());

    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("删除保护老师".into()),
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

    // ---- 教材 → 单元 ----
    let book = textbooks
        .upsert(TextbookUpsertRequest {
            id: None,
            subject_id: "sub_chem".to_owned(),
            name: "九年级化学 上册".to_owned(),
            edition: None,
            grade: None,
        })
        .expect("textbook");
    let unit = textbooks
        .upsert_chapter(ChapterUpsertRequest {
            id: None,
            textbook_id: Some(book.id.clone()),
            parent_id: None,
            title: "第三单元 物质构成的奥秘".to_owned(),
            seq: None,
            make_root: false,
        })
        .expect("unit");

    // ---- 一节课 + 一份关联它的教案 ----
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "分子的性质".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: None,
            textbook_id: Some(book.id.clone()),
            chapter_id: Some(unit.id.clone()),
            semester_id: Some(semester.id.clone()),
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("lesson");
    let occurrence = workbench
        .upsert_schedule(ScheduleUpsertRequest {
            id: None,
            semester_id: semester.id.clone(),
            occurrence_date: semester.start_date.clone(),
            slot: 1,
            class_id: None,
            subject_id: Some("sub_chem".to_owned()),
            lesson_id: Some(lesson.id.clone()),
            start_time: None,
            end_time: None,
            room: None,
            is_recurring: None,
            weekday: None,
            notes: None,
        })
        .expect("occurrence");

    // ---- 待办关联课节 ----
    let grading = workspace
        .admin_types()
        .expect("admin types")
        .into_iter()
        .find(|item| item.name == "批改与成绩")
        .expect("grading type");
    let task = workspace
        .upsert_admin_task(AdminTaskUpsertRequest {
            type_id: grading.id.clone(),
            title: "准备氧气演示实验".to_owned(),
            due_at: Some("2026-11-27".to_owned()),
            source_ref: Some(occurrence.id.clone()),
            ..AdminTaskUpsertRequest::default()
        })
        .expect("task");
    assert_eq!(task.source_ref.as_deref(), Some(occurrence.id.as_str()));
    assert_eq!(
        workspace
            .upsert_admin_task(AdminTaskUpsertRequest {
                type_id: grading.id.clone(),
                title: "关联不存在的课节".to_owned(),
                source_ref: Some("sched_missing".to_owned()),
                ..AdminTaskUpsertRequest::default()
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound,
        "关联的课节必须是真实存在的"
    );

    // ---- 教案：被未上课节引用时不直接删，先给风险说明；课节删除后可直接删（软删除，记录保留）----
    let lesson_risk = lessons
        .delete(LessonDeleteRequest { id: lesson.id.clone(), force: None })
        .unwrap_err();
    assert_eq!(lesson_risk.code, ErrorCode::Conflict);
    let lesson_risk = lesson_risk.risk.expect("lesson risk");
    assert!(
        lesson_risk.impact.iter().any(|line| line.contains("1 节")),
        "{}",
        lesson_risk.impact.join("；")
    );
    assert!(
        lessons
            .list(LessonListRequest::default())
            .expect("lessons")
            .iter()
            .any(|item| item.id == lesson.id),
        "没确认前教案还在"
    );
    workbench
        .delete_occurrence(&occurrence.id, false)
        .expect("delete occurrence");
    assert_eq!(
        lessons
            .delete(LessonDeleteRequest { id: lesson.id.clone(), force: None })
            .expect("delete lesson")
            .deleted,
        1
    );
    assert!(
        lessons
            .list(LessonListRequest::default())
            .expect("lessons")
            .iter()
            .all(|item| item.id != lesson.id),
        "软删除的教案不再出现在列表里"
    );

    // ---- 教材：下面还有章节时不直接删，先给风险说明；章节删完后可直接删 ----
    let book_risk = textbooks
        .delete_textbook(TextbookDeleteRequest { id: book.id.clone(), force: None })
        .unwrap_err();
    assert_eq!(book_risk.code, ErrorCode::Conflict);
    assert!(book_risk.risk.expect("textbook risk").impact.iter().any(|line| line.contains("1 个章节")));
    assert_eq!(textbooks.list(TextbookListRequest::default()).expect("list").len(), 1, "没确认前教材还在");
    textbooks
        .delete_chapter(ChapterDeleteRequest { id: unit.id.clone(), force: None })
        .expect("delete chapter");
    assert_eq!(
        textbooks
            .delete_textbook(TextbookDeleteRequest { id: book.id.clone(), force: None })
            .expect("delete textbook")
            .deleted,
        1
    );
    assert!(textbooks.list(TextbookListRequest::default()).expect("list").is_empty());
    assert_eq!(
        textbooks
            .delete_textbook(TextbookDeleteRequest { id: book.id.clone(), force: None })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    let _ = teacher;

    fixture.remove();
}

#[test]
fn attachment_list_shows_links_and_unlink_is_real() {
    let fixture = Fixture::new("t14-phase2-attachments");
    let repository = LocalRepository::new(
        Db::open_with_backup(&fixture.paths.database, &fixture.key, |_| Ok(()))
            .expect("open database"),
    );

    let (record, existed) = repository
        .put_attachment(&NewAttachment {
            id: "att_t14".to_owned(),
            sha256: "a".repeat(64),
            file_name: "氧气性质实验.docx".to_owned(),
            mime: Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_owned()),
            size_bytes: 2048,
            created_at: "2026-11-01T09:00:00+08:00".to_owned(),
        })
        .expect("put attachment");
    assert!(!existed, "首次写入是新附件");

    // 没有任何挂载：附件本身仍在列表里
    let empty = repository.attachment_links().expect("links");
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].attachment.id, record.id);
    assert_eq!(empty[0].link_id, "");

    let link_id = repository
        .link_attachment(&record.id, "other", "misc")
        .expect("link");
    let linked = repository.attachment_links().expect("links");
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].link_id, link_id);
    assert_eq!((linked[0].link_type.as_str(), linked[0].target_id.as_str()), ("other", "misc"));
    assert_eq!(linked[0].target_label, None, "other 类型没有可显示的对象名");

    // 解除关联是真删挂载关系，附件本体保留
    assert_eq!(repository.unlink_attachment(&link_id).expect("unlink"), 1);
    let after = repository.attachment_links().expect("links");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].link_id, "");
    assert_eq!(after[0].attachment.id, record.id);
    assert_eq!(repository.unlink_attachment(&link_id).expect("unlink again"), 0);

    fixture.remove();
}

/// 课程表权限原则：课程表是教师个人的工作安排。
/// 班主任班 / 任教班 / 没有任何关系的班级 / 不指定班级，都能排课、改课、删课；
/// 班主任与任教关系不再是排课的权限门槛；数据校验（班级必须真实存在、时段冲突）保留。
#[test]
fn schedule_owns_by_teacher_and_ignores_class_relationship() {
    let fixture = Fixture::new("t14-schedule-scope");
    let repository = fixture.open();
    let workstation = WorkstationService::new(repository.clone());
    let workbench = WorkbenchService::new(repository.clone());

    let teacher = workstation
        .update_teacher(TeacherUpdateRequest { name: Some("排课老师".into()), title: None })
        .expect("teacher");
    let year = workstation.years().expect("years").remove(0);
    let semester = workstation
        .semesters(Some(&year.id))
        .expect("semesters")
        .into_iter()
        .find(|item| item.is_current)
        .expect("current semester");
    let make_class = |name: &str, no: i64| {
        workstation
            .create_class(ClassCreateRequest {
                academic_year_id: year.id.clone(),
                name: name.into(),
                grade: "初三".into(),
                class_no: Some(no),
            })
            .expect("class")
    };
    let homeroom_class = make_class("初三2班", 2);
    let teaching_class = make_class("初三5班", 5);
    let unrelated_class = make_class("初三8班", 8);
    workstation
        .create_class_role(ClassRoleCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: homeroom_class.id.clone(),
            semester_id: semester.id.clone(),
            role: "homeroom".into(),
            is_acting: false,
            start_date: semester.start_date.clone(),
            end_date: None,
        })
        .expect("homeroom role");
    workstation
        .create_teaching_assignment(TeachingAssignmentCreateRequest {
            teacher_id: teacher.id.clone(),
            class_id: teaching_class.id.clone(),
            subject_id: "sub_chem".into(),
            semester_id: semester.id.clone(),
            assignment_kind: "regular".into(),
            start_date: semester.start_date.clone(),
            end_date: None,
            replaced_assignment_id: None,
            note: None,
        })
        .expect("teaching assignment");
    // unrelated_class 故意不建任何关系。

    let single = |date: &str, slot: i64, class_id: Option<&str>| ScheduleUpsertRequest {
        id: None,
        semester_id: semester.id.clone(),
        occurrence_date: date.to_owned(),
        slot,
        class_id: class_id.map(str::to_owned),
        subject_id: Some("sub_chem".to_owned()),
        lesson_id: None,
        start_time: None,
        end_time: None,
        room: None,
        is_recurring: None,
        weekday: None,
        notes: None,
    };
    let target = weekday(&semester.start_date);
    let weekly = matching_dates(&semester.start_date, &semester.end_date, target);
    let all = || workbench.schedule(ScheduleOccurrenceListRequest { semester_id: Some(semester.id.clone()), ..Default::default() }).expect("list");

    // ---- 单条新增：无关系班级 / 不指定班级 都成功 ----
    let unrelated_single = workbench.upsert_schedule(single(&weekly[0], 2, Some(&unrelated_class.id))).expect("no-relationship class");
    assert_eq!(unrelated_single.class_name.as_deref(), Some("初三8班"));
    let personal = workbench.upsert_schedule(single(&weekly[0], 3, None)).expect("personal course");
    assert_eq!(personal.class_id, None);

    // ---- 固定课程：班主任班 / 任教班 / 无关系班级 / 不指定班级 都成功 ----
    for (slot, class) in [(4, Some(&homeroom_class)), (5, Some(&teaching_class)), (6, Some(&unrelated_class)), (7, None)] {
        let created = workbench
            .create_series(series(&semester.id, target, slot, class.map(|item| item.id.as_str()), None, "all"))
            .expect("series regardless of relationship");
        assert_eq!(created.affected, weekly.len(), "slot {slot}");
    }
    let listed = all();
    assert_eq!(listed.len(), 2 + 4 * weekly.len(), "默认列表（不传 only_my_classes）能看到自己排的全部课程");
    assert!(listed.iter().any(|item| item.class_name.as_deref() == Some("初三8班")));

    // ---- 修改单条：换班级、清除班级关联 ----
    let moved = workbench
        .upsert_schedule(ScheduleUpsertRequest { id: Some(unrelated_single.id.clone()), ..single(&weekly[0], 2, Some(&homeroom_class.id)) })
        .expect("move to another class");
    assert_eq!(moved.id, unrelated_single.id);
    assert_eq!(moved.class_id.as_deref(), Some(homeroom_class.id.as_str()));
    let cleared = workbench
        .upsert_schedule(ScheduleUpsertRequest { id: Some(unrelated_single.id.clone()), ..single(&weekly[0], 2, None) })
        .expect("clear class");
    assert_eq!(cleared.class_id, None, "清除班级关联后变成个人事务课程");

    // ---- 修改整学期固定课程：改成另一个班级 ----
    let series_moved = workbench
        .update_series(ScheduleSeriesUpdateRequest {
            semester_id: semester.id.clone(),
            weekday: target,
            slot: 5,
            from_date: Some(semester.start_date.clone()),
            class_id_new: Some(unrelated_class.id.clone()),
            ..ScheduleSeriesUpdateRequest::default()
        })
        .expect("update series to unrelated class");
    assert_eq!(series_moved.affected, weekly.len());
    assert!(all().iter().filter(|item| item.slot == 5).all(|item| item.class_id.as_deref() == Some(unrelated_class.id.as_str())));

    // ---- 数据校验保留：班级必须真实存在；时段冲突仍然拦截 ----
    assert_eq!(
        workbench.upsert_schedule(single(&weekly[1], 2, Some("class-missing"))).unwrap_err().code,
        ErrorCode::NotFound,
        "班级档案不存在时提示先建班级"
    );
    assert_eq!(
        workbench.upsert_schedule(single(&weekly[0], 3, None)).unwrap_err().code,
        ErrorCode::Conflict,
        "同一节次已有课程仍然判冲突"
    );

    // ---- 删除：按业务规则执行，删后不再出现 ----
    assert_eq!(workbench.delete_occurrence(&cleared.id, false).expect("delete"), 1);
    assert!(all().iter().all(|item| item.id != cleared.id));
    assert_eq!(workbench.delete_occurrence(&cleared.id, false).unwrap_err().code, ErrorCode::NotFound);

    // ---- 关库重开（相当于重启软件）：数据保持一致 ----
    let before = all().len();
    drop(workbench);
    let reopened = WorkbenchService::new(fixture.open());
    let after = reopened
        .schedule(ScheduleOccurrenceListRequest { semester_id: Some(semester.id.clone()), ..Default::default() })
        .expect("list after reopen");
    assert_eq!(after.len(), before);
    assert!(after.iter().any(|item| item.class_name.as_deref() == Some("初三2班")));
    assert!(after.iter().any(|item| item.class_name.as_deref() == Some("初三8班")));
    assert!(after.iter().any(|item| item.class_id.is_none()));

    fixture.remove();
}
