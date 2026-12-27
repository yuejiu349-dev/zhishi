use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::repositories::schedule::{format_date, parse_date, weekday_of};
use zhishi_lib::services::contracts::{
    ClassCreateRequest, IdRequest, LessonCreateRequest, LessonSaveVersionRequest,
    LessonSetCurrentVersionRequest, QuickNoteCreateRequest, QuickNoteFileRequest,
    ScheduleOverrideCreateRequest, ScheduleRuleUpsertRequest, SessionRangeRequest,
    SessionUpdateRecordRequest, TeacherUpdateRequest, TeachingAssignmentCreateRequest,
};
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::schedule::ScheduleService;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

struct Fixture {
    workstation: Arc<WorkstationService>,
    lessons: Arc<LessonService>,
    schedule: Arc<ScheduleService>,
    semester_id: String,
    semester_start: String,
    semester_end: String,
    assignment_id: String,
}

fn setup() -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t12-schedule-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let workstation = Arc::new(WorkstationService::new(repository.clone()));
    let lessons = Arc::new(LessonService::new(repository.clone()));
    let schedule = Arc::new(ScheduleService::new(repository));

    let teacher = workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("李老师".into()),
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
            name: "初三（1）班".into(),
            grade: "初三".into(),
            class_no: Some(1),
        })
        .expect("class");
    let assignment = workstation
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

    Fixture {
        workstation,
        lessons,
        schedule,
        semester_id: semester.id.clone(),
        semester_start: semester.start_date.clone(),
        semester_end: semester.end_date.clone(),
        assignment_id: assignment.id,
    }
}

/// 学期开始后第一个指定星期的日期（YYYY-MM-DD）。
fn first_weekday_on_or_after(start: &str, weekday: i64) -> String {
    let mut days = parse_date(start).expect("semester start date");
    while weekday_of(days) != weekday {
        days += 1;
    }
    format_date(days)
}

fn lesson_content(objective: &str) -> serde_json::Value {
    serde_json::json!({ "objectives": objective, "keyPoints": ["重点"], "stages": [] })
}

#[test]
fn rules_materialize_sessions_with_lesson_version_snapshot() {
    let fixture = setup();
    // 教案：v1 → v2 并设为当前版本。
    let lesson = fixture
        .lessons
        .create(LessonCreateRequest {
            title: "氧气的性质".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: None,
            textbook_id: None,
            chapter_id: None,
            semester_id: Some(fixture.semester_id.clone()),
            teaching_assignment_id: Some(fixture.assignment_id.clone()),
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("lesson");
    let v1 = fixture
        .lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: lesson_content("v1"),
            source: None,
            parent_version_id: None,
            title: None,
            note: None,
        })
        .expect("v1");
    let v2 = fixture
        .lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: lesson_content("v2"),
            source: None,
            parent_version_id: Some(v1.version_id.clone()),
            title: None,
            note: None,
        })
        .expect("v2");
    fixture
        .lessons
        .set_current_version(LessonSetCurrentVersionRequest {
            lesson_id: lesson.id.clone(),
            version_id: v2.version_id.clone(),
        })
        .expect("set current v2");

    // 周二规则（学期内第一个周二），默认教案 = 上面的教案。
    let tuesday = first_weekday_on_or_after(&fixture.semester_start, 2);
    let rule = fixture
        .schedule
        .upsert_rule(ScheduleRuleUpsertRequest {
            id: None,
            teaching_assignment_id: fixture.assignment_id.clone(),
            semester_id: fixture.semester_id.clone(),
            weekday: 2,
            period_no: 1,
            start_time: "08:00".into(),
            end_time: "08:45".into(),
            room: Some("化学实验室".into()),
            default_lesson_id: Some(lesson.id.clone()),
            default_chapter_id: None,
            note: None,
        })
        .expect("rule");

    let sessions = fixture
        .schedule
        .sessions_day(&tuesday)
        .expect("sessions of tuesday");
    assert_eq!(sessions.len(), 1, "周二应生成恰好一节课");
    let session = &sessions[0];
    assert_eq!(session.rule_id.as_deref(), Some(rule.id.as_str()));
    assert_eq!(session.lesson_id.as_deref(), Some(lesson.id.as_str()));
    assert_eq!(
        session.lesson_version_id.as_deref(),
        Some(v2.version_id.as_str()),
        "实例应快照关联时的当前版本 v2"
    );
    assert_eq!(session.status, "planned");

    // 教案再改到 v3 并设为当前版本：已生成的实例快照不变。
    let v3 = fixture
        .lessons
        .save_version(LessonSaveVersionRequest {
            lesson_id: lesson.id.clone(),
            content: lesson_content("v3"),
            source: None,
            parent_version_id: Some(v2.version_id.clone()),
            title: None,
            note: None,
        })
        .expect("v3");
    fixture
        .lessons
        .set_current_version(LessonSetCurrentVersionRequest {
            lesson_id: lesson.id.clone(),
            version_id: v3.version_id.clone(),
        })
        .expect("set current v3");
    let sessions_after = fixture.schedule.sessions_day(&tuesday).expect("sessions again");
    assert_eq!(
        sessions_after[0].lesson_version_id.as_deref(),
        Some(v2.version_id.as_str()),
        "教案后续修改不得改变已物化实例的版本快照"
    );
}

#[test]
fn override_cancel_and_reschedule_do_not_destroy_rule() {
    let fixture = setup();
    let wednesday = first_weekday_on_or_after(&fixture.semester_start, 3);
    let rule = fixture
        .schedule
        .upsert_rule(ScheduleRuleUpsertRequest {
            id: None,
            teaching_assignment_id: fixture.assignment_id.clone(),
            semester_id: fixture.semester_id.clone(),
            weekday: 3,
            period_no: 2,
            start_time: "09:00".into(),
            end_time: "09:45".into(),
            room: None,
            default_lesson_id: None,
            default_chapter_id: None,
            note: None,
        })
        .expect("rule");
    let _ = fixture.schedule.sessions_day(&wednesday).expect("materialize");

    // 停课：当天实例 cancelled，规则本体仍在。
    let cancel = fixture
        .schedule
        .create_override(ScheduleOverrideCreateRequest {
            rule_id: Some(rule.id.clone()),
            teaching_assignment_id: None,
            class_id: None,
            subject_id: None,
            semester_id: fixture.semester_id.clone(),
            session_date: wednesday.clone(),
            override_type: "cancelled".into(),
            new_date: None,
            new_period_no: None,
            new_start_time: None,
            new_end_time: None,
            substitute_teacher_id: None,
            substitute_name: None,
            room: None,
            note: Some("学校运动会".into()),
        })
        .expect("cancel override");
    let sessions = fixture.schedule.sessions_day(&wednesday).expect("sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].status, "cancelled");
    let rules = fixture
        .schedule
        .list_rules(zhishi_lib::services::contracts::ScheduleRuleListRequest {
            semester_id: Some(fixture.semester_id.clone()),
        })
        .expect("rules");
    assert_eq!(rules.len(), 1, "停课调整不得删除基础规则");

    // 撤销停课：实例恢复 planned。
    fixture
        .schedule
        .delete_override(IdRequest { id: cancel.id.clone() })
        .expect("delete override");
    let sessions = fixture.schedule.sessions_day(&wednesday).expect("sessions");
    assert_eq!(sessions[0].status, "planned");

    // 调课：原日期不再有课，新日期出现一节。
    let friday = format_date(parse_date(&wednesday).unwrap() + 2);
    fixture
        .schedule
        .create_override(ScheduleOverrideCreateRequest {
            rule_id: Some(rule.id.clone()),
            teaching_assignment_id: None,
            class_id: None,
            subject_id: None,
            semester_id: fixture.semester_id.clone(),
            session_date: wednesday.clone(),
            override_type: "reschedule".into(),
            new_date: Some(friday.clone()),
            new_period_no: None,
            new_start_time: None,
            new_end_time: None,
            substitute_teacher_id: None,
            substitute_name: None,
            room: None,
            note: None,
        })
        .expect("reschedule override");
    let origin = fixture.schedule.sessions_day(&wednesday).expect("origin day");
    assert!(
        origin.iter().all(|item| item.status == "cancelled"),
        "调课后原日期只应剩 cancelled 占位或无课"
    );
    let moved = fixture.schedule.sessions_day(&friday).expect("new day");
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].status, "planned");
    assert_eq!(moved[0].rule_id.as_deref(), Some(rule.id.as_str()));
}

#[test]
fn prep_task_sync_is_idempotent_and_completion_flows() {
    let fixture = setup();
    let thursday = first_weekday_on_or_after(&fixture.semester_start, 4);
    fixture
        .schedule
        .upsert_rule(ScheduleRuleUpsertRequest {
            id: None,
            teaching_assignment_id: fixture.assignment_id.clone(),
            semester_id: fixture.semester_id.clone(),
            weekday: 4,
            period_no: 3,
            start_time: "10:00".into(),
            end_time: "10:45".into(),
            room: None,
            default_lesson_id: None,
            default_chapter_id: None,
            note: None,
        })
        .expect("rule");
    let range = SessionRangeRequest {
        from_date: thursday.clone(),
        to_date: thursday.clone(),
    };
    let first = fixture.schedule.task_sync_prep(range.clone()).expect("sync 1");
    assert_eq!(first.created, 1, "首次同步应生成 1 条备课任务");
    let second = fixture.schedule.task_sync_prep(range).expect("sync 2");
    assert_eq!(second.created, 0, "重复同步不得重复生成备课任务");

    let tasks = fixture.schedule.tasks_today(&thursday).expect("today tasks");
    let prep = tasks
        .iter()
        .find(|task| task.category == "prep")
        .expect("prep task exists");
    assert_eq!(prep.source, "schedule");
    assert_eq!(prep.status, "todo");

    // 完成这节课后，其备课任务自动完成。
    let sessions = fixture.schedule.sessions_day(&thursday).expect("sessions");
    fixture
        .schedule
        .session_complete(IdRequest {
            id: sessions[0].id.clone(),
        })
        .expect("complete session");
    let tasks_after = fixture.schedule.tasks_today(&thursday).expect("tasks after");
    let prep_after = tasks_after
        .iter()
        .find(|task| task.id == prep.id)
        .expect("prep task still listed");
    assert_eq!(prep_after.status, "done");
}

#[test]
fn leftovers_come_from_previous_done_session_and_notes_file_to_tasks() {
    let fixture = setup();
    let monday1 = first_weekday_on_or_after(&fixture.semester_start, 1);
    let monday2 = format_date(parse_date(&monday1).unwrap() + 7);
    fixture
        .schedule
        .upsert_rule(ScheduleRuleUpsertRequest {
            id: None,
            teaching_assignment_id: fixture.assignment_id.clone(),
            semester_id: fixture.semester_id.clone(),
            weekday: 1,
            period_no: 1,
            start_time: "08:00".into(),
            end_time: "08:45".into(),
            room: None,
            default_lesson_id: None,
            default_chapter_id: None,
            note: None,
        })
        .expect("rule");
    let first = fixture.schedule.sessions_day(&monday1).expect("week1")[0].clone();
    fixture
        .schedule
        .session_update_record(SessionUpdateRecordRequest {
            session_id: first.id.clone(),
            actual_progress: Some("讲完课题 1".into()),
            unfinished: Some("实验步骤 3 未讲".into()),
            reflection: None,
            next_adjustments: Some("先补实验再讲新课".into()),
            observations: None,
            homework: None,
            class_adjustments: None,
        })
        .expect("record");
    fixture
        .schedule
        .session_complete(IdRequest { id: first.id.clone() })
        .expect("complete");

    let second = fixture.schedule.sessions_day(&monday2).expect("week2")[0].clone();
    let leftovers = fixture
        .schedule
        .session_leftovers(IdRequest { id: second.id })
        .expect("leftovers");
    assert_eq!(leftovers.previous_session_id.as_deref(), Some(first.id.as_str()));
    assert_eq!(leftovers.unfinished.as_deref(), Some("实验步骤 3 未讲"));
    assert_eq!(leftovers.next_adjustments.as_deref(), Some("先补实验再讲新课"));

    // 随手记归档为工作任务。
    let note = fixture
        .schedule
        .note_create(QuickNoteCreateRequest {
            content: "三班配平错误率高，下节课先订正".into(),
        })
        .expect("note");
    let filed = fixture
        .schedule
        .note_file(QuickNoteFileRequest {
            note_id: note.id.clone(),
            target: "work_task".into(),
            category: None,
        })
        .expect("file note");
    assert_eq!(filed.filed_kind.as_deref(), Some("work_task"));
    let tasks = fixture
        .schedule
        .tasks(zhishi_lib::services::contracts::WorkTaskListRequest {
            status: None,
            category: None,
            date: None,
            include_done: Some(true),
        })
        .expect("tasks");
    assert!(
        tasks.iter().any(|task| task.source_ref_id.as_deref() == Some(note.id.as_str())),
        "归档生成的任务应回链随手记"
    );
    let _ = fixture.workstation;
    let _ = &fixture.semester_end;
}
