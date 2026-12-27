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

export type Attachment = {
  id: string;
  linkId?: string;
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

// ---------- 本轮集中完善：课程表 / 授课实例 ----------

export type ScheduleRule = {
  id: string;
  teacherId: string;
  teachingAssignmentId: string;
  semesterId: string;
  classId: string;
  className: string;
  subjectId: string;
  subjectName: string;
  weekday: number;
  periodNo: number;
  startTime: string;
  endTime: string;
  room: string | null;
  defaultLessonId: string | null;
  defaultChapterId: string | null;
  note: string | null;
  createdAt: string;
  updatedAt: string;
};

export type ScheduleRuleUpsertInput = {
  id?: string;
  teachingAssignmentId: string;
  semesterId: string;
  weekday: number;
  periodNo: number;
  startTime: string;
  endTime: string;
  room?: string;
  defaultLessonId?: string;
  defaultChapterId?: string;
  note?: string;
};

export type ScheduleOverrideType =
  | "reschedule"
  | "substitute"
  | "cancelled"
  | "makeup"
  | "room_change"
  | "exam"
  | "activity";

export type ScheduleOverride = {
  id: string;
  ruleId: string | null;
  teacherId: string;
  teachingAssignmentId: string | null;
  classId: string | null;
  className: string | null;
  subjectId: string | null;
  semesterId: string;
  sessionDate: string;
  overrideType: ScheduleOverrideType;
  newDate: string | null;
  newPeriodNo: number | null;
  newStartTime: string | null;
  newEndTime: string | null;
  substituteTeacherId: string | null;
  substituteName: string | null;
  room: string | null;
  note: string | null;
  createdAt: string;
  updatedAt: string;
};

export type ScheduleOverrideCreateInput = {
  ruleId?: string;
  semesterId: string;
  sessionDate: string;
  overrideType: ScheduleOverrideType;
  newDate?: string;
  newPeriodNo?: number;
  newStartTime?: string;
  newEndTime?: string;
  substituteTeacherId?: string;
  substituteName?: string;
  room?: string;
  note?: string;
  teachingAssignmentId?: string;
};

export type ClassSession = {
  id: string;
  sessionDate: string;
  semesterId: string;
  teachingAssignmentId: string | null;
  classId: string;
  className: string;
  subjectId: string | null;
  subjectName: string | null;
  teacherId: string;
  ruleId: string | null;
  overrideId: string | null;
  periodNo: number | null;
  startTime: string | null;
  endTime: string | null;
  room: string | null;
  substituteName: string | null;
  sessionKind: "regular" | "makeup" | "exam" | "activity";
  status: "planned" | "done" | "cancelled";
  lessonId: string | null;
  lessonTitle: string | null;
  lessonVersionId: string | null;
  lessonVersionNo: number | null;
  chapterId: string | null;
  chapterTitle: string | null;
  prepStatus: "todo" | "doing" | "done";
  prepNote: string | null;
  actualProgress: string | null;
  unfinished: string | null;
  reflection: string | null;
  nextAdjustments: string | null;
  observations: string | null;
  homework: string | null;
  classAdjustments: string | null;
  createdAt: string;
  updatedAt: string;
};

export type SessionLeftovers = {
  previousSessionId: string | null;
  previousDate: string | null;
  lessonTitle: string | null;
  actualProgress: string | null;
  unfinished: string | null;
  nextAdjustments: string | null;
  observations: string | null;
};

export type TeachingMaterial = {
  id: string;
  title: string;
  kind: "doc" | "slide" | "video" | "image" | "link" | "experiment" | "other";
  attachmentId: string | null;
  url: string | null;
  subjectId: string | null;
  grade: string | null;
  tags: string | null;
  note: string | null;
  createdAt: string;
  updatedAt: string;
};

export type MaterialCreateInput = {
  title: string;
  kind: string;
  attachmentId?: string;
  url?: string;
  subjectId?: string;
  grade?: string;
  tags?: string;
  note?: string;
};

// ---------- 工作任务 / 随手记录 ----------

export type WorkTaskCategory = "prep" | "teaching" | "classwork" | "admin_research";

export type WorkTask = {
  id: string;
  teacherId: string;
  category: WorkTaskCategory;
  title: string;
  detail: string | null;
  source: "manual" | "schedule" | "admin";
  sourceRefId: string | null;
  sessionId: string | null;
  sessionDate: string | null;
  classId: string | null;
  className: string | null;
  priority: "low" | "normal" | "high";
  status: "todo" | "doing" | "done";
  dueAt: string | null;
  completedAt: string | null;
  createdAt: string;
  updatedAt: string;
};

export type WorkTaskCreateInput = {
  category: string;
  title: string;
  detail?: string;
  source?: string;
  sourceRefId?: string;
  sessionId?: string;
  classId?: string;
  priority?: string;
  dueAt?: string;
};

export type WorkTaskUpdateInput = {
  id: string;
  category?: string;
  title?: string;
  detail?: string;
  priority?: string;
  dueAt?: string | null;
  status?: string;
};

export type QuickNote = {
  id: string;
  teacherId: string;
  content: string;
  filedKind: "work_task" | "growth_log" | null;
  filedRefId: string | null;
  createdAt: string;
  updatedAt: string;
};

export type TodayCounts = {
  date: string;
  weekday: number;
  sessionTotal: number;
  prepPending: number;
  taskTodo: number;
  taskOverdue: number;
};

// ---------- 教材 / 章节 ----------

export type Textbook = {
  id: string;
  subjectId: string;
  subjectName: string | null;
  name: string;
  edition: string | null;
  grade: string | null;
  chapterCount: number;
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

export type Chapter = {
  id: string;
  textbookId: string;
  parentId: string | null;
  seq: number;
  title: string;
  depth: number;
  lessonCount: number;
  createdAt: string;
};

export type ChapterUpsertInput = {
  id?: string;
  textbookId: string;
  parentId?: string;
  title: string;
  seq?: number;
};

export type ImportChapterRow = { title: string; depth: number };

export type TextbookImportPreview = {
  rows: ImportChapterRow[];
  warnings: string[];
};

// ---------- AI 服务 ----------

export type AiProvider = {
  id: string;
  name: string;
  kind: "deepseek" | "openai_compatible";
  baseUrl: string;
  defaultModel: string;
  paramsJson: string | null;
  hasKey: boolean;
  isDefault: boolean;
  status: "unconfigured" | "ok" | "error";
  lastTestedAt: string | null;
  createdAt: string;
  updatedAt: string;
};

export type AiProviderSaveInput = {
  id?: string;
  name: string;
  kind?: string;
  baseUrl: string;
  defaultModel: string;
  paramsJson?: string;
  apiKey?: string;
  isDefault?: boolean;
};

export type AiProviderTest = {
  ok: boolean;
  message: string;
  latencyMs: number | null;
  model: string | null;
};

export type AiChatMessage = {
  role: "system" | "user" | "assistant";
  content: string;
};

export type AiChatPreview = {
  providerId: string;
  providerName: string;
  model: string;
  payloadJson: string;
  payloadHash: string;
  containsStudentData: boolean;
};

export type AiChatResult = {
  requestId: string;
  providerId: string;
  model: string;
  content: string;
  tokensIn: number | null;
  tokensOut: number | null;
};

export type DataGrant = {
  id: string;
  teacherId: string;
  purpose: string;
  level: string;
  scopeJson: string;
  payloadHash: string | null;
  includeNames: boolean;
  createdAt: string;
  expiresAt: string;
  usedAt: string | null;
  revokedAt: string | null;
};
