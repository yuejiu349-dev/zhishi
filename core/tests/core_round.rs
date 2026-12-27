//! 全新工程核心集成测试：在临时目录里跑完整业务闭环
use zhishi_core::ai::{AiTransport, ChatMessage, ChatReply};
use zhishi_core::library::ImportLine;
use zhishi_core::{Core, CoreError};

struct MockTransport;
impl AiTransport for MockTransport {
    fn chat(&self, _base: &str, _key: &str, _model: &str, _msgs: &[ChatMessage]) -> zhishi_core::Result<ChatReply> {
        Ok(ChatReply { content: "整理完成".into(), tokens_in: Some(10), tokens_out: Some(5), request_id: String::new() })
    }
}

fn open_core() -> (tempfile::TempDir, Core) {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), "test-pass-123").unwrap();
    (dir, core)
}

/// 搭一个最小教学场景：教师/学年/学科/班级/任教关系，返回各 id
struct Fixture {
    teacher: String,
    semester: String,
    subject: String,
    class: String,
    assignment: String,
}

fn fixture(core: &Core) -> Fixture {
    let t = core.create_teacher("张老师", None, None).unwrap();
    let y = core.create_academic_year("2025-2026学年", "2026-01-01", "2026-06-30", "2026-01-31", "2026-02-01").unwrap();
    let sem = core.list_semesters().unwrap().into_iter().find(|s| s.academic_year_id == y.id && s.is_current).unwrap();
    let sub = core.create_subject("CHEM", "化学", "junior").unwrap();
    let cls = core.create_class("初三（2）班", Some("九年级"), Some(&y.id)).unwrap();
    let asg = core.create_assignment(&t.id, &cls.id, Some(&sub.id), Some(&sem.id), "subject").unwrap();
    Fixture { teacher: t.id, semester: sem.id, subject: sub.id, class: cls.id, assignment: asg.id }
}

#[test]
fn schema_builds_and_base_data() {
    let (_d, core) = open_core();
    assert_eq!(core.schema_version().unwrap(), 1);
    let f = fixture(&core);
    // 学生导入 + 转班历史
    let (ok, errs) = core.import_students_paste(&f.class, "李明,001,男\n王芳,002,女", "2026-01-05").unwrap();
    assert_eq!(ok, 2);
    assert!(errs.is_empty());
    let students = core.list_students(Some(&f.class)).unwrap();
    assert_eq!(students.len(), 2);
    let cls2 = core.create_class("初三（3）班", Some("九年级"), None).unwrap();
    core.transfer_student(&students[0].id, &cls2.id, "2026-03-01", Some("分班调整")).unwrap();
    let hist = core.student_history(&students[0].id).unwrap();
    assert_eq!(hist.len(), 2);
    assert!(hist[0].end_date.is_some());
    assert!(hist[1].end_date.is_none());
    assert_eq!(core.list_students(Some(&f.class)).unwrap().len(), 1);
    assert_eq!(core.list_students(Some(&cls2.id)).unwrap().len(), 1);
}

#[test]
fn textbook_catalog_import_and_lesson_versions() {
    let (_d, core) = open_core();
    let f = fixture(&core);
    let tb = core.create_textbook("九年级化学上册", Some(&f.subject), Some("人教版"), Some("九年级")).unwrap();
    let lines = core.parse_catalog_text("第三单元 物质构成的奥秘\n  课题1 分子和原子\n  课题2 原子的结构\n第四单元 自然界的水\n  课题1 爱护水资源");
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[1].depth, 1);
    let created = core.apply_catalog_import(&tb.id, &lines).unwrap();
    assert_eq!(created.len(), 5);
    let chapters = core.list_chapters(&tb.id).unwrap();
    let topic = chapters.iter().find(|c| c.title.contains("分子和原子")).unwrap();
    assert!(topic.parent_id.is_some());
    // 教案 V1 → V2 → 恢复 V1 生成 V3
    let lesson = core.create_lesson(Some(&f.teacher), "分子和原子第一课时教案", Some(&f.subject), Some(&tb.id), Some(&topic.id), None,
        r#"[{"title":"教学目标","body":"理解分子原子"}]"#, None).unwrap();
    assert_eq!(lesson.current_version_no, 1);
    let v2 = core.update_lesson(&lesson.id, "分子和原子第一课时教案", r#"[{"title":"教学目标","body":"理解分子原子"},{"title":"实验","body":"品红扩散"}]"#, Some("增加课堂实验")).unwrap();
    assert_eq!(v2.version_no, 2);
    let v3 = core.restore_lesson_version(&lesson.id, &lesson.current_version_id.clone().unwrap_or_default()).unwrap_or_else(|_| {
        // current 已是 V2，这里恢复 V1：先取 V1 的 id
        let versions = core.list_lesson_versions(&lesson.id).unwrap();
        core.restore_lesson_version(&lesson.id, &versions[0].id).unwrap()
    });
    assert_eq!(v3.version_no, 3);
    assert!(v3.content_json.contains("教学目标"));
    assert_eq!(core.list_lesson_versions(&lesson.id).unwrap().len(), 3);
    // 被引用章节不能删
    let err = core.delete_chapter(&topic.id).unwrap_err();
    assert_eq!(err.code, "E_REFERENCED");
    let _ = ImportLine { depth: 0, title: "x".into() };
}

#[test]
fn schedule_materialize_override_and_snapshot() {
    let (_d, core) = open_core();
    let f = fixture(&core);
    let lesson = core.create_lesson(Some(&f.teacher), "分子和原子教案", Some(&f.subject), None, None, None,
        r#"[{"title":"目标","body":"V1内容"}]"#, None).unwrap();
    let v1_id = lesson.current_version_id.clone().unwrap();
    // 每周一第 1 节
    let rule = core.create_rule(&f.semester, &f.assignment, 1, 1, "08:00", "08:45", Some("实验室1"), Some(&lesson.id), 1).unwrap();
    let sessions = core.materialize_sessions("2026-01-05", "2026-01-11").unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].date, "2026-01-05");
    assert_eq!(sessions[0].lesson_version_id.as_deref(), Some(v1_id.as_str()));
    // 教案改版后，已物化实例的快照不变
    core.update_lesson(&lesson.id, "分子和原子教案", r#"[{"title":"目标","body":"V2内容"}]"#, None).unwrap();
    let again = core.list_sessions("2026-01-05", "2026-01-11").unwrap();
    assert_eq!(again[0].lesson_version_id.as_deref(), Some(v1_id.as_str()));
    let snap = core.get_lesson_version(&v1_id).unwrap();
    assert!(snap.content_json.contains("V1内容"));
    // 停课调整：实例变 cancelled，规则本身不动
    core.create_override(Some(&rule.id), "2026-01-12", "cancel", None, None, None, None, None, Some("运动会")).unwrap();
    let jan12 = core.materialize_sessions("2026-01-12", "2026-01-12").unwrap();
    assert_eq!(jan12.len(), 1);
    assert_eq!(jan12[0].status, "cancelled");
    assert_eq!(core.list_rules(Some(&f.semester)).unwrap().len(), 1);
    // 调课：1月19日（周一）调到1月21日（周三）
    core.create_override(Some(&rule.id), "2026-01-19", "swap", Some("2026-01-21"), None, None, None, None, None).unwrap();
    let week = core.materialize_sessions("2026-01-19", "2026-01-25").unwrap();
    assert!(week.iter().all(|s| s.date != "2026-01-19"), "调课后原日期不应有课：{week:?}");
    assert!(week.iter().any(|s| s.date == "2026-01-21"), "调课后新日期应有课：{week:?}");
}

#[test]
fn session_flow_and_leftovers() {
    let (_d, core) = open_core();
    let f = fixture(&core);
    let rule = core.create_rule(&f.semester, &f.assignment, 1, 1, "08:00", "08:45", None, None, 1).unwrap();
    let _ = rule;
    let s1 = core.materialize_sessions("2026-01-05", "2026-01-05").unwrap().remove(0);
    core.session_save_record(&s1.id, Some("讲授了分子和原子"), Some("练习第3题没讲完"), Some("实验效果良好"), Some("下节先讲练习"), None, Some("课后习题1-4"), true).unwrap();
    let s2 = core.materialize_sessions("2026-01-12", "2026-01-12").unwrap().remove(0);
    let prev = core.previous_session(&s2.id).unwrap().expect("应有上一节课");
    assert_eq!(prev.id, s1.id);
    assert_eq!(prev.unfinished.as_deref(), Some("练习第3题没讲完"));
    assert_eq!(prev.next_adjustments.as_deref(), Some("下节先讲练习"));
    let hist = core.class_subject_history(&f.class, Some(&f.subject), 10).unwrap();
    assert_eq!(hist.len(), 1);
}

#[test]
fn prep_task_sync_is_idempotent() {
    let (_d, core) = open_core();
    let f = fixture(&core);
    core.create_rule(&f.semester, &f.assignment, 1, 1, "08:00", "08:45", None, None, 1).unwrap();
    let n1 = core.sync_prep_tasks(Some(&f.teacher), "2026-01-05", 7).unwrap();
    assert_eq!(n1, 2, "7 天内有 2 个周一（1月5日、1月12日），应生成 2 条备课任务");
    let n2 = core.sync_prep_tasks(Some(&f.teacher), "2026-01-05", 7).unwrap();
    assert_eq!(n2, 0, "重复同步不应重复生成");
    let tasks = core.list_tasks(false).unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].category, "prep");
    assert_eq!(tasks[0].source, "schedule_auto");
    // 随手记 → 归档为任务
    let note = core.create_note(Some(&f.teacher), "记得订购实验器材").unwrap();
    let task = core.file_note_as_task(&note.id, Some(&f.teacher), "classwork").unwrap();
    assert!(task.title.contains("订购实验器材"));
    assert_eq!(core.list_notes().unwrap()[0].status, "filed");
}

#[test]
fn attachment_round_trip() {
    let (dir, core) = open_core();
    let src = dir.path().join("课件 1.pptx");
    std::fs::write(&src, b"fake-pptx-content-123").unwrap();
    let att = core.import_attachment(src.to_str().unwrap()).unwrap();
    assert_eq!(att.size_bytes, 21);
    // 落盘的是密文，不含明文
    let blob = std::fs::read(dir.path().join("attachments").join(format!("{}.bin", att.sha256))).unwrap();
    assert!(!blob.windows(4).any(|w| w == b"fake"));
    // 去重
    let att2 = core.import_attachment(src.to_str().unwrap()).unwrap();
    assert_eq!(att.id, att2.id);
    assert_eq!(core.list_attachments().unwrap().len(), 1);
    // 关联/解挂走真命令
    let link_id = core.link_attachment(&att.id, "session", "ses_x").unwrap();
    assert_eq!(core.list_attachment_links(&att.id).unwrap().len(), 1);
    core.unlink_attachment(&link_id).unwrap();
    assert_eq!(core.list_attachment_links(&att.id).unwrap().len(), 0);
    // 导出往返 + 哈希校验
    let out = dir.path().join("out.pptx");
    core.export_attachment(&att.id, out.to_str().unwrap()).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"fake-pptx-content-123");
    // 不存在的文件给出中文错误
    let err = core.import_attachment("D:\\不存在\\文件.pdf").unwrap_err();
    assert!(err.message.contains("不存在"));
}

#[test]
fn ai_grant_enforcement_with_mock() {
    let (_d, core) = open_core();
    let f = fixture(&core);
    let p = core.save_provider(None, "DeepSeek", "openai_compatible", "https://api.deepseek.com", "deepseek-chat", Some("sk-test-key"), true).unwrap();
    assert!(p.has_key);
    // 列表不回传密钥
    assert!(core.list_providers().unwrap()[0].has_key);
    let msgs = vec![ChatMessage { role: "user".into(), content: "整理今天的工作".into() }];
    let preview = core.chat_preview(&p.id, "organize_today", &msgs, true).unwrap();
    assert!(preview.payload_json.contains("deepseek-chat"));
    // 无授权 → 拒绝
    let err = core.chat_send(&p.id, Some(&f.teacher), "organize_today", &msgs, true, None, &MockTransport).unwrap_err();
    assert_eq!(err.code, "E_GRANT_REQUIRED");
    // 授权与 payload 哈希一致 → 放行，且授权一次性
    let grant = core.create_grant(Some(&f.teacher), "organize_today", &preview.payload_hash, false, 10).unwrap();
    let reply = core.chat_send(&p.id, Some(&f.teacher), "organize_today", &msgs, true, Some(&grant.id), &MockTransport).unwrap();
    assert_eq!(reply.content, "整理完成");
    let err2 = core.chat_send(&p.id, Some(&f.teacher), "organize_today", &msgs, true, Some(&grant.id), &MockTransport).unwrap_err();
    assert_eq!(err2.code, "E_GRANT_INVALID");
    // 不涉及学生数据 → 无需授权
    let reply2 = core.chat_send(&p.id, Some(&f.teacher), "general", &msgs, false, None, &MockTransport).unwrap();
    assert_eq!(reply2.content, "整理完成");
    // 连通性测试（mock）
    assert!(core.test_provider(&p.id, &MockTransport).unwrap());
    let _ = CoreError::validation("x");
}

#[test]
fn backup_round_trip_and_wrong_password() {
    let (dir, core) = open_core();
    let f = fixture(&core);
    core.create_student("备份测试学生", Some("099"), None, Some(&f.class), "2026-01-05").unwrap();
    let src = dir.path().join("教案.docx");
    std::fs::write(&src, b"docx-bytes").unwrap();
    let att = core.import_attachment(src.to_str().unwrap()).unwrap();
    let zip_path = dir.path().join("backup.zip");
    core.export_backup(zip_path.to_str().unwrap(), "backup-pw-1").unwrap();
    // 口令错 → 恢复失败
    let dir2 = tempfile::tempdir().unwrap();
    let bad = Core::restore_backup(zip_path.to_str().unwrap(), "wrong-pw-9", dir2.path(), "new-pass-1");
    assert!(bad.is_err(), "错口令必须打不开");
    // 口令对 → 数据逐项回来
    let dir3 = tempfile::tempdir().unwrap();
    let restored = Core::restore_backup(zip_path.to_str().unwrap(), "backup-pw-1", dir3.path(), "new-pass-1").unwrap();
    assert_eq!(restored.list_teachers().unwrap().len(), 1);
    assert_eq!(restored.list_students(None).unwrap().len(), 1);
    assert_eq!(restored.list_attachments().unwrap().len(), 1);
    let out = dir3.path().join("restored.docx");
    restored.export_attachment(&att.id, out.to_str().unwrap()).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"docx-bytes");
    // 恢复后的库用新口令可再打开
    let reopened = Core::open(dir3.path(), "new-pass-1").unwrap();
    assert_eq!(reopened.list_teachers().unwrap().len(), 1);
}
