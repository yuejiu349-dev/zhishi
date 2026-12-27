export type ErrorCode =
  | "E_VALIDATION"
  | "E_NOT_FOUND"
  | "E_CONFLICT"
  | "E_FORBIDDEN"
  | "E_SCOPE_DENIED"
  | "E_CAP_DENIED"
  | "E_DB_BUSY"
  | "E_DB_CORRUPT"
  | "E_ARCHIVED_READONLY"
  | "E_PACK_FORMAT"
  | "E_PASSPHRASE"
  | "E_VERSION_GATE"
  | "E_AI_UNAVAILABLE"
  | "E_AI_GRANT"
  | "E_IO"
  | "E_INTERNAL";

export type CommandSuccess<T> = {
  ok: true;
  data: T;
  meta?: { tx_id?: string; undo_op_id?: string };
};

export type CommandFailure = {
  ok: false;
  error: {
    code: ErrorCode;
    message: string;
    detail?: unknown;
    hint?: string;
  };
};

export type CommandEnvelope<T> = CommandSuccess<T> | CommandFailure;

export type AppInfo = {
  version: string;
  schema_version: number;
  data_dir: string;
  encrypted: boolean;
};

export type Teacher = {
  id: string;
  name: string;
  title: string | null;
  primarySubjectId: string | null;
  updatedAt: string;
};

export type AcademicYear = {
  id: string;
  name: string;
  startDate: string;
  endDate: string;
  isCurrent: boolean;
};

export type Semester = {
  id: string;
  academicYearId: string;
  name: string;
  seq: number;
  startDate: string;
  endDate: string;
  isCurrent: boolean;
};

export type ClassRoom = {
  id: string;
  name: string;
  grade: string;
  academicYearId: string;
  classNo: number | null;
  status: "active" | "graduated" | "archived";
  studentCount: number;
  headTeacherName: string | null;
  subjectTeachers: { subjectId: string; subjectName: string; teacherName: string }[];
  updatedAt: string;
};

export type School = {
  id: string;
  name: string;
  region: string | null;
  updatedAt: string;
};

export type Workspace = {
  scopeType: "personal" | "class" | "school";
  scopeId: string;
  label: string;
  kindLabel: string;
  anchorId: string;
};

export type Subject = {
  id: string;
  code: string;
  name: string;
  stage: "primary" | "junior" | "senior" | "any";
};

export type RelationshipStatus = "planned" | "active" | "ended";

export type TeachingAssignment = {
  id: string;
  teacherId: string;
  classId: string;
  subjectId: string;
  semesterId: string;
  assignmentKind: "regular" | "temporary" | "long_term_substitute";
  startDate: string;
  endDate: string | null;
  status: RelationshipStatus;
  replacedAssignmentId: string | null;
  note: string | null;
  voidedAt: string | null;
  voidReason: string | null;
};

export type TeachingAssignmentCreateInput = {
  teacherId: string;
  classId: string;
  subjectId: string;
  semesterId: string;
  assignmentKind: TeachingAssignment["assignmentKind"];
  startDate: string;
  endDate?: string;
  replacedAssignmentId?: string;
  note?: string;
};

export type TeachingAssignmentUpdateInput = {
  id: string;
  endDate?: string;
  status?: RelationshipStatus;
  note?: string;
};

export type ClassRole = {
  id: string;
  teacherId: string;
  classId: string;
  semesterId: string;
  role: "homeroom" | "assistant_homeroom" | "grade_coordinator";
  isActing: boolean;
  startDate: string;
  endDate: string | null;
  status: RelationshipStatus;
  replacedRoleId: string | null;
  note: string | null;
  voidedAt: string | null;
  voidReason: string | null;
};

export type ClassRoleCreateInput = {
  teacherId: string;
  classId: string;
  semesterId: string;
  role: ClassRole["role"];
  isActing: boolean;
  startDate: string;
  endDate?: string;
};

export type ClassRoleUpdateInput = {
  id: string;
  endDate?: string;
  status?: RelationshipStatus;
};

export type StudentImportRow = {
  rowNumber: number;
  studentNo: string | null;
  name: string;
  gender: "male" | "female" | "unknown";
  birthYear: number | null;
  guardianName: string | null;
  guardianPhone: string | null;
  guardianRelation: string | null;
  note: string | null;
};

export type StudentImportIssue = {
  rowNumber: number;
  studentNo: string | null;
  name: string | null;
  reason: string;
};

export type StudentImportDuplicate = {
  rowNumber: number;
  studentNo: string;
  name: string;
  existingStudentId: string | null;
  disposition: "update" | "skipped";
  reason: string;
};

export type StudentImportPreview = {
  parsed: StudentImportRow[];
  duplicates: StudentImportDuplicate[];
  invalid: StudentImportIssue[];
};

export type StudentImportResult = { created: number; updated: number; skipped: number };

export type StudentClassHistory = {
  id: string;
  classId: string;
  className: string;
  semesterId: string;
  semesterName: string;
  enrolledOn: string;
  leftOn: string | null;
  reason: "enroll" | "upgrade" | "transfer_in" | "transfer_out" | "graduate" | "repeat";
  note: string | null;
};

export type Student = {
  id: string;
  studentNo: string | null;
  name: string;
  gender: "male" | "female" | "unknown";
  birthYear: number | null;
  guardianName: string | null;
  guardianPhone: string | null;
  guardianRelation: string | null;
  enrolledStatus: "active" | "transferred" | "graduated" | "suspended";
  note: string | null;
  rowVersion: number;
  currentClassId: string | null;
  currentClassName: string | null;
  currentSemesterId: string | null;
  updatedAt: string;
  history: StudentClassHistory[];
};

export type StudentUpdateInput = {
  id: string;
  studentNo?: string;
  name?: string;
  gender?: Student["gender"];
  birthYear?: number;
  guardianName?: string;
  guardianPhone?: string;
  guardianRelation?: string;
  note?: string;
};

export type Scope = {
  type: "personal" | "class" | "school";
  id: string;
};

export type LessonStatus = "draft" | "ready" | "taught" | "archived";

export type Lesson = {
  id: string;
  authorTeacherId: string;
  scopeType: "personal" | "class" | "school";
  scopeId: string;
  title: string;
  subjectId: string;
  grade: string | null;
  textbookId: string | null;
  chapterId: string | null;
  semesterId: string | null;
  teachingAssignmentId: string | null;
  templateId: string | null;
  currentVersionId: string | null;
  lessonDate: string | null;
  status: LessonStatus;
  visibility: "private" | "group" | "school";
  rowVersion: number;
  createdAt: string;
  updatedAt: string;
  versionCount: number;
};

export type LessonCreateInput = {
  title: string;
  subjectId: string;
  scopeType?: "personal" | "class" | "school";
  scopeId?: string;
  grade?: string;
  textbookId?: string;
  chapterId?: string;
  semesterId?: string;
  teachingAssignmentId?: string;
  templateId?: string;
  lessonDate?: string;
  visibility?: "private" | "group" | "school";
};

export type LessonVersionSource = "manual" | "ai_draft" | "ai_edited" | "import";

export type LessonVersion = {
  id: string;
  lessonId: string;
  versionNo: number;
  source: LessonVersionSource;
  parentVersionId: string | null;
  title: string | null;
  content: Record<string, unknown>;
  aiRequestId: string | null;
  note: string | null;
  createdAt: string;
};

export type LessonSaveVersionInput = {
  lessonId: string;
  content: Record<string, unknown>;
  source?: LessonVersionSource;
  parentVersionId?: string;
  title?: string;
  note?: string;
};

export type LessonVersionSaved = { versionId: string; versionNo: number };

/** 教材：停用（isArchived）≠ 删除；停用后不能再编辑其章节。 */
export type Textbook = {
  id: string;
  subjectId: string;
  subjectName: string | null;
  name: string;
  edition: string | null;
  grade: string | null;
  isArchived: boolean;
  chapterCount: number;
  lessonCount: number;
  createdAt: string;
  updatedAt: string;
};

export type TextbookUpsertInput = {
  id?: string;
  subjectId: string;
  name: string;
  edition?: string;
  grade?: string;
};

/** 章节树节点：叶子节点（isPeriod）即一个课时，可挂教案、可排课。 */
export type ChapterNode = {
  id: string;
  textbookId: string | null;
  parentId: string | null;
  seq: number;
  title: string;
  isPeriod: boolean;
  lessonCount: number;
  children: ChapterNode[];
};

export type ChapterUpsertInput = {
  id?: string;
  textbookId?: string;
  parentId?: string;
  title: string;
  seq?: number;
  /** 仅更新时有效：把章节提到教材根层级。 */
  makeRoot?: boolean;
};

// ---------- 今日工作台 / 课程表 / 课程工作流 ----------

/** 课节状态：scheduled 已排 / cancelled 已停课 / done 已上完（课后整理保存后）。 */
export type ScheduleStatus = "scheduled" | "cancelled" | "done";

/** 调课登记类型：调时间 / 换教室 / 代课 / 补课 / 停课。 */
export type ScheduleAdjustmentKind =
  | "reschedule"
  | "room_change"
  | "substitute"
  | "makeup"
  | "cancel";

/** 课程工作流阶段：课前 / 课中 / 课后。 */
export type WorkflowStage = "pre" | "during" | "post";

/** 随手记分类。未分类的进 inbox（收件箱）。 */
export type QuickNoteCategory =
  | "inbox"
  | "class_observation"
  | "student_note"
  | "idea"
  | "todo"
  | "teaching";

export type ScheduleOccurrence = {
  id: string;
  semesterId: string;
  classId: string | null;
  subjectId: string | null;
  teacherId: string | null;
  lessonId: string | null;
  /** ISO 日期，如 2026-11-27。 */
  occurrenceDate: string;
  slot: number;
  startTime: string | null;
  endTime: string | null;
  room: string | null;
  isRecurring: boolean;
  /** 1–7，周日为 7；仅循环课节有值。 */
  weekday: number | null;
  status: ScheduleStatus;
  notes: string | null;
  rowVersion: number;
  createdAt: string;
  updatedAt: string;
  className: string | null;
  subjectName: string | null;
  teacherName: string | null;
  lessonTitle: string | null;
};

export type ScheduleListInput = {
  fromDate?: string;
  toDate?: string;
  semesterId?: string;
  classId?: string;
  /** 默认不含已停课的课节。 */
  includeCancelled?: boolean;
  /** 只看我任教的班。 */
  onlyMyClasses?: boolean;
};

export type ScheduleUpsertInput = {
  /** 为空即新建。 */
  id?: string;
  semesterId: string;
  occurrenceDate: string;
  slot: number;
  classId?: string;
  subjectId?: string;
  lessonId?: string;
  startTime?: string;
  endTime?: string;
  room?: string;
  isRecurring?: boolean;
  weekday?: number;
  notes?: string;
};

export type ScheduleAdjustmentInput = {
  occurrenceId: string;
  adjustmentKind: ScheduleAdjustmentKind;
  /** reschedule / makeup 必填；目标时段被占用返回 E_CONFLICT。 */
  targetDate?: string;
  targetSlot?: number;
  /** substitute 必填。 */
  substituteTeacherId?: string;
  /** room_change 必填。 */
  newRoom?: string;
  /** 必填，过短返回 E_VALIDATION。 */
  reason: string;
};

export type ScheduleAdjustment = {
  id: string;
  occurrenceId: string;
  adjustmentKind: ScheduleAdjustmentKind;
  targetDate: string | null;
  targetSlot: number | null;
  substituteTeacherId: string | null;
  newRoom: string | null;
  reason: string;
  appliedAt: string;
  appliedBy: string;
};

export type QuickNote = {
  id: string;
  teacherId: string;
  content: string;
  category: QuickNoteCategory;
  occurredAt: string;
  classId: string | null;
  studentId: string | null;
  lessonId: string | null;
  occurrenceId: string | null;
  taskId: string | null;
  rowVersion: number;
  createdAt: string;
  updatedAt: string;
  className: string | null;
};

export type QuickNoteListInput = {
  category?: QuickNoteCategory;
  lessonId?: string;
  occurrenceId?: string;
  limit?: number;
};

export type QuickNoteUpsertInput = {
  /** 为空即新建。更新时不改动 lessonId。 */
  id?: string;
  content: string;
  /** 省略或非法值按 inbox 处理。 */
  category?: QuickNoteCategory;
  occurredAt?: string;
  classId?: string;
  studentId?: string;
  lessonId?: string;
  occurrenceId?: string;
  taskId?: string;
};

export type WorkflowContent = Record<string, unknown>;

export type LessonWorkflow = {
  id: string;
  occurrenceId: string;
  lessonId: string | null;
  stage: WorkflowStage;
  /** 同一课节同一阶段每保存一次 +1。 */
  workflowVersion: number;
  content: WorkflowContent;
  capturedAt: string;
};

export type WorkflowUpsertInput = {
  occurrenceId: string;
  lessonId?: string;
  stage: WorkflowStage;
  content: WorkflowContent;
};

export type TodayOverview = {
  today: string;
  /** 1–7，周日为 7。 */
  weekday: number;
  weekdayLabel: string;
  courseCount: number;
  unscheduledPreps: number;
  overdueTasks: number;
  todoToday: number;
};

/** 原生文件选择框的结果；用户取消时 path 为 null。 */
export type FilePickResult = { path: string | null };

export type Attachment = {
  id: string;
  sha256: string;
  fileName: string;
  mime: string | null;
  sizeBytes: number;
  createdAt: string;
  deduplicated: boolean;
};

export type AttachmentLinkType =
  | "lesson"
  | "lesson_version"
  | "open_lesson"
  | "open_lesson_material"
  | "material"
  | "admin_task"
  | "admin_material"
  | "observation"
  | "teacher_log"
  | "student"
  | "case_package"
  | "other";

export type BackupKind = "auto" | "manual" | "external" | "pre_restore";

export type BackupRecord = {
  backupId: string;
  path: string;
  kind: BackupKind;
  verified: boolean;
  sizeBytes: number;
  sha256: string;
  createdAt: string;
  consistency: string;
  missing: string[];
  encryption: string;
};

export type BackupHealth = {
  lastLocalAt: string | null;
  lastExternalAt: string | null;
  sameDiskWarning: boolean;
  staleDays: number | null;
  totalBackups: number;
};

export type RestorePlan = {
  planToken: string;
  compatible: boolean;
  needPreBackup: boolean;
  backupSchemaVersion: number;
  currentSchemaVersion: number;
  attachmentCount: number;
  warnings: string[];
  expiresAt: string;
};

export type IntegrityReport = {
  integrity: string;
  foreignKeyViolations: number;
  scopeOrphans: number;
  counts: {
    teachers: number;
    classes: number;
    students: number;
    lessons: number;
    attachments: number;
  };
  schemaVersion: number;
};

export type AuditEntry = {
  id: string;
  at: string;
  actorTeacherId: string | null;
  action: string;
  objectType: string | null;
  objectRefHash: string | null;
  scopeType: string | null;
  scopeId: string | null;
  result: "ok" | "denied" | "error";
  metaJson: string | null;
};

export type LessonTemplate = {
  id: string;
  name: string;
  subjectId: string | null;
  structure: Record<string, unknown>;
  isBuiltin: boolean;
};

export type AdminTaskType = {
  id: string;
  name: string;
  icon: string | null;
  fieldSchema: unknown;
  checklistTemplate: unknown;
  defaultDueOffsetDays: number | null;
  isBuiltin: boolean;
};

export type AdminTask = {
  id: string;
  typeId: string;
  typeName: string;
  scopeType: string;
  scopeId: string;
  title: string;
  description: string | null;
  dueAt: string | null;
  remindAt: string | null;
  status: "todo" | "doing" | "blocked" | "done" | "cancelled";
  priority: 1 | 2 | 3;
  assigneeTeacherId: string | null;
  relatedClassId: string | null;
  relatedStudentId: string | null;
  source: string;
  /** 关联的课节 ID（schedule_occurrences.id）；个人待办可没有。 */
  sourceRef: string | null;
  archivedAt: string | null;
  rowVersion: number;
  createdAt: string;
  updatedAt: string;
};

export type AdminTaskUpsertInput = {
  id?: string;
  typeId: string;
  scopeType?: string;
  scopeId?: string;
  title: string;
  description?: string;
  dueAt?: string;
  remindAt?: string;
  status?: AdminTask["status"];
  priority?: 1 | 2 | 3;
  assigneeTeacherId?: string;
  relatedClassId?: string;
  relatedStudentId?: string;
  /** 关联的课节 ID；更新时不传表示保持原关联。 */
  sourceRef?: string;
};

// ---------- 第二阶段：课程表固定课程 / 调整历史 / 同教案授课记录 ----------

/** 新增一门固定课程：按学期起止日期展开成每个上课日的实例。 */
export type ScheduleSeriesCreateInput = {
  semesterId: string;
  /** 1=周一 … 7=周日。 */
  weekday: number;
  slot: number;
  /** 连堂节数 1–3，默认 1。 */
  periods?: number;
  classId?: string;
  subjectId?: string;
  lessonId?: string;
  startTime?: string;
  endTime?: string;
  room?: string;
  notes?: string;
  /** all=每周；odd=单周；even=双周。周次从学期开始日期所在周算第 1 周。 */
  weekParity?: "all" | "odd" | "even";
  /** 课程自身起止日期（须落在学期内）。 */
  fromDate?: string;
  toDate?: string;
};

/** 批量结果：affected 实际写入行数；skipped 因时段被占用而跳过的行数及日期。 */
export type ScheduleBulkResult = { affected: number; skipped: number; skippedDates: string[] };

/** 修改整个学期的固定课程：命中“同学期、同星期、同节次”的全部未上课实例。 */
export type ScheduleSeriesUpdateInput = {
  semesterId: string;
  weekday: number;
  slot: number;
  /** 用来区分同一时段的单双周两门课。 */
  classId?: string;
  subjectId?: string;
  /** 只改这一天及以后的实例；不传 = 从今天起。 */
  fromDate?: string;
  newWeekday?: number;
  newSlot?: number;
  classIdNew?: string;
  subjectIdNew?: string;
  lessonIdNew?: string;
  clearLesson?: boolean;
  startTime?: string;
  endTime?: string;
  room?: string;
  notes?: string;
};

export type ScheduleAdjustmentHistory = {
  id: string;
  occurrenceId: string;
  adjustmentKind: ScheduleAdjustmentKind;
  targetDate: string | null;
  targetSlot: number | null;
  newRoom: string | null;
  reason: string;
  appliedAt: string;
  /** 被调整课程当前所在的日期与节次。 */
  occurrenceDate: string | null;
  slot: number | null;
  className: string | null;
  subjectName: string | null;
};

/** 同一份教案的历次实际授课记录（工作流快照）。 */
export type WorkflowHistory = {
  id: string;
  occurrenceId: string;
  occurrenceDate: string;
  slot: number;
  className: string | null;
  subjectName: string | null;
  stage: WorkflowStage;
  workflowVersion: number;
  content: WorkflowContent;
  capturedAt: string;
};

export type AttachmentLinkInfo = {
  linkId: string;
  linkType: string;
  targetId: string;
  targetLabel: string | null;
};

/** 附件库全量列表项（来自数据库，重启后仍在）。 */
export type AttachmentLibraryItem = {
  id: string;
  sha256: string;
  fileName: string;
  mime: string | null;
  sizeBytes: number;
  createdAt: string;
  links: AttachmentLinkInfo[];
};

// ---------- AI 服务商 ----------

export type AiProvider = {
  id: string;
  name: string;
  /** openai_compatible | deepseek | ollama */
  kind: string;
  baseUrl: string;
  defaultModel: string;
  paramsJson: string | null;
  /** 只暴露“是否已配置”，密钥本体永不出后端。 */
  hasKey: boolean;
  isDefault: boolean;
  status: string;
  lastTestedAt: string | null;
  updatedAt: string;
};

export type AiProviderUpsertInput = {
  id?: string;
  name: string;
  kind: "openai_compatible" | "deepseek" | "ollama";
  baseUrl?: string;
  defaultModel: string;
  paramsJson?: string;
  isDefault?: boolean;
};

export type AiTestResult = {
  ok: boolean;
  latencyMs: number;
  errorCode: string;
  message: string;
  testedAt: string;
};

export type AiChatMessage = { role: "system" | "user" | "assistant"; content: string };

export type AiChatReply = {
  content: string;
  model: string;
  latencyMs: number;
  tokensIn: number | null;
  tokensOut: number | null;
};

export type OpenLesson = {
  id: string;
  authorTeacherId: string;
  scopeType: string;
  scopeId: string;
  title: string;
  subjectId: string;
  grade: string | null;
  classId: string | null;
  lessonId: string | null;
  lessonDate: string | null;
  location: string | null;
  lessonType: "school" | "district" | "city" | "demo" | "contest" | "other";
  status: "draft" | "preparing" | "taught" | "reviewed" | "archived";
  relation: string;
  visibility: string;
  summary: string | null;
  rowVersion: number;
  createdAt: string;
  updatedAt: string;
};

export type OpenLessonUpsertInput = {
  id?: string;
  title: string;
  subjectId: string;
  scopeType?: string;
  scopeId?: string;
  grade?: string;
  classId?: string;
  lessonId?: string;
  lessonDate?: string;
  location?: string;
  lessonType?: OpenLesson["lessonType"];
  visibility?: string;
  summary?: string;
};

export type OpenLessonMaterial = {
  id: string;
  openLessonId: string;
  kind: "plan" | "slide" | "handout" | "experiment" | "video" | "photo" | "other";
  attachmentId: string | null;
  lessonVersionId: string | null;
  title: string | null;
  seq: number;
  createdAt: string;
};

export type OpenLessonObservation = {
  id: string;
  openLessonId: string;
  observerName: string;
  observerOrg: string | null;
  score: unknown;
  comments: string;
  observedAt: string | null;
  createdAt: string;
};

export type OpenLessonReflection = {
  id: string;
  openLessonId: string;
  stage: "pre" | "post";
  content: string;
  versionNo: number;
  createdAt: string;
};

export type GrowthLog = {
  id: string;
  teacherId: string;
  at: string;
  kind: string;
  title: string;
  detail: unknown;
};

/** 教案正文的结构：按常用教学环节分字段，方便逐项编辑与 AI 辅助。 */
export type LessonPlanContent = {
  objectives?: string;
  keyPoints?: string;
  preparation?: string;
  activities?: string;
  /** 教学过程：若干环节。 */
  stages?: { title: string; detail: string; minutes?: string }[];
  blackboard?: string;
  homework?: string;
  [key: string]: unknown;
};
