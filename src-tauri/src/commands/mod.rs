pub mod ai;
pub mod attachment;
pub mod backup;
pub mod dto;
pub mod dialog;
pub mod error;
pub mod lesson;
pub mod profile;
pub mod state;
pub mod system;
pub mod textbook;
pub mod workbench;
pub mod workstation;
pub mod workspace;

pub use attachment::{
    attachment_export, attachment_import, attachment_link, attachment_linked_list, attachment_unlink,
};
pub use backup::{
    backup_create, backup_health, backup_list, backup_restore_plan, backup_restore_run,
    backup_verify, integrity_check,
};
pub use error::ApiResponse;
pub use profile::{
    identity_status, session_lock, session_unlock, teacher_create, teacher_delete, teacher_list,
    teacher_password_change, teacher_password_clear, teacher_password_set, teacher_profile_current,
    teacher_profile_get, teacher_profile_update, teacher_scope_preview, teacher_startup_lock_set,
    teacher_switch,
};
pub use state::CoreState;
pub use system::app_info;

/// 注册表与前端 api.ts 的唯一比对源；应用装配处把这些函数交给 generate_handler!。
pub const COMMAND_NAMES: &[&str] = &[
    "admin_archive_run",
    "admin_task_list",
    "admin_task_restore",
    "admin_task_upsert",
    "admin_type_list",
    "ai_chat",
    "ai_key_remove",
    "ai_key_set",
    "ai_provider_delete",
    "ai_provider_list",
    "ai_provider_test",
    "ai_provider_upsert",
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
    "chapter_tree",
    "chapter_upsert",
    "class_create",
    "class_list",
    "class_role_assign_create",
    "class_role_assign_end",
    "class_role_assign_update",
    "class_role_assign_void",
    "class_role_list",
    "dialog_pick_file",
    "dialog_pick_save",
    "growth_log_add",
    "growth_log_list",
    "identity_status",
    "integrity_check",
    "lesson_create",
    "lesson_delete",
    "lesson_list",
    "lesson_save_version",
    "lesson_set_current_version",
    "lesson_template_list",
    "lesson_version_get",
    "lesson_version_list",
    "openlesson_list",
    "openlesson_material_add",
    "openlesson_materials",
    "openlesson_observation_add",
    "openlesson_observations",
    "openlesson_reflection_save",
    "openlesson_reflections",
    "openlesson_update_status",
    "openlesson_upsert",
    "quick_note_categorize",
    "quick_note_list",
    "quick_note_save",
    "schedule_adjust",
    "schedule_adjustment_list",
    "schedule_delete",
    "schedule_list",
    "schedule_series_create",
    "schedule_series_update",
    "schedule_upsert",
    "school_upsert",
    "semester_list",
    "session_lock",
    "session_unlock",
    "student_graduate",
    "student_import_commit",
    "student_import_preview",
    "student_import_undo",
    "student_list",
    "student_move",
    "student_update",
    "subject_list",
    "teacher_create",
    "teacher_delete",
    "teacher_list",
    "teacher_me",
    "teacher_password_change",
    "teacher_password_clear",
    "teacher_password_set",
    "teacher_profile_current",
    "teacher_profile_get",
    "teacher_profile_update",
    "teacher_scope_preview",
    "teacher_startup_lock_set",
    "teacher_switch",
    "teacher_update",
    "teaching_assign_create",
    "teaching_assign_end",
    "teaching_assign_list",
    "teaching_assign_update",
    "teaching_assign_void",
    "textbook_archive",
    "textbook_delete",
    "textbook_list",
    "textbook_upsert",
    "today_overview",
    "workflow_lesson_history",
    "workflow_list",
    "workflow_previous",
    "workflow_save",
    "workspace_list",
    "year_list",
];

/// 应用装配宏，避免命令函数已定义却漏注册。
#[macro_export]
macro_rules! register_core_commands {
    () => {
        tauri::generate_handler![
            $crate::commands::ai::ai_chat,
            $crate::commands::ai::ai_key_remove,
            $crate::commands::ai::ai_key_set,
            $crate::commands::ai::ai_provider_delete,
            $crate::commands::ai::ai_provider_list,
            $crate::commands::ai::ai_provider_test,
            $crate::commands::ai::ai_provider_upsert,
            $crate::commands::system::app_info,
            $crate::commands::workstation::audit_list,
            $crate::commands::workspace::admin_archive_run,
            $crate::commands::workspace::admin_task_list,
            $crate::commands::workspace::admin_task_restore,
            $crate::commands::workspace::admin_task_upsert,
            $crate::commands::workspace::admin_type_list,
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
            $crate::commands::textbook::chapter_delete,
            $crate::commands::textbook::chapter_tree,
            $crate::commands::textbook::chapter_upsert,
            $crate::commands::workspace::growth_log_add,
            $crate::commands::workspace::growth_log_list,
            $crate::commands::workstation::class_create,
            $crate::commands::workstation::class_list,
            $crate::commands::workstation::class_role_assign_create,
            $crate::commands::workstation::class_role_assign_end,
            $crate::commands::workstation::class_role_assign_update,
            $crate::commands::workstation::class_role_assign_void,
            $crate::commands::workstation::class_role_list,
            $crate::commands::dialog::dialog_pick_file,
            $crate::commands::dialog::dialog_pick_save,
            $crate::commands::backup::integrity_check,
            $crate::commands::profile::identity_status,
            $crate::commands::profile::session_lock,
            $crate::commands::profile::session_unlock,
            $crate::commands::profile::teacher_create,
            $crate::commands::profile::teacher_delete,
            $crate::commands::profile::teacher_list,
            $crate::commands::profile::teacher_password_change,
            $crate::commands::profile::teacher_password_clear,
            $crate::commands::profile::teacher_password_set,
            $crate::commands::profile::teacher_profile_current,
            $crate::commands::profile::teacher_profile_get,
            $crate::commands::profile::teacher_profile_update,
            $crate::commands::profile::teacher_scope_preview,
            $crate::commands::profile::teacher_startup_lock_set,
            $crate::commands::profile::teacher_switch,
            $crate::commands::lesson::lesson_create,
            $crate::commands::lesson::lesson_delete,
            $crate::commands::lesson::lesson_list,
            $crate::commands::lesson::lesson_save_version,
            $crate::commands::lesson::lesson_set_current_version,
            $crate::commands::lesson::lesson_template_list,
            $crate::commands::lesson::lesson_version_get,
            $crate::commands::lesson::lesson_version_list,
            $crate::commands::workspace::openlesson_list,
            $crate::commands::workspace::openlesson_material_add,
            $crate::commands::workspace::openlesson_materials,
            $crate::commands::workspace::openlesson_observation_add,
            $crate::commands::workspace::openlesson_observations,
            $crate::commands::workspace::openlesson_reflection_save,
            $crate::commands::workspace::openlesson_reflections,
            $crate::commands::workspace::openlesson_update_status,
            $crate::commands::workspace::openlesson_upsert,
            $crate::commands::workstation::school_upsert,
            $crate::commands::workstation::semester_list,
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
            $crate::commands::textbook::textbook_archive,
            $crate::commands::textbook::textbook_delete,
            $crate::commands::textbook::textbook_list,
            $crate::commands::textbook::textbook_upsert,
            $crate::commands::workbench::quick_note_categorize,
            $crate::commands::workbench::quick_note_list,
            $crate::commands::workbench::quick_note_save,
            $crate::commands::workbench::schedule_adjust,
            $crate::commands::workbench::schedule_adjustment_list,
            $crate::commands::workbench::schedule_delete,
            $crate::commands::workbench::schedule_list,
            $crate::commands::workbench::schedule_series_create,
            $crate::commands::workbench::schedule_series_update,
            $crate::commands::workbench::schedule_upsert,
            $crate::commands::workbench::today_overview,
            $crate::commands::workbench::workflow_lesson_history,
            $crate::commands::workbench::workflow_list,
            $crate::commands::workbench::workflow_previous,
            $crate::commands::workbench::workflow_save,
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
            include_str!("dialog.rs"),
            include_str!("lesson.rs"),
            include_str!("system.rs"),
            include_str!("textbook.rs"),
            include_str!("workbench.rs"),
            include_str!("workstation.rs"),
            include_str!("workspace.rs"),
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
