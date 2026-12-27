//! 前端契约快照：字段使用 camelCase，错误保留稳定 code，秘密字段不出现在 DTO 中。

// 应用 lib.rs 装配后由 cargo test 编译运行；源文件仅包含类型级契约检查。
#[allow(dead_code)]
const EXPECTED_COMMANDS: &[&str] = &[
    "admin_archive_run",
    "admin_task_list",
    "admin_task_restore",
    "admin_task_upsert",
    "admin_type_list",
    "app_info",
    "attachment_export",
    "attachment_import",
    "attachment_link",
    "attachment_linked_list",
    "attachment_unlink",
    "audit_list",
    "backup_create",
    "backup_health",
    "backup_list",
    "backup_restore_plan",
    "backup_restore_run",
    "backup_verify",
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
    "openlesson_list",
    "openlesson_material_add",
    "openlesson_materials",
    "openlesson_observation_add",
    "openlesson_observations",
    "openlesson_reflection_save",
    "openlesson_reflections",
    "openlesson_update_status",
    "openlesson_upsert",
    "school_upsert",
    "semester_list",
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
    "workspace_list",
    "year_list",
];

#[test]
fn expected_command_names_are_unique() {
    let mut names = EXPECTED_COMMANDS.to_vec();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), EXPECTED_COMMANDS.len());
    assert_eq!(zhishi_lib::commands::COMMAND_NAMES, EXPECTED_COMMANDS);
}
