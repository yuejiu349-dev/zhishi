pub mod ai;
pub mod attachment;
pub mod backup;
pub mod dto;
pub mod error;
pub mod lesson;
pub mod library;
pub mod schedule;
pub mod state;
pub mod system;
pub mod workstation;
pub mod workspace;

pub use ai::{
    ai_chat_preview, ai_chat_send, ai_grant_create, ai_grant_revoke, ai_provider_delete,
    ai_provider_list, ai_provider_save, ai_provider_test,
};
pub use attachment::{
    attachment_export, attachment_import, attachment_link, attachment_linked_list, attachment_list,
    attachment_unlink,
};
pub use library::{
    chapter_delete, chapter_list, chapter_move, chapter_upsert, textbook_delete,
    textbook_import_apply, textbook_import_preview, textbook_list, textbook_upsert,
};
pub use schedule::{
    material_create, material_list, quick_note_create, quick_note_delete, quick_note_file,
    quick_note_list, schedule_override_create, schedule_override_delete, schedule_override_list,
    schedule_rule_delete, schedule_rule_list, schedule_rule_upsert, session_complete, session_get,
    session_leftovers, session_link_lesson, session_list_day, session_list_range,
    session_material_link, session_material_list, session_material_unlink, session_update_prep,
    session_update_record, today_counts, work_task_complete, work_task_create, work_task_list,
    work_task_postpone, work_task_sync_prep, work_task_today, work_task_update,
};
pub use backup::{
    backup_create, backup_health, backup_list, backup_restore_plan, backup_restore_run,
    backup_verify, integrity_check,
};
pub use error::ApiResponse;
pub use state::CoreState;
pub use system::app_info;

/// 注册表与前端 api.ts 的唯一比对源；应用装配处把这些函数交给 generate_handler!。
pub const COMMAND_NAMES: &[&str] = &[
    "admin_archive_run",
    "admin_task_list",
    "admin_task_restore",
    "admin_task_upsert",
    "admin_type_list",
    "ai_chat_preview",
    "ai_chat_send",
    "ai_grant_create",
    "ai_grant_revoke",
    "ai_provider_delete",
    "ai_provider_list",
    "ai_provider_save",
    "ai_provider_test",
    "app_info",
    "attachment_export",
    "attachment_import",
    "attachment_link",
    "attachment_linked_list",
    "attachment_list",
    "attachment_unlink",
    "audit_list",
    "backup_create",
    "backup_health",
    "backup_list",
    "backup_restore_plan",
    "backup_restore_run",
    "backup_verify",
    "chapter_delete",
    "chapter_list",
    "chapter_move",
    "chapter_upsert",
    "class_create",
    "class_list",
    "class_role_assign_create",
    "class_role_assign_end",
    "class_role_assign_update",
    "class_role_assign_void",
    "class_role_list",
    "growth_log_add",
    "growth_log_list",
    "integrity_check",
    "lesson_create",
    "lesson_list",
    "lesson_save_version",
    "lesson_set_current_version",
    "lesson_template_list",
    "lesson_version_get",
    "lesson_version_list",
    "material_create",
    "material_list",
    "openlesson_list",
    "openlesson_material_add",
    "openlesson_materials",
    "openlesson_observation_add",
    "openlesson_observations",
    "openlesson_reflection_save",
    "openlesson_reflections",
    "openlesson_update_status",
    "openlesson_upsert",
    "quick_note_create",
    "quick_note_delete",
    "quick_note_file",
    "quick_note_list",
    "schedule_override_create",
    "schedule_override_delete",
    "schedule_override_list",
    "schedule_rule_delete",
    "schedule_rule_list",
    "schedule_rule_upsert",
    "school_upsert",
    "semester_list",
    "session_complete",
    "session_get",
    "session_leftovers",
    "session_link_lesson",
    "session_list_day",
    "session_list_range",
    "session_material_link",
    "session_material_list",
    "session_material_unlink",
    "session_update_prep",
    "session_update_record",
    "student_graduate",
    "student_import_commit",
    "student_import_preview",
    "student_import_undo",
    "student_list",
    "student_move",
    "student_update",
    "subject_list",
    "teacher_me",
    "teacher_update",
    "teaching_assign_create",
    "teaching_assign_end",
    "teaching_assign_list",
    "teaching_assign_update",
    "teaching_assign_void",
    "textbook_delete",
    "textbook_import_apply",
    "textbook_import_preview",
    "textbook_list",
    "textbook_upsert",
    "today_counts",
    "work_task_complete",
    "work_task_create",
    "work_task_list",
    "work_task_postpone",
    "work_task_sync_prep",
    "work_task_today",
    "work_task_update",
    "workspace_list",
    "year_list",
];

/// 应用装配宏，避免命令函数已定义却漏注册。
#[macro_export]
macro_rules! register_core_commands {
    () => {
        tauri::generate_handler![
            $crate::commands::system::app_info,
            $crate::commands::workstation::audit_list,
            $crate::commands::workspace::admin_archive_run,
            $crate::commands::workspace::admin_task_list,
            $crate::commands::workspace::admin_task_restore,
            $crate::commands::workspace::admin_task_upsert,
            $crate::commands::workspace::admin_type_list,
            $crate::commands::ai::ai_chat_preview,
            $crate::commands::ai::ai_chat_send,
            $crate::commands::ai::ai_grant_create,
            $crate::commands::ai::ai_grant_revoke,
            $crate::commands::ai::ai_provider_delete,
            $crate::commands::ai::ai_provider_list,
            $crate::commands::ai::ai_provider_save,
            $crate::commands::ai::ai_provider_test,
            $crate::commands::attachment::attachment_export,
            $crate::commands::attachment::attachment_import,
            $crate::commands::attachment::attachment_link,
            $crate::commands::attachment::attachment_linked_list,
            $crate::commands::attachment::attachment_list,
            $crate::commands::attachment::attachment_unlink,
            $crate::commands::backup::backup_create,
            $crate::commands::backup::backup_health,
            $crate::commands::backup::backup_list,
            $crate::commands::backup::backup_restore_plan,
            $crate::commands::backup::backup_restore_run,
            $crate::commands::backup::backup_verify,
            $crate::commands::library::chapter_delete,
            $crate::commands::library::chapter_list,
            $crate::commands::library::chapter_move,
            $crate::commands::library::chapter_upsert,
            $crate::commands::workspace::growth_log_add,
            $crate::commands::workspace::growth_log_list,
            $crate::commands::workstation::class_create,
            $crate::commands::workstation::class_list,
            $crate::commands::workstation::class_role_assign_create,
            $crate::commands::workstation::class_role_assign_end,
            $crate::commands::workstation::class_role_assign_update,
            $crate::commands::workstation::class_role_assign_void,
            $crate::commands::workstation::class_role_list,
            $crate::commands::backup::integrity_check,
            $crate::commands::lesson::lesson_create,
            $crate::commands::lesson::lesson_list,
            $crate::commands::lesson::lesson_save_version,
            $crate::commands::lesson::lesson_set_current_version,
            $crate::commands::lesson::lesson_template_list,
            $crate::commands::lesson::lesson_version_get,
            $crate::commands::lesson::lesson_version_list,
            $crate::commands::schedule::material_create,
            $crate::commands::schedule::material_list,
            $crate::commands::workspace::openlesson_list,
            $crate::commands::workspace::openlesson_material_add,
            $crate::commands::workspace::openlesson_materials,
            $crate::commands::workspace::openlesson_observation_add,
            $crate::commands::workspace::openlesson_observations,
            $crate::commands::workspace::openlesson_reflection_save,
            $crate::commands::workspace::openlesson_reflections,
            $crate::commands::workspace::openlesson_update_status,
            $crate::commands::workspace::openlesson_upsert,
            $crate::commands::schedule::quick_note_create,
            $crate::commands::schedule::quick_note_delete,
            $crate::commands::schedule::quick_note_file,
            $crate::commands::schedule::quick_note_list,
            $crate::commands::schedule::schedule_override_create,
            $crate::commands::schedule::schedule_override_delete,
            $crate::commands::schedule::schedule_override_list,
            $crate::commands::schedule::schedule_rule_delete,
            $crate::commands::schedule::schedule_rule_list,
            $crate::commands::schedule::schedule_rule_upsert,
            $crate::commands::workstation::school_upsert,
            $crate::commands::workstation::semester_list,
            $crate::commands::schedule::session_complete,
            $crate::commands::schedule::session_get,
            $crate::commands::schedule::session_leftovers,
            $crate::commands::schedule::session_link_lesson,
            $crate::commands::schedule::session_list_day,
            $crate::commands::schedule::session_list_range,
            $crate::commands::schedule::session_material_link,
            $crate::commands::schedule::session_material_list,
            $crate::commands::schedule::session_material_unlink,
            $crate::commands::schedule::session_update_prep,
            $crate::commands::schedule::session_update_record,
            $crate::commands::workstation::student_graduate,
            $crate::commands::workstation::student_import_commit,
            $crate::commands::workstation::student_import_preview,
            $crate::commands::workstation::student_import_undo,
            $crate::commands::workstation::student_list,
            $crate::commands::workstation::student_move,
            $crate::commands::workstation::student_update,
            $crate::commands::workstation::subject_list,
            $crate::commands::workstation::teacher_me,
            $crate::commands::workstation::teacher_update,
            $crate::commands::workstation::teaching_assign_create,
            $crate::commands::workstation::teaching_assign_end,
            $crate::commands::workstation::teaching_assign_list,
            $crate::commands::workstation::teaching_assign_update,
            $crate::commands::workstation::teaching_assign_void,
            $crate::commands::library::textbook_delete,
            $crate::commands::library::textbook_import_apply,
            $crate::commands::library::textbook_import_preview,
            $crate::commands::library::textbook_list,
            $crate::commands::library::textbook_upsert,
            $crate::commands::schedule::today_counts,
            $crate::commands::schedule::work_task_complete,
            $crate::commands::schedule::work_task_create,
            $crate::commands::schedule::work_task_list,
            $crate::commands::schedule::work_task_postpone,
            $crate::commands::schedule::work_task_sync_prep,
            $crate::commands::schedule::work_task_today,
            $crate::commands::schedule::work_task_update,
            $crate::commands::workstation::workspace_list,
            $crate::commands::workstation::year_list,
        ]
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_registry_is_unique_and_sorted() {
        let mut sorted = COMMAND_NAMES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, COMMAND_NAMES);
    }

    #[test]
    fn command_layer_contains_no_sql() {
        for source in [
            include_str!("ai.rs"),
            include_str!("attachment.rs"),
            include_str!("backup.rs"),
            include_str!("lesson.rs"),
            include_str!("library.rs"),
            include_str!("schedule.rs"),
            include_str!("system.rs"),
            include_str!("workstation.rs"),
        ] {
            for keyword in [
                "SEL".to_owned() + "ECT ",
                "INS".to_owned() + "ERT ",
                "UPD".to_owned() + "ATE ",
                "DEL".to_owned() + "ETE ",
                "PRA".to_owned() + "GMA ",
            ] {
                assert!(!source.to_uppercase().contains(&keyword));
            }
        }
    }
}
