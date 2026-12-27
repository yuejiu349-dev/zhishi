import { invoke } from "@tauri-apps/api/core";
import type {
  AcademicYear,
  AdminTask,
  AdminTaskType,
  AdminTaskUpsertInput,
  AppInfo,
  Attachment,
  AuditEntry,
  BackupHealth,
  BackupRecord,
  ClassRole,
  ClassRoleCreateInput,
  ClassRoleUpdateInput,
  ClassRoom,
  CommandEnvelope,
  ErrorCode,
  GrowthLog,
  IntegrityReport,
  Lesson,
  LessonCreateInput,
  LessonSaveVersionInput,
  LessonTemplate,
  LessonVersion,
  LessonVersionSaved,
  OpenLesson,
  OpenLessonMaterial,
  OpenLessonObservation,
  OpenLessonReflection,
  OpenLessonUpsertInput,
  RestorePlan,
  School,
  Semester,
  Student,
  StudentImportPreview,
  StudentImportResult,
  StudentImportRow,
  StudentUpdateInput,
  Subject,
  Teacher,
  TeachingAssignment,
  TeachingAssignmentCreateInput,
  TeachingAssignmentUpdateInput,
  AiChatMessage,
  AiChatPreview,
  AiChatResult,
  AiProvider,
  AiProviderSaveInput,
  AiProviderTest,
  Chapter,
  ChapterUpsertInput,
  ClassSession,
  DataGrant,
  ImportChapterRow,
  MaterialCreateInput,
  QuickNote,
  ScheduleOverride,
  ScheduleOverrideCreateInput,
  ScheduleRule,
  ScheduleRuleUpsertInput,
  SessionLeftovers,
  TeachingMaterial,
  Textbook,
  TextbookImportPreview,
  TextbookUpsertInput,
  TodayCounts,
  WorkTask,
  WorkTaskCreateInput,
  WorkTaskUpdateInput,
  Workspace,
} from "@/types/contracts";

const KNOWN_ERROR_CODES = new Set<ErrorCode>([
  "E_VALIDATION",
  "E_NOT_FOUND",
  "E_CONFLICT",
  "E_FORBIDDEN",
  "E_SCOPE_DENIED",
  "E_CAP_DENIED",
  "E_DB_BUSY",
  "E_DB_CORRUPT",
  "E_ARCHIVED_READONLY",
  "E_PACK_FORMAT",
  "E_PASSPHRASE",
  "E_VERSION_GATE",
  "E_AI_UNAVAILABLE",
  "E_AI_GRANT",
  "E_IO",
  "E_INTERNAL",
]);

export class CoreCommandError extends Error {
  readonly code: ErrorCode;
  readonly hint?: string;
  readonly detail?: unknown;

  constructor(code: ErrorCode, message: string, hint?: string, detail?: unknown) {
    super(message);
    this.name = "CoreCommandError";
    this.code = code;
    this.hint = hint;
    this.detail = detail;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function errorCode(value: unknown): ErrorCode {
  return typeof value === "string" && KNOWN_ERROR_CODES.has(value as ErrorCode)
    ? (value as ErrorCode)
    : "E_INTERNAL";
}

function normalizeThrownError(error: unknown): CoreCommandError {
  if (error instanceof CoreCommandError) return error;

  if (isRecord(error) && isRecord(error.error)) {
    return new CoreCommandError(
      errorCode(error.error.code),
      typeof error.error.message === "string" ? error.error.message : "本地核心执行失败",
      typeof error.error.hint === "string" ? error.error.hint : undefined,
      error.error.detail,
    );
  }

  if (isRecord(error) && typeof error.message === "string") {
    return new CoreCommandError(errorCode(error.code), error.message);
  }

  if (typeof error === "string") {
    return new CoreCommandError("E_INTERNAL", error);
  }

  return new CoreCommandError("E_INTERNAL", "本地核心返回了无法识别的错误");
}

export async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  let response: unknown;
  try {
    response = await invoke<CommandEnvelope<T>>(command, args);
  } catch (error) {
    throw normalizeThrownError(error);
  }

  if (!isRecord(response) || typeof response.ok !== "boolean") {
    throw new CoreCommandError("E_INTERNAL", `命令 ${command} 的返回格式不符合接口契约`);
  }

  if (response.ok === false) {
    const failure = response as unknown as { error?: Record<string, unknown> };
    if (!isRecord(failure.error)) {
      throw new CoreCommandError("E_INTERNAL", `命令 ${command} 缺少错误详情`);
    }
    throw new CoreCommandError(
      errorCode(failure.error.code),
      typeof failure.error.message === "string" ? failure.error.message : "本地核心执行失败",
      typeof failure.error.hint === "string" ? failure.error.hint : undefined,
      failure.error.detail,
    );
  }

  if (!("data" in response)) {
    throw new CoreCommandError("E_INTERNAL", `命令 ${command} 缺少返回数据`);
  }

  return response.data as T;
}

export const core = {
  appInfo: () => invokeCommand<AppInfo>("app_info"),
  teacherMe: () => invokeCommand<Teacher | null>("teacher_me"),
  teacherUpdate: (name?: string, title?: string) =>
    invokeCommand<Teacher>("teacher_update", { request: { name, title } }),
  yearList: () => invokeCommand<AcademicYear[]>("year_list"),
  semesterList: (yearId?: string) =>
    invokeCommand<Semester[]>("semester_list", { yearId }),
  classList: (yearId?: string, includeArchived = false) =>
    invokeCommand<ClassRoom[]>("class_list", { request: { yearId, includeArchived } }),
  classCreate: (request: {
    academicYearId: string;
    name: string;
    grade: string;
    classNo?: number;
  }) => invokeCommand<ClassRoom>("class_create", { request }),
  schoolUpsert: (name: string, region?: string, id?: string) =>
    invokeCommand<School>("school_upsert", { request: { id, name, region } }),
  workspaceList: () => invokeCommand<Workspace[]>("workspace_list"),
  subjectList: () => invokeCommand<Subject[]>("subject_list"),
  teachingAssignList: (request: { classId?: string; teacherId?: string; semesterId?: string } = {}) =>
    invokeCommand<TeachingAssignment[]>("teaching_assign_list", { request }),
  teachingAssignCreate: (request: TeachingAssignmentCreateInput) =>
    invokeCommand<TeachingAssignment>("teaching_assign_create", { request }),
  teachingAssignUpdate: (request: TeachingAssignmentUpdateInput) =>
    invokeCommand<TeachingAssignment>("teaching_assign_update", { request }),
  teachingAssignEnd: (id: string, endDate: string) =>
    invokeCommand<{ ended: boolean }>("teaching_assign_end", { request: { id, endDate } }),
  teachingAssignVoid: (id: string, reason: string) =>
    invokeCommand<TeachingAssignment>("teaching_assign_void", { request: { id, reason } }),
  classRoleList: (request: { classId?: string; semesterId?: string } = {}) =>
    invokeCommand<ClassRole[]>("class_role_list", { request }),
  classRoleAssignCreate: (request: ClassRoleCreateInput) =>
    invokeCommand<ClassRole>("class_role_assign_create", { request }),
  classRoleAssignUpdate: (request: ClassRoleUpdateInput) =>
    invokeCommand<ClassRole>("class_role_assign_update", { request }),
  classRoleAssignEnd: (id: string, endDate: string) =>
    invokeCommand<{ ended: boolean }>("class_role_assign_end", { request: { id, endDate } }),
  classRoleAssignVoid: (id: string, reason: string) =>
    invokeCommand<ClassRole>("class_role_assign_void", { request: { id, reason } }),
  studentImportPreview: (classId: string, semesterId: string, rawText: string) =>
    invokeCommand<StudentImportPreview>("student_import_preview", {
      request: { classId, semesterId, rawText },
    }),
  studentImportCommit: (classId: string, semesterId: string, rows: StudentImportRow[], opId: string) =>
    invokeCommand<StudentImportResult>("student_import_commit", {
      request: { classId, semesterId, rows, opId },
    }),
  studentImportUndo: (opId: string) =>
    invokeCommand<{ undone: number }>("student_import_undo", { request: { opId } }),
  studentList: (request: { classId?: string; semesterId?: string; keyword?: string } = {}) =>
    invokeCommand<Student[]>("student_list", { request }),
  studentUpdate: (request: StudentUpdateInput) =>
    invokeCommand<Student>("student_update", { request }),
  studentMove: (studentId: string, toClassId: string, semesterId: string, reason: string) =>
    invokeCommand<{ historyId: string }>("student_move", {
      request: { studentId, toClassId, semesterId, reason },
    }),
  studentGraduate: (classId: string, semesterId: string) =>
    invokeCommand<{ graduated: number }>("student_graduate", { request: { classId, semesterId } }),
  lessonList: (request: {
    scopeType?: string;
    scopeId?: string;
    subjectId?: string;
    semesterId?: string;
    keyword?: string;
  } = {}) => invokeCommand<Lesson[]>("lesson_list", { request }),
  lessonCreate: (request: LessonCreateInput) =>
    invokeCommand<Lesson>("lesson_create", { request }),
  lessonSaveVersion: (request: LessonSaveVersionInput) =>
    invokeCommand<LessonVersionSaved>("lesson_save_version", { request }),
  lessonVersionList: (lessonId: string) =>
    invokeCommand<LessonVersion[]>("lesson_version_list", { request: { lessonId } }),
  lessonVersionGet: (lessonId: string, versionId: string) =>
    invokeCommand<LessonVersion>("lesson_version_get", { request: { lessonId, versionId } }),
  lessonSetCurrentVersion: (lessonId: string, versionId: string) =>
    invokeCommand<void>("lesson_set_current_version", { request: { lessonId, versionId } }),
  attachmentImport: (sourcePath: string, fileName?: string, mime?: string) =>
    invokeCommand<Attachment>("attachment_import", {
      request: { sourcePath, fileName, mime },
    }),
  attachmentExport: (attachmentId: string, targetPath: string) =>
    invokeCommand<{ attachmentId: string; path: string; sizeBytes: number; sha256: string }>(
      "attachment_export",
      { request: { attachmentId, targetPath } },
    ),
  attachmentLink: (attachmentId: string, linkType: string, linkId: string) =>
    invokeCommand<{ linkId: string }>("attachment_link", {
      request: { attachmentId, linkType, linkId },
    }),
  attachmentUnlink: (linkId: string) =>
    invokeCommand<{ removed: number }>("attachment_unlink", { request: { linkId } }),
  attachmentLinkedList: (linkType: string, linkId: string) =>
    invokeCommand<Attachment[]>("attachment_linked_list", {
      request: { linkType, linkId },
    }),
  attachmentList: () => invokeCommand<Attachment[]>("attachment_list"),
  backupCreate: (kind: "auto" | "manual" | "external", targetDir?: string, password?: string) =>
    invokeCommand<{ backupId: string; path: string; verified: boolean }>("backup_create", {
      request: { kind, targetDir, password },
    }),
  backupList: () => invokeCommand<BackupRecord[]>("backup_list"),
  backupHealth: () => invokeCommand<BackupHealth>("backup_health"),
  backupVerify: (backupPath: string, password?: string) =>
    invokeCommand<{ verified: boolean; schemaVersion: number; attachmentCount: number; consistency: string; warnings: string[] }>(
      "backup_verify",
      { request: { backupPath, password } },
    ),
  backupRestorePlan: (backupPath: string) =>
    invokeCommand<RestorePlan>("backup_restore_plan", { request: { backupPath } }),
  backupRestoreRun: (backupPath: string, planToken: string, password?: string) =>
    invokeCommand<{ restored: boolean; preRestoreBackup: string | null; warnings: string[] }>(
      "backup_restore_run",
      { request: { backupPath, planToken, password } },
    ),
  integrityCheck: () => invokeCommand<IntegrityReport>("integrity_check"),
  auditList: (limit?: number) =>
    invokeCommand<AuditEntry[]>("audit_list", { request: { limit } }),
  // ---- 本轮集中完善：课程表 / 授课实例 / 任务 / 随手记 ----
  scheduleRuleList: (request: { semesterId?: string } = {}) =>
    invokeCommand<ScheduleRule[]>("schedule_rule_list", { request }),
  scheduleRuleUpsert: (request: ScheduleRuleUpsertInput) =>
    invokeCommand<ScheduleRule>("schedule_rule_upsert", { request }),
  scheduleRuleDelete: (id: string) =>
    invokeCommand<void>("schedule_rule_delete", { request: { id } }),
  scheduleOverrideList: (request: { semesterId?: string; fromDate?: string; toDate?: string } = {}) =>
    invokeCommand<ScheduleOverride[]>("schedule_override_list", { request }),
  scheduleOverrideCreate: (request: ScheduleOverrideCreateInput) =>
    invokeCommand<ScheduleOverride>("schedule_override_create", { request }),
  scheduleOverrideDelete: (id: string) =>
    invokeCommand<void>("schedule_override_delete", { request: { id } }),
  sessionListDay: (date: string) =>
    invokeCommand<ClassSession[]>("session_list_day", { request: { date } }),
  sessionListRange: (fromDate: string, toDate: string) =>
    invokeCommand<ClassSession[]>("session_list_range", { request: { fromDate, toDate } }),
  sessionGet: (id: string) =>
    invokeCommand<ClassSession>("session_get", { request: { id } }),
  sessionLinkLesson: (sessionId: string, lessonId: string, chapterId?: string) =>
    invokeCommand<ClassSession>("session_link_lesson", {
      request: { sessionId, lessonId, chapterId },
    }),
  sessionUpdatePrep: (request: { sessionId: string; prepStatus?: string; prepNote?: string }) =>
    invokeCommand<ClassSession>("session_update_prep", { request }),
  sessionUpdateRecord: (request: {
    sessionId: string;
    actualProgress?: string;
    unfinished?: string;
    reflection?: string;
    nextAdjustments?: string;
    observations?: string;
    homework?: string;
    classAdjustments?: string;
  }) => invokeCommand<ClassSession>("session_update_record", { request }),
  sessionComplete: (id: string) =>
    invokeCommand<ClassSession>("session_complete", { request: { id } }),
  sessionLeftovers: (id: string) =>
    invokeCommand<SessionLeftovers>("session_leftovers", { request: { id } }),
  sessionMaterialList: (sessionId: string) =>
    invokeCommand<TeachingMaterial[]>("session_material_list", { request: { id: sessionId } }),
  sessionMaterialLink: (sessionId: string, materialId: string) =>
    invokeCommand<TeachingMaterial[]>("session_material_link", {
      request: { sessionId, materialId },
    }),
  sessionMaterialUnlink: (sessionId: string, materialId: string) =>
    invokeCommand<TeachingMaterial[]>("session_material_unlink", {
      request: { sessionId, materialId },
    }),
  materialList: (request: { subjectId?: string; keyword?: string } = {}) =>
    invokeCommand<TeachingMaterial[]>("material_list", { request }),
  materialCreate: (request: MaterialCreateInput) =>
    invokeCommand<TeachingMaterial>("material_create", { request }),
  workTaskList: (request: { status?: string; category?: string; date?: string; includeDone?: boolean } = {}) =>
    invokeCommand<WorkTask[]>("work_task_list", { request }),
  workTaskToday: (date: string) =>
    invokeCommand<WorkTask[]>("work_task_today", { request: { date } }),
  workTaskCreate: (request: WorkTaskCreateInput) =>
    invokeCommand<WorkTask>("work_task_create", { request }),
  workTaskUpdate: (request: WorkTaskUpdateInput) =>
    invokeCommand<WorkTask>("work_task_update", { request }),
  workTaskComplete: (id: string) =>
    invokeCommand<WorkTask>("work_task_complete", { request: { id } }),
  workTaskPostpone: (id: string, dueAt: string) =>
    invokeCommand<WorkTask>("work_task_postpone", { request: { id, dueAt } }),
  workTaskSyncPrep: (fromDate: string, toDate: string) =>
    invokeCommand<{ created: number; removed: number }>("work_task_sync_prep", {
      request: { fromDate, toDate },
    }),
  quickNoteList: (request: { includeFiled?: boolean; limit?: number } = {}) =>
    invokeCommand<QuickNote[]>("quick_note_list", { request }),
  quickNoteCreate: (content: string) =>
    invokeCommand<QuickNote>("quick_note_create", { request: { content } }),
  quickNoteFile: (noteId: string, target: "work_task" | "growth_log", category?: string) =>
    invokeCommand<QuickNote>("quick_note_file", { request: { noteId, target, category } }),
  quickNoteDelete: (id: string) =>
    invokeCommand<void>("quick_note_delete", { request: { id } }),
  todayCounts: (date: string) =>
    invokeCommand<TodayCounts>("today_counts", { request: { date } }),
  // ---- 教材 / 章节 ----
  textbookList: (subjectId?: string) =>
    invokeCommand<Textbook[]>("textbook_list", { request: { subjectId } }),
  textbookUpsert: (request: TextbookUpsertInput) =>
    invokeCommand<Textbook>("textbook_upsert", { request }),
  textbookDelete: (id: string) =>
    invokeCommand<void>("textbook_delete", { request: { id } }),
  chapterList: (textbookId: string) =>
    invokeCommand<Chapter[]>("chapter_list", { request: { textbookId } }),
  chapterUpsert: (request: ChapterUpsertInput) =>
    invokeCommand<Chapter>("chapter_upsert", { request }),
  chapterDelete: (id: string, textbookId: string) =>
    invokeCommand<void>("chapter_delete", { request: { id, textbookId } }),
  chapterMove: (id: string, textbookId: string, direction: "up" | "down") =>
    invokeCommand<Chapter>("chapter_move", { request: { id, textbookId, direction } }),
  textbookImportPreview: (request: { textbookId: string; rawText?: string; filePath?: string }) =>
    invokeCommand<TextbookImportPreview>("textbook_import_preview", { request }),
  textbookImportApply: (textbookId: string, rows: ImportChapterRow[]) =>
    invokeCommand<Chapter[]>("textbook_import_apply", { request: { textbookId, rows } }),
  // ---- AI 服务 ----
  aiProviderList: () => invokeCommand<AiProvider[]>("ai_provider_list"),
  aiProviderSave: (request: AiProviderSaveInput) =>
    invokeCommand<AiProvider>("ai_provider_save", { request }),
  aiProviderDelete: (id: string) =>
    invokeCommand<void>("ai_provider_delete", { request: { id } }),
  aiProviderTest: (id: string) =>
    invokeCommand<AiProviderTest>("ai_provider_test", { request: { id } }),
  aiChatPreview: (request: {
    providerId?: string;
    model?: string;
    purpose: string;
    messages: AiChatMessage[];
    containsStudentData: boolean;
  }) => invokeCommand<AiChatPreview>("ai_chat_preview", { request }),
  aiChatSend: (request: {
    providerId?: string;
    model?: string;
    messages: AiChatMessage[];
    containsStudentData: boolean;
    grantId?: string;
    purpose: string;
  }) => invokeCommand<AiChatResult>("ai_chat_send", { request }),
  aiGrantCreate: (request: {
    purpose: string;
    level?: string;
    scopeJson?: string;
    payloadHash?: string;
    includeNames?: boolean;
    ttlMinutes?: number;
  }) => invokeCommand<DataGrant>("ai_grant_create", { request }),
  aiGrantRevoke: (id: string) =>
    invokeCommand<void>("ai_grant_revoke", { request: { id } }),
  lessonTemplateList: () => invokeCommand<LessonTemplate[]>("lesson_template_list"),
  adminTypeList: () => invokeCommand<AdminTaskType[]>("admin_type_list"),
  adminTaskList: (request: { status?: string; typeId?: string; classId?: string; includeArchived?: boolean } = {}) =>
    invokeCommand<AdminTask[]>("admin_task_list", { request }),
  adminTaskUpsert: (request: AdminTaskUpsertInput) =>
    invokeCommand<AdminTask>("admin_task_upsert", { request }),
  adminArchiveRun: (ids: string[]) =>
    invokeCommand<{ archived: number }>("admin_archive_run", { request: { ids } }),
  adminTaskRestore: (id: string) =>
    invokeCommand<{ restored: number }>("admin_task_restore", { request: { id } }),
  openlessonList: (request: { status?: string; subjectId?: string; keyword?: string } = {}) =>
    invokeCommand<OpenLesson[]>("openlesson_list", { request }),
  openlessonUpsert: (request: OpenLessonUpsertInput) =>
    invokeCommand<OpenLesson>("openlesson_upsert", { request }),
  openlessonUpdateStatus: (id: string, status: OpenLesson["status"]) =>
    invokeCommand<OpenLesson>("openlesson_update_status", { request: { id, status } }),
  openlessonMaterials: (openLessonId: string) =>
    invokeCommand<OpenLessonMaterial[]>("openlesson_materials", { request: { openLessonId } }),
  openlessonObservations: (openLessonId: string) =>
    invokeCommand<OpenLessonObservation[]>("openlesson_observations", { request: { openLessonId } }),
  openlessonReflections: (openLessonId: string) =>
    invokeCommand<OpenLessonReflection[]>("openlesson_reflections", { request: { openLessonId } }),
  openlessonObservationAdd: (
    openLessonId: string,
    observation: { observerName: string; observerOrg?: string; comments: string; observedAt?: string },
  ) =>
    invokeCommand<OpenLessonObservation>("openlesson_observation_add", {
      request: { openLessonId },
      observation,
    }),
  openlessonReflectionSave: (openLessonId: string, reflection: { stage: "pre" | "post"; content: string }) =>
    invokeCommand<OpenLessonReflection>("openlesson_reflection_save", {
      request: { openLessonId },
      reflection,
    }),
  growthLogList: (limit?: number) =>
    invokeCommand<GrowthLog[]>("growth_log_list", { request: { limit } }),
  growthLogAdd: (kind: string, title: string, detail?: unknown) =>
    invokeCommand<GrowthLog>("growth_log_add", { request: { kind, title, detail } }),
};

export function isAppInfo(value: unknown): value is AppInfo {
  if (!isRecord(value)) return false;
  return (
    typeof value.version === "string" &&
    Number.isInteger(value.schema_version as number) &&
    (value.schema_version as number) >= 0 &&
    typeof value.data_dir === "string" &&
    typeof value.encrypted === "boolean"
  );
}
