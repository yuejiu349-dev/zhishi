import { invoke } from "@tauri-apps/api/core";
import type {
  AcademicYear,
  AdminTask,
  AdminTaskType,
  AdminTaskUpsertInput,
  AiChatMessage,
  AiChatReply,
  AiProvider,
  AiProviderUpsertInput,
  AiTestResult,
  AppInfo,
  Attachment,
  AttachmentLibraryItem,
  AuditEntry,
  BackupHealth,
  BackupRecord,
  ChapterNode,
  ChapterUpsertInput,
  ClassRole,
  ClassRoleCreateInput,
  ClassRoleUpdateInput,
  ClassRoom,
  CommandEnvelope,
  ErrorCode,
  FilePickResult,
  GrowthLog,
  IntegrityReport,
  Lesson,
  LessonCreateInput,
  LessonSaveVersionInput,
  LessonTemplate,
  LessonVersion,
  LessonVersionSaved,
  LessonWorkflow,
  OpenLesson,
  OpenLessonMaterial,
  OpenLessonObservation,
  OpenLessonReflection,
  OpenLessonUpsertInput,
  QuickNote,
  QuickNoteListInput,
  QuickNoteUpsertInput,
  RestorePlan,
  ScheduleAdjustment,
  ScheduleAdjustmentHistory,
  ScheduleAdjustmentInput,
  ScheduleBulkResult,
  ScheduleListInput,
  ScheduleOccurrence,
  ScheduleSeriesCreateInput,
  ScheduleSeriesUpdateInput,
  ScheduleUpsertInput,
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
  Textbook,
  TextbookUpsertInput,
  TodayOverview,
  WorkflowHistory,
  WorkflowUpsertInput,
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

/** 本地核心给教师看的风险说明：操作可以做，但会波及其他数据，需要教师确认。 */
export type RiskNotice = {
  summary: string;
  impact: string[];
  reversible: boolean;
  advice: string;
};

export class CoreCommandError extends Error {
  readonly code: ErrorCode;
  readonly hint?: string;
  readonly detail?: unknown;
  readonly risk?: RiskNotice;

  constructor(code: ErrorCode, message: string, hint?: string, detail?: unknown, risk?: RiskNotice) {
    super(message);
    this.name = "CoreCommandError";
    this.code = code;
    this.hint = hint;
    this.detail = detail;
    this.risk = risk;
  }
}

function readRisk(value: unknown): RiskNotice | undefined {
  if (!isRecord(value) || typeof value.summary !== "string" || !Array.isArray(value.impact)) return undefined;
  return {
    summary: value.summary,
    impact: value.impact.filter((item): item is string => typeof item === "string"),
    reversible: value.reversible === true,
    advice: typeof value.advice === "string" ? value.advice : "",
  };
}

/** 从异常里取出风险说明；不是风险类错误时返回 null。 */
export function riskOf(cause: unknown): RiskNotice | null {
  return cause instanceof CoreCommandError && cause.risk ? cause.risk : null;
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
      readRisk(error.error.risk),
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
      readRisk(failure.error.risk),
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
    textbookId?: string;
    chapterId?: string;
    keyword?: string;
  } = {}) => invokeCommand<Lesson[]>("lesson_list", { request }),
  lessonCreate: (request: LessonCreateInput) =>
    invokeCommand<Lesson>("lesson_create", { request }),
  textbookList: (request: { subjectId?: string; includeArchived?: boolean } = {}) =>
    invokeCommand<Textbook[]>("textbook_list", { request }),
  textbookUpsert: (request: TextbookUpsertInput) =>
    invokeCommand<Textbook>("textbook_upsert", { request }),
  textbookArchive: (id: string, archived: boolean) =>
    invokeCommand<Textbook>("textbook_archive", { request: { id, archived } }),
  chapterTree: (request: {
    textbookId?: string;
    subjectId?: string;
    includeArchived?: boolean;
  } = {}) => invokeCommand<ChapterNode[]>("chapter_tree", { request }),
  chapterUpsert: (request: ChapterUpsertInput) =>
    invokeCommand<ChapterNode>("chapter_upsert", { request }),
  chapterDelete: (id: string, force = false) =>
    invokeCommand<{ deleted: number }>("chapter_delete", { request: { id, force } }),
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
  /** 弹出系统“打开文件”对话框，只返回选中的路径；用户取消时 path 为 null。 */
  dialogPickFile: (title?: string) =>
    invokeCommand<FilePickResult>("dialog_pick_file", { request: { title } }),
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
  // ---- 今日工作台 ----
  todayOverview: () => invokeCommand<TodayOverview>("today_overview"),
  scheduleList: (request: ScheduleListInput = {}) =>
    invokeCommand<ScheduleOccurrence[]>("schedule_list", { request }),
  scheduleUpsert: (request: ScheduleUpsertInput) =>
    invokeCommand<ScheduleOccurrence>("schedule_upsert", { request }),
  scheduleAdjust: (request: ScheduleAdjustmentInput) =>
    invokeCommand<ScheduleAdjustment>("schedule_adjust", { request }),
  quickNoteList: (request: QuickNoteListInput = {}) =>
    invokeCommand<QuickNote[]>("quick_note_list", { request }),
  quickNoteSave: (request: QuickNoteUpsertInput) =>
    invokeCommand<QuickNote>("quick_note_save", { request }),
  /** 把收件箱里的随手记归类；归类为 todo/teaching 时可挂到课节或任务上。 */
  quickNoteCategorize: (
    id: string,
    category: QuickNoteUpsertInput["category"] & string,
    links: { lessonId?: string; taskId?: string } = {},
  ) => invokeCommand<QuickNote>("quick_note_categorize", { request: { id, category, ...links } }),
  /** 某个课节的全部工作流记录（各阶段、各版本）。 */
  workflowList: (occurrenceId: string) =>
    invokeCommand<LessonWorkflow[]>("workflow_list", { request: { occurrenceId } }),
  /** 上一次已做课后整理的课节的课后记录，用于把遗留内容带到这节课。 */
  workflowPrevious: (occurrenceId: string) =>
    invokeCommand<LessonWorkflow | null>("workflow_previous", { request: { occurrenceId } }),
  workflowSave: (request: WorkflowUpsertInput) =>
    invokeCommand<LessonWorkflow>("workflow_save", { request }),
  // ---- 第二阶段 ----
  /** 新增固定课程：整学期展开；全部时段被占用时返回 E_CONFLICT。 */
  scheduleSeriesCreate: (request: ScheduleSeriesCreateInput) =>
    invokeCommand<ScheduleBulkResult>("schedule_series_create", { request }),
  /** 修改整个学期的固定课程；一行都改不动时返回 E_NOT_FOUND。 */
  scheduleSeriesUpdate: (request: ScheduleSeriesUpdateInput) =>
    invokeCommand<ScheduleBulkResult>("schedule_series_update", { request }),
  /** 删除课节（软删除）。已完成或已有课前/课中记录的先返回带风险说明的 E_CONFLICT，确认后带 force 重试。 */
  scheduleDelete: (id: string, force = false) =>
    invokeCommand<{ deleted: number }>("schedule_delete", { request: { id, force } }),
  scheduleAdjustmentList: (request: { fromDate?: string; toDate?: string; limit?: number } = {}) =>
    invokeCommand<ScheduleAdjustmentHistory[]>("schedule_adjustment_list", { request }),
  /** 同一份教案的历次授课记录。 */
  workflowLessonHistory: (lessonId: string, limit?: number) =>
    invokeCommand<WorkflowHistory[]>("workflow_lesson_history", { request: { lessonId, limit } }),
  textbookDelete: (id: string, force = false) =>
    invokeCommand<{ deleted: number }>("textbook_delete", { request: { id, force } }),
  lessonDelete: (id: string, force = false) =>
    invokeCommand<{ deleted: number }>("lesson_delete", { request: { id, force } }),
  attachmentList: () => invokeCommand<AttachmentLibraryItem[]>("attachment_list"),
  /** 弹出系统“另存为”对话框，只返回目标路径；用户取消时 path 为 null。 */
  dialogPickSave: (title?: string, fileName?: string) =>
    invokeCommand<FilePickResult>("dialog_pick_save", { request: { title, fileName } }),
  // ---- AI ----
  aiProviderList: () => invokeCommand<AiProvider[]>("ai_provider_list"),
  aiProviderUpsert: (request: AiProviderUpsertInput) =>
    invokeCommand<AiProvider>("ai_provider_upsert", { request }),
  aiProviderDelete: (providerId: string) =>
    invokeCommand<void>("ai_provider_delete", { request: { providerId } }),
  aiProviderTest: (providerId: string) =>
    invokeCommand<AiTestResult>("ai_provider_test", { request: { providerId } }),
  aiKeySet: (providerId: string, apiKey: string) =>
    invokeCommand<void>("ai_key_set", { request: { providerId, apiKey } }),
  aiKeyRemove: (providerId: string) =>
    invokeCommand<void>("ai_key_remove", { request: { providerId } }),
  /** 统一 chat 入口：调用前必须先让教师看到将要发送的全部内容并确认。 */
  aiChat: (request: {
    providerId: string;
    purpose: string;
    model?: string;
    messages: AiChatMessage[];
    temperature?: number;
    maxTokens?: number;
  }) => invokeCommand<AiChatReply>("ai_chat", { request }),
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
