//! T13 教材 / 章节树（课时 = 叶子章节）CRUD：教材停用≠删除、同级重名、环检测、
//! 跨教材移动被拒、关联教案的章节不可删、lesson_list 按教材/章节过滤、关闭重开持久化。

use std::sync::Arc;
use zhishi_lib::crypto::random_bytes;
use zhishi_lib::db::{Db, DB_KEY_LEN};
use zhishi_lib::repositories::core::LocalRepository;
use zhishi_lib::services::contracts::{
    ChapterDeleteRequest, ChapterTreeRequest, ChapterUpsertRequest, LessonCreateRequest,
    LessonListRequest, TeacherUpdateRequest, TextbookArchiveRequest, TextbookDeleteRequest,
    TextbookListRequest, TextbookUpsertRequest,
};
use zhishi_lib::services::error::ErrorCode;
use zhishi_lib::services::lesson::LessonService;
use zhishi_lib::services::repository::Repository;
use zhishi_lib::services::textbook::TextbookService;
use zhishi_lib::services::workstation::WorkstationService;
use zhishi_lib::services::DataPaths;

fn textbook(name: &str, edition: Option<&str>) -> TextbookUpsertRequest {
    TextbookUpsertRequest {
        id: None,
        subject_id: "sub_chem".to_owned(),
        name: name.to_owned(),
        edition: edition.map(str::to_owned),
        grade: Some("初三".to_owned()),
    }
}

fn chapter(textbook_id: Option<&str>, parent_id: Option<&str>, title: &str) -> ChapterUpsertRequest {
    ChapterUpsertRequest {
        id: None,
        textbook_id: textbook_id.map(str::to_owned),
        parent_id: parent_id.map(str::to_owned),
        title: title.to_owned(),
        seq: None,
        make_root: false,
    }
}

fn renamed(id: &str, title: &str) -> ChapterUpsertRequest {
    ChapterUpsertRequest {
        id: Some(id.to_owned()),
        textbook_id: None,
        parent_id: None,
        title: title.to_owned(),
        seq: None,
        make_root: false,
    }
}

fn node<'a>(
    nodes: &'a [zhishi_lib::services::contracts::ChapterNodeDto],
    id: &str,
) -> Option<&'a zhishi_lib::services::contracts::ChapterNodeDto> {
    nodes
        .iter()
        .find(|item| item.id == id)
        .or_else(|| nodes.iter().find_map(|item| node(&item.children, id)))
}

#[test]
fn textbook_chapter_tree_crud_archive_and_reopen() {
    let root = std::env::temp_dir().join(format!(
        "zhishi-t13-textbook-{}",
        hex::encode(random_bytes(8))
    ));
    let paths = DataPaths::new(&root);
    std::fs::create_dir_all(&paths.attachments).expect("attachments dir");
    let key: [u8; DB_KEY_LEN] = random_bytes(DB_KEY_LEN).try_into().expect("32 byte key");
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("open fresh"),
    ));
    let workstation = WorkstationService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());
    let textbooks = TextbookService::new(repository.clone());

    workstation
        .update_teacher(TeacherUpdateRequest {
            name: Some("化学老师".into()),
            title: None,
        })
        .expect("teacher");

    // ---- 教材：新建 / 重名 / 校验 ----
    assert!(
        textbooks
            .list(TextbookListRequest::default())
            .expect("empty list")
            .is_empty()
    );
    let book = textbooks.upsert(textbook("九年级化学 上册", Some("人教版"))).expect("textbook");
    assert!(!book.is_archived);
    assert_eq!(book.subject_id, "sub_chem");
    assert!(book.subject_name.is_some());
    assert_eq!((book.chapter_count, book.lesson_count), (0, 0));

    assert_eq!(
        textbooks
            .upsert(textbook("九年级化学 上册", Some("人教版")))
            .unwrap_err()
            .code,
        ErrorCode::Conflict,
        "同学科同名同版本重复"
    );
    assert_eq!(
        textbooks.upsert(TextbookUpsertRequest {
            subject_id: "sub_missing".into(),
            ..textbook("无学科教材", None)
        })
        .unwrap_err()
        .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        textbooks.upsert(textbook("   ", None)).unwrap_err().code,
        ErrorCode::Validation
    );

    // ---- 章节树：单元 → 课时（叶子）----
    let unit = textbooks
        .upsert_chapter(chapter(Some(&book.id), None, "第三单元 物质构成的奥秘"))
        .expect("unit");
    assert_eq!(unit.seq, 1);
    assert!(unit.is_period, "还没有子节点时它就是一片可排课的课时");
    assert!(unit.parent_id.is_none());

    let period = textbooks
        .upsert_chapter(chapter(Some(&book.id), Some(&unit.id), "课题1 分子和原子"))
        .expect("period");
    assert_eq!(period.seq, 1);
    assert_eq!(period.parent_id.as_deref(), Some(unit.id.as_str()));
    assert!(period.is_period);
    let period2 = textbooks
        .upsert_chapter(chapter(Some(&book.id), Some(&unit.id), "课题2 原子的结构"))
        .expect("period 2");
    assert_eq!(period2.seq, 2);
    let unit2 = textbooks
        .upsert_chapter(chapter(Some(&book.id), None, "第四单元 自然界的水"))
        .expect("unit 2");
    assert_eq!(unit2.seq, 2, "同级自动顺延");

    assert_eq!(
        textbooks
            .upsert_chapter(chapter(Some(&book.id), Some(&unit.id), "课题2 原子的结构"))
            .unwrap_err()
            .code,
        ErrorCode::Conflict,
        "同级同名被拒"
    );
    assert_eq!(
        textbooks
            .upsert_chapter(chapter(Some(&book.id), Some("chapter-missing"), "孤儿章节"))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        textbooks
            .upsert_chapter(chapter(None, None, "没有教材的章节"))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                seq: Some(-1),
                ..chapter(Some(&book.id), None, "序号不合法")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        textbooks
            .upsert_chapter(chapter(Some(&book.id), None, "  "))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    let tree = textbooks
        .chapter_tree(ChapterTreeRequest {
            textbook_id: Some(book.id.clone()),
            ..ChapterTreeRequest::default()
        })
        .expect("tree");
    assert_eq!(tree.len(), 2);
    assert_eq!(tree[0].id, unit.id);
    assert!(!tree[0].is_period, "有了子节点后它不再是一节课时");
    assert_eq!(tree[0].children.len(), 2);
    assert_eq!(tree[0].children[0].id, period.id);
    assert_eq!(tree[0].children[1].id, period2.id);
    assert_eq!(tree[1].id, unit2.id);
    assert!(tree[1].is_period);
    assert!(tree[0].children.iter().all(|item| item.children.is_empty()));

    // ---- 改名 / 移动 / 环 ----
    let renamed_period = textbooks
        .upsert_chapter(renamed(&period.id, "课题1 分子和原子（修订）"))
        .expect("rename");
    assert_eq!(renamed_period.title, "课题1 分子和原子（修订）");
    assert_eq!(renamed_period.parent_id.as_deref(), Some(unit.id.as_str()), "改名不改变层级");
    assert_eq!(renamed_period.seq, 1);

    let promoted = textbooks
        .upsert_chapter(ChapterUpsertRequest {
            make_root: true,
            ..renamed(&period2.id, "课题2 原子的结构")
        })
        .expect("move to root");
    assert!(promoted.parent_id.is_none(), "make_root 把章节提到根层级");
    assert_eq!(promoted.seq, 3, "移动后在新层级末尾顺延");

    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                parent_id: Some(period.id.clone()),
                ..renamed(&unit.id, "第三单元 物质构成的奥秘")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation,
        "不能把章节移到自己的子章节下面"
    );
    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                parent_id: Some(period.id.clone()),
                ..renamed(&period.id, "课题1 分子和原子（修订）")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation,
        "不能把章节移到自己下面"
    );
    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                parent_id: Some("chapter-missing".into()),
                ..renamed(&period.id, "课题1 分子和原子（修订）")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        textbooks
            .upsert_chapter(renamed("chapter-missing", "不存在的章节"))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // ---- 跨教材移动 / 他人教材的父节点 ----
    let book2 = textbooks
        .upsert(textbook("九年级化学 下册", Some("人教版")))
        .expect("textbook 2");
    let foreign = textbooks
        .upsert_chapter(chapter(Some(&book2.id), None, "第八单元 金属和金属材料"))
        .expect("foreign chapter");
    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                textbook_id: Some(book2.id.clone()),
                ..renamed(&period.id, "课题1 分子和原子（修订）")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation,
        "章节不能跨教材移动"
    );
    assert_eq!(
        textbooks
            .upsert_chapter(ChapterUpsertRequest {
                parent_id: Some(foreign.id.clone()),
                ..renamed(&period.id, "课题1 分子和原子（修订）")
            })
            .unwrap_err()
            .code,
        ErrorCode::Validation,
        "父章节必须属于同一本教材"
    );
    assert_eq!(
        node(
            &textbooks
                .chapter_tree(ChapterTreeRequest::default())
                .expect("all trees"),
            &foreign.id
        )
        .expect("foreign kept")
        .title,
        "第八单元 金属和金属材料"
    );

    // ---- 关联教案：课时可挂教案；挂了之后删除会先给风险说明，确认后可删 ----
    let lesson = lessons
        .create(LessonCreateRequest {
            title: "分子和原子".into(),
            subject_id: "sub_chem".into(),
            scope_type: None,
            scope_id: None,
            grade: Some("初三".into()),
            textbook_id: Some(book.id.clone()),
            chapter_id: Some(period.id.clone()),
            semester_id: None,
            teaching_assignment_id: None,
            template_id: None,
            lesson_date: None,
            visibility: None,
        })
        .expect("lesson under period");
    assert_eq!(lesson.chapter_id.as_deref(), Some(period.id.as_str()));

    let linked = textbooks
        .delete_chapter(ChapterDeleteRequest {
            id: period.id.clone(),
            force: None,
        })
        .unwrap_err();
    assert_eq!(linked.code, ErrorCode::Conflict, "已关联教案的课时：不直接删，先提示风险");
    let risk = linked.risk.expect("带风险说明");
    assert!(risk.impact.iter().any(|line| line.contains("1 份教案")), "{}", risk.impact.join("；"));
    assert!(!risk.reversible);
    assert!(
        node(
            &textbooks
                .chapter_tree(ChapterTreeRequest {
                    textbook_id: Some(book.id.clone()),
                    ..ChapterTreeRequest::default()
                })
                .expect("tree"),
            &period.id
        )
        .is_some(),
        "没确认前课时还在"
    );
    let unit_risk = textbooks
        .delete_chapter(ChapterDeleteRequest {
            id: unit.id.clone(),
            force: None,
        })
        .unwrap_err();
    assert_eq!(unit_risk.code, ErrorCode::Conflict, "还有子章节的单元：先提示风险");
    assert!(unit_risk.risk.is_some());
    assert_eq!(
        textbooks
            .delete_chapter(ChapterDeleteRequest {
                id: "chapter-missing".into(),
                force: None,
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        textbooks
            .delete_chapter(ChapterDeleteRequest { id: "  ".into(), force: None })
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );

    let scratch = textbooks
        .upsert_chapter(chapter(Some(&book.id), None, "临时课时"))
        .expect("scratch");
    let deleted = textbooks
        .delete_chapter(ChapterDeleteRequest {
            id: scratch.id.clone(),
            force: None,
        })
        .expect("delete scratch");
    assert_eq!(deleted.deleted, 1);
    assert!(
        node(
            &textbooks
                .chapter_tree(ChapterTreeRequest::default())
                .expect("trees"),
            &scratch.id
        )
        .is_none()
    );

    // ---- 教案列表按教材 / 课时过滤 ----
    assert_eq!(
        lessons
            .list(LessonListRequest {
                textbook_id: Some(book.id.clone()),
                ..LessonListRequest::default()
            })
            .expect("by textbook")
            .len(),
        1
    );
    assert_eq!(
        lessons
            .list(LessonListRequest {
                textbook_id: Some(book2.id.clone()),
                ..LessonListRequest::default()
            })
            .expect("by other textbook")
            .len(),
        0
    );
    assert_eq!(
        lessons
            .list(LessonListRequest {
                chapter_id: Some(period.id.clone()),
                ..LessonListRequest::default()
            })
            .expect("by period")[0]
            .id,
        lesson.id
    );
    let listed = textbooks.list(TextbookListRequest::default()).expect("list");
    assert_eq!(listed[0].id, book.id, "按名称排序，上册在前");
    assert_eq!(listed[0].lesson_count, 1);
    assert_eq!(listed[0].chapter_count, 4, "第三单元 + 课题1 + 课题2 + 第四单元");
    assert_eq!(listed[1].chapter_count, 1);

    // ---- 停用 ≠ 删除 ----
    let archived = textbooks
        .archive(TextbookArchiveRequest {
            id: book.id.clone(),
            archived: true,
        })
        .expect("archive");
    assert!(archived.is_archived);
    assert_eq!(
        textbooks.list(TextbookListRequest::default()).expect("active list").len(),
        1,
        "停用教材不出现在默认列表"
    );
    let with_archived = textbooks
        .list(TextbookListRequest {
            include_archived: Some(true),
            ..TextbookListRequest::default()
        })
        .expect("all textbooks");
    assert_eq!(with_archived.len(), 2);
    assert_eq!(
        textbooks
            .upsert_chapter(chapter(Some(&book.id), None, "停用后的新章节"))
            .unwrap_err()
            .code,
        ErrorCode::Conflict,
        "停用教材下不能新增章节"
    );
    assert_eq!(
        textbooks
            .delete_chapter(ChapterDeleteRequest {
                id: unit2.id.clone(),
                force: Some(true),
            })
            .unwrap_err()
            .code,
        ErrorCode::Conflict,
        "停用教材下不能删除章节"
    );
    assert!(
        textbooks
            .chapter_tree(ChapterTreeRequest {
                textbook_id: Some(book.id.clone()),
                ..ChapterTreeRequest::default()
            })
            .expect("archived tree")
            .is_empty(),
        "停用教材的章节树默认不返回"
    );
    assert_eq!(
        textbooks
            .archive(TextbookArchiveRequest {
                id: "textbook-missing".into(),
                archived: true
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    textbooks
        .archive(TextbookArchiveRequest {
            id: book.id.clone(),
            archived: false,
        })
        .expect("restore");
    assert_eq!(
        textbooks.list(TextbookListRequest::default()).expect("active again").len(),
        2
    );
    assert!(
        textbooks
            .upsert_chapter(renamed(&unit2.id, "第四单元 自然界的水"))
            .expect("writable again")
            .seq
            >= 1
    );

    // ---- 关闭重开：教材、树结构、教案归属全部持久 ----
    repository.close_for_restore().expect("close");
    drop((textbooks, lessons, workstation, repository));
    let repository = Arc::new(LocalRepository::new(
        Db::open_with_backup(&paths.database, &key, |_| Ok(())).expect("reopen"),
    ));
    let textbooks = TextbookService::new(repository.clone());
    let lessons = LessonService::new(repository.clone());

    let persisted = textbooks.list(TextbookListRequest::default()).expect("list after reopen");
    assert_eq!(persisted.len(), 2);
    let book_after = persisted
        .iter()
        .find(|item| item.id == book.id)
        .expect("book after reopen");
    assert_eq!(book_after.chapter_count, 4, "第三单元、课题1、提到根的课题2、第四单元");

    let tree_after = textbooks
        .chapter_tree(ChapterTreeRequest {
            textbook_id: Some(book.id.clone()),
            ..ChapterTreeRequest::default()
        })
        .expect("tree after reopen");
    assert_eq!(tree_after.len(), 3, "第三单元 / 课题2（已提到根）/ 第四单元");
    assert!(node(&tree_after, &period.id).expect("period kept").is_period);
    assert_eq!(
        node(&tree_after, &period.id).expect("period").title,
        "课题1 分子和原子（修订）"
    );
    assert!(
        node(&tree_after, &period.id)
            .expect("period")
            .lesson_count
            == 1
    );
    let kept = lessons
        .list(LessonListRequest {
            chapter_id: Some(period.id.clone()),
            ..LessonListRequest::default()
        })
        .expect("lesson after reopen");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].chapter_id.as_deref(), Some(period.id.as_str()));

    // ---- 教师确认后强制删除：章节 / 教材删除，教案只清关联，内容和版本不丢 ----
    let forced = textbooks
        .delete_chapter(ChapterDeleteRequest {
            id: period.id.clone(),
            force: Some(true),
        })
        .expect("force delete linked period");
    assert_eq!(forced.deleted, 1);
    let unlinked = lessons
        .list(LessonListRequest::default())
        .expect("lessons")
        .into_iter()
        .find(|item| item.id == lesson.id)
        .expect("lesson itself is kept");
    assert_eq!(unlinked.chapter_id, None, "章节关联被清空");
    assert_eq!(unlinked.title, "分子和原子", "教案内容还在");

    let textbook_risk = textbooks
        .delete_textbook(TextbookDeleteRequest {
            id: book.id.clone(),
            force: None,
        })
        .unwrap_err();
    assert_eq!(textbook_risk.code, ErrorCode::Conflict);
    let textbook_risk = textbook_risk.risk.expect("textbook risk");
    assert!(
        textbook_risk
            .impact
            .iter()
            .any(|line| line.contains("1 份教案")),
        "{}",
        textbook_risk.impact.join("；")
    );
    assert_eq!(
        textbooks.list(TextbookListRequest::default()).expect("list").len(),
        2,
        "没确认前教材还在"
    );
    assert_eq!(
        textbooks
            .delete_textbook(TextbookDeleteRequest {
                id: book.id.clone(),
                force: Some(true),
            })
            .expect("force delete textbook")
            .deleted,
        1
    );
    assert_eq!(
        textbooks.list(TextbookListRequest::default()).expect("list").len(),
        1,
        "只剩另一本教材"
    );
    let orphan = lessons
        .list(LessonListRequest::default())
        .expect("lessons")
        .into_iter()
        .find(|item| item.id == lesson.id)
        .expect("lesson survives textbook deletion");
    assert_eq!(orphan.textbook_id, None);
    assert_eq!(orphan.title, "分子和原子");

    repository.close_for_restore().expect("final close");
    std::fs::remove_dir_all(&root).expect("remove T13 fixture");
}
