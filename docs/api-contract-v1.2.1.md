# 知师核心模块接口契约（V1.2.1）

> 变更范围：只改与六项修订相关的部分。envelope、错误传递、事务归属、repo 分层规则沿用 V1.2，不重写。
> 修订点标记：**R1 所有权** · **R2 关系拆分** · **R3 离线分享** · **R4 单库归档** · **R5 备份双通道** · **R6 表分层**

---

## 1. 统一返回 envelope（沿用 V1.2）

```ts
type Ok<T> = { ok: true; data: T; meta?: { tx_id?: string; undo_op_id?: string } };
type Err = { ok: false; error: { code: ErrCode; message: string; detail?: unknown; hint?: string } };
```

### 错误码（新增 5 个，其余沿用）

| code | 含义 | 前端处理 |
|---|---|---|
| `E_SCOPE_DENIED` | **R1** 不在该数据归属空间内（非本班/非本人空间） | 隐藏入口，提示"该数据属于其他班级或教师" |
| `E_ARCHIVED_READONLY` | **R4** 记录已归档，业务列只读 | 展示"恢复后可编辑"按钮 |
| `E_PACK_FORMAT` | **R3** `.zscase` 格式/版本/校验不通过 | 展示具体失败文件与原因 |
| `E_PASSPHRASE` | **R5** 恢复口令错误或包被篡改 | 允许重试，不泄露区分信息 |
| `E_VERSION_GATE` | 版本闸门（沿用，扩展包与恢复共用） | 展示原因 |

其余：`E_VALIDATION` `E_NOT_FOUND` `E_CONFLICT` `E_FORBIDDEN` `E_CAP_DENIED` `E_DB_BUSY` `E_DB_CORRUPT` `E_AI_UNAVAILABLE` `E_AI_GRANT` `E_IO` `E_INTERNAL`。

---

## 2. 分层与事务（沿用 V1.2，只补一条）

```rust
pub struct Db;
impl Db {
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T>;
    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T>;
}
```

**R1 补充**：所有写操作在事务内必须先过 `policy::ensure_scope(&actor, scope)`，再过 `policy::ensure_action(&actor, action, resource)`。
顺序不可颠倒——空间准入是硬边界，动作权限是软授权。合并成一个函数会导致"有分享授权但不在空间内"的越权路径。

```rust
pub fn ensure_scope(actor: &Actor, scope: &Scope) -> Result<()>;   // personal/class/school
pub fn ensure_action(actor: &Actor, act: Action, res: &Resource) -> Result<()>;
```

事务提交前仍写 `undo_snapshots` 与 `audit_log`；`audit_log.scope_type/scope_id` 与业务行保持一致，便于按空间筛审计。

---

## 3. 命令清单（P0）

### 3.1 系统 / 教师 / 组织

| 命令 | 入参 | 返回 | 修订 |
|---|---|---|---|
| `app_info` | – | `{version, schema_version, data_dir, encrypted}` | |
| `teacher_me` / `teacher_update` | `{name?, title?}` | `TeacherDto` | |
| `teacher_employment_list` | `{teacher_id?}` | `EmploymentDto[]` | **R2** |
| `teacher_employment_add` | `{school_id, start_date, employment_type}` | `EmploymentDto` | **R2** 换校只追加 |
| `teacher_employment_end` | `{id, end_date}` | `{ended}` | **R2** 离职设 end_date，不删行 |
| `school_upsert` | `{id?, name, region?}` | `SchoolDto` | |
| `subject_list` | – | `SubjectDto[]` | |
| `year_list` / `semester_list` | `{yearId?}` | `YearDto[]` / `SemesterDto[]` | |
| `workspace_list` | – | `WorkspaceDto[]` | T3：只读枚举 `v_workspaces`，不新增空间表 |

### 3.2 班级 / 学生（**R1 全部带 scope**）

| 命令 | 入参 | 返回 | 说明 |
|---|---|---|---|
| `class_list` | `{yearId?, includeArchived?}` | `ClassDto[]` | `headTeacherName` 改由 `class_management_roles` 解析 |
| `class_create` / `class_update` / `class_archive` | `{...}` + `scope` | `ClassDto` | 班级本身即 class 空间，创建不写 scope_type |
| `student_import_preview` | `{classId, semesterId, rawText}` | `{parsed[], duplicates[], invalid[]}` | 只预览不落库 |
| `student_import_commit` | `{classId, semesterId, rows[], opId}` | `{created, updated, skipped}` | 单事务、opId 幂等，写 `undo_snapshots` |
| `student_import_undo` | `{opId}` | `{undone}` | 整批撤销；任一学生后续已编辑则整批拒绝 |
| `student_list` | `{classId?, semesterId?, keyword?}` | `StudentDto[]` | 经 `v_student_scope` 判权，含班级历史 |
| `student_update` | `{id, ...}` | `StudentDto` | 需 `E_SCOPE_DENIED` 检查 |
| `student_move` | `{studentId, toClassId, semesterId, reason}` | `{historyId}` | 追加转入行；旧行身份列不改，仅写 `left_on` + `transfer_out` |
| `student_graduate` | `{classId, semesterId}` | `{graduated}` | 批量置 `left_on` + reason=graduate |

### 3.3 任教关系与管理关系（**R2 拆成两组命令**）

| 命令 | 入参 | 返回 |
|---|---|---|
| `teaching_assign_create` | `{teacherId, classId, subjectId, semesterId, assignmentKind, startDate, endDate?, replacedAssignmentId?}` | `TeachingAssignmentDto` |
| `teaching_assign_update` | `{id, endDate?, status?, note?}` | `TeachingAssignmentDto` |
| `teaching_assign_end` | `{id, endDate}` | `{ended}` |
| `teaching_assign_void` | `{id, reason}` | `TeachingAssignmentDto` | 录错作废；原因至少 4 字，不删除原行 |
| `teaching_assign_list` | `{classId?, teacherId?, semesterId?}` | `TeachingAssignmentDto[]` |
| `class_role_assign_create` | `{teacherId, classId, semesterId, role, isActing, startDate, endDate?}` | `ClassRoleDto` |
| `class_role_assign_update` | `{id, endDate?, status?}` | `ClassRoleDto` |
| `class_role_assign_end` | `{id, endDate}` | `{ended}` |
| `class_role_assign_void` | `{id, reason}` | `ClassRoleDto` | 录错作废；原因至少 4 字，不删除原行 |
| `class_role_list` | `{classId?, semesterId?}` | `ClassRoleDto[]` |

规则（服务层强制，DB 有部分唯一索引兜底）：
- 任教必须带 `subject_id`（NOT NULL），管理角色**不允许**带学科；
- 同一班同学期只能有一个在任 `homeroom`；`assistant_homeroom` 可多个；
- 临时代课用 `assignmentKind='temporary'` + `endDate` 必填；代理班主任用 `isActing=1` + `endDate` 必填；
- 任何"结束"都是写 `end_date` + `status='ended'`，**不删除行**；
- 已结束的关系不得被改成 active（避免历史被覆盖），要恢复就新开一行。

### 3.4 教案 / 资源

| 命令 | 入参 | 返回 | 修订 |
|---|---|---|---|
| `lesson_list` | `{scope?, subjectId?, semesterId?, textbookId?, chapterId?, keyword?}` | `LessonDto[]` | **R1**；`textbookId` / `chapterId` 为 P1 追加的可选过滤 |
| `lesson_create` | `{title, subjectId, scope, chapterId?, semesterId?, teachingAssignmentId?}` | `LessonDto` | **R1/R2** 归属任教可选 |
| `lesson_save_version` | `{lessonId, content, source}` | `{versionId, versionNo}` | 只追加 |
| `lesson_version_list` / `lesson_version_get` | `{lessonId}` | `LessonVersionDto[]` | |
| `lesson_set_current_version` | `{lessonId, versionId}` | `{ok}` | 触发器校验同属一个教案 |
| `material_create` / `material_list` | `{...}` + `scope` | `MaterialDto` | **R1** |
| `attachment_upload` | `{filePath, linkType, linkId}` | `AttachmentDto` | 返回真实 sha256 |

### 3.5 行政事务（**R4 归档**）

| 命令 | 入参 | 返回 |
|---|---|---|
| `admin_type_list` / `admin_type_upsert` | `{fieldSchema}` | `AdminTypeDto` |
| `admin_task_create` / `admin_task_update` | `{...}` + `scope` | `AdminTaskDto` |
| `admin_task_list` | `{status?, scope?, archived?: boolean, yearId?}` | `AdminTaskDto[]` |
| `admin_archive_run` | `{yearId, kinds[], note}` | `{batchId, count}` |
| `admin_archive_list` | `{yearId?}` | `ArchiveBatchDto[]` |
| `admin_task_restore` | `{id}` | `{restored}` | 单条恢复（同语句置 `archived_at=NULL`） |
| `archive_batch_restore` | `{batchId}` | `{restored}` | 整批恢复 |
| 归档记录的业务列写入 → `E_ARCHIVED_READONLY` | | |

### 3.6 公开课与离线分享（**R3 新增**）

| 命令 | 入参 | 返回 | 说明 |
|---|---|---|---|
| `openlesson_create` / `_update_status` / `_materials` / `_observations` / `_reflection` | | | 生命周期，沿用 |
| `openlesson_copy` | `{sourceCaseId}` | `OpenLessonDto` | 站内复制，写 `case_lineage(source_kind='internal')` |
| `case_export_preview` | `{caseId, options}` | `{includedFiles[], excluded[], warnings[], estimatedBytes}` | **导出前必看**：列出被剔除的学生姓名/照片 |
| `case_export_run` | `{caseId, outPath, passphrase?, options}` | `{filePath, sha256, exportId}` | 写 `case_exports` |
| `case_import_preview` | `{filePath, passphrase?}` | `{manifest, files[], checks[], compatible}` | 不解包落库，只读 manifest |
| `case_import_commit` | `{filePath, passphrase?, opId}` | `{caseId, kinship}` | 建独立副本 + `case_lineage(source_kind='zscase')` |
| `case_export_list` | `{caseId}` | `CaseExportDto[]` | 留痕，不提供"撤回"（做不到） |

**必须遵守**：
- 导出前 `case_export_preview` 是强制步骤，UI 不得跳过；
- 导入成功后新案例的 `author_teacher_id` = 当前教师，`relation='reused'`（或 `adapted`）；
- 导入不得覆盖任何既有案例，一定是新 `id`；
- 导入失败必须删除 staging 目录与已复制附件，不留半条记录。

### 3.7 成长引擎 / AI（沿用，补 scope）

| 命令 | 修订 |
|---|---|
| `growth_record_events` / `_profile_list` / `_confirm` / `_correct` / `_delete` / `_mute` / `_adapt_apply` / `_adapt_revert` | 沿用 V1.2 |
| `ai_provider_list` / `_upsert` / `_test` | Key 只进 DPAPI；`default_model` 自由文本 |
| `ai_prepare` / `ai_execute` / `ai_cancel` | 沿用；`ai_prepare` 返回 `previewText` 必展示 |

### 3.8 备份 / 恢复（**R5 拆成两条独立通道**）

| 命令 | 入参 | 返回 | 说明 |
|---|---|---|---|
| `backup_local_run` | `{note?}` | `{backupId, path, verified}` | **本机自动备份**：机器密钥，无口令 |
| `backup_local_list` | `{limit?}` | `BackupDto[]` | |
| `backup_export_external` | `{outDir, passphrase, includeMedia}` | `{backupId, path, sha256, sizeBytes}` | **外部迁移备份**：独立口令，Argon2id+AES-256-GCM |
| `backup_verify` | `{backupPath, passphrase?}` | `{ok, schemaVersion, fileCount, missing[]}` | 只读校验，不改任何数据 |
| `backup_restore_plan` | `{backupPath, passphrase?}` | `{compatible, currentSchema, backupSchema, needPreBackup, warnings[]}` | **恢复前必跑** |
| `backup_restore_run` | `{backupPath, passphrase, planToken}` | `{restored, preRestoreBackupPath}` | staging → 校验 → 备份现库 → 原子切换 |
| `backup_policy_get` / `_set` | `{autoEnabled, intervalHours, keepCount, externalTarget?, remindDays}` | `BackupPolicyDto` | |
| `backup_health` | – | `{lastLocalAt, lastExternalAt, sameDiskWarning, staleDays}` | 红条数据源 |

规则：
- `backup_export_external` 之后**必须**提示"该口令无法找回"；
- `restore_run` 前若 `needPreBackup=true`，先 `backup_local_run`，路径回传；
- 恢复期间 UI 锁定，禁止并发写；进程被杀后下次启动检测到 staging 残留 → 回滚提示；
- 跨设备恢复后 `ai_providers.key_ref` 全部为空，UI 提示逐个重输。

### 3.9 扩展包 / 归档 / 导出

| 命令 | 说明 |
|---|---|
| `pack_install` / `_disable` / `_uninstall` / `_list` | V1 只接受 `resource` / `declarative`，`feature` 包拒装 |
| `export_all` | NDJSON + CSV + 原始附件 + `schema.json`，**开放格式** |
| `integrity_check` | `foreign_key_check` + `v_scope_orphans` + 关键表行数 |
| `undo_last` / `undo_op` | 沿用 |

### 3.10 教材 / 章节树（P1 后端落地，2026-11-26）

不新增表、不改迁移：沿用 001 的 `textbooks` / `chapters` 与 003 的 `textbooks.is_archived`。
课时 = 章节树的**叶子节点**（`isPeriod=true`），可挂教案、可排课；非叶子节点是单元/章。

| 命令 | 入参 | 返回 | 规则 |
|---|---|---|---|
| `textbook_list` | `{subjectId?, includeArchived?}` | `TextbookDto[]` | 默认不含已停用；带 `chapterCount` / `lessonCount` |
| `textbook_upsert` | `{id?, subjectId, name, edition?, grade?}` | `TextbookDto` | `id` 为空即新建；同学科同名同版本 → `E_CONFLICT` |
| `textbook_archive` | `{id, archived}` | `TextbookDto` | 停用 ≠ 删除：默认列表不显示、其章节不可增删改，教案引用保持不变 |
| `chapter_tree` | `{textbookId?, subjectId?, includeArchived?}` | `ChapterNodeDto[]` | 返回根节点数组，子节点在 `children`；不带 `textbookId` 时返回所有教材的根节点 |
| `chapter_upsert` | `{id?, textbookId?, parentId?, title, seq?, makeRoot?}` | `ChapterNodeDto` | 新建必须带 `textbookId`；同级同名 → `E_CONFLICT`；不能移到自己或自己的子孙下、不能跨教材（`E_VALIDATION`） |
| `chapter_delete` | `{id}` | `{deleted}` | 只删"无子节点且未关联教案"的节点，否则 `E_CONFLICT` |

返回字段一律 camelCase：`TextbookDto{id, subjectId, subjectName, name, edition, grade, isArchived, chapterCount, lessonCount, createdAt, updatedAt}`；
`ChapterNodeDto{id, textbookId, parentId, seq, title, isPeriod, lessonCount, children[]}`。
覆盖测试：`src-tauri/tests/t13-textbook.rs`。

### 3.11 原生文件选择（2026-11-27）

附件页“导入附件”除手填路径外，可直接选择文件。走受控命令，不经 Tauri 插件权限。

| 命令 | 入参 | 返回 | 规则 |
|---|---|---|---|
| `dialog_pick_file` | `{title?}` | `{path: string \| null}` | 弹系统“打开文件”对话框；只返回选中的绝对路径，不读写文件；用户取消返回 `path: null`；对话框在独立线程运行，不阻塞界面 |

前端拿到路径后仍调 `attachment_import`。命令总数 85 → 86。

### 3.12 第二阶段补齐（2026-11-27，不新增迁移）

口径：课表里每一行是“某个真实日期的一节课”。固定课程 = `is_recurring = 1` 且同星期同节次的一批实例；没有单独的系列表。周次从学期开始日期所在的那一周算第 1 周。

| 命令 | 入参 | 返回 | 规则 |
|---|---|---|---|
| `schedule_series_create` | `{semesterId, weekday(1–7), slot, periods?, weekParity?: all\|odd\|even, fromDate?, toDate?, classId?, subjectId?, lessonId?, startTime?, endTime?, room?, notes?}` | `{affected, skipped, skippedDates[]}` | 按学期逐周展开；`periods` 为连堂节数（1–3）；某天该节次已被占用则跳过并写入 `skippedDates`；全部被占返回 `E_CONFLICT`；日期须落在学期内 |
| `schedule_series_update` | `{semesterId, weekday, slot, classId?, subjectId?, fromDate?, newWeekday?, newSlot?, classIdNew?, subjectIdNew?, lessonIdNew?, clearLesson?, startTime?, endTime?, room?, notes?}` | `{affected, skipped, skippedDates[]}` | 命中同学期同星期同节次、未上课未停课的实例；`fromDate` 不传 = 从今天起；换到的时段被占的那天跳过；一条都没命中返回 `E_NOT_FOUND` |
| `schedule_delete` | `{id}` | `{deleted}` | 软删除；已上完或已有课前/课中/课后记录的课返回 `E_CONFLICT` |
| `schedule_adjustment_list` | `{fromDate?, toDate?, limit?}` | `ScheduleAdjustmentHistoryDto[]` | 调课、换教室、代课、停课、补课的登记记录，含被调整课程当前日期/节次/班级/学科名 |
| `workflow_lesson_history` | `{lessonId, limit?}` | `WorkflowHistoryDto[]` | 同一份教案的历次实际授课记录（工作流快照，与教案版本分开） |
| `textbook_delete` | `{id}` | `{deleted}` | 下面还有章节、或被未删除教案引用时返回 `E_CONFLICT` |
| `lesson_delete` | `{id}` | `{deleted}` | 软删除（`status = archived`）；被未上、未停课的课节引用时返回 `E_CONFLICT`；历史授课记录保留 |
| `ai_provider_delete` | `{providerId}` | `null` | 先删本机保存的密钥再删配置行；历史调用记录保留 |
| `attachment_list` | 无 | `AttachmentListDto[]` | 附件库全量：`{id, sha256, fileName, mime?, sizeBytes, createdAt, links[{linkId, linkType, targetId, targetLabel?}]}`；`links` 直接来自 `attachment_links`，与解挂命令共用同一张表 |
| `dialog_pick_save` | `{title?, fileName?}` | `{path: string \| null}` | 系统“另存为”对话框，只返回目标路径；取消返回 `path: null` |

其他同步改动：`AdminTaskDto` / `AdminTaskUpsertRequest` 增加 `sourceRef`（待办关联的课节 ID，须存在）；`save_lesson_version` 带标题时同步 `lessons.title`；`delete_chapter` 的教案占用检查只看未删除的教案。

覆盖测试：`src-tauri/tests/t14-phase2.rs`。命令总数 86 → 95。

---

## 4. `.zscase` 分享包契约（R3）

ZIP 容器，扩展名 `.zscase`（可选口令加密时内部结构不变，仅整体加密）。

```
manifest.json                 # 见 docs/zscase-manifest.example.json
lesson/lesson.json            # 结构化教案（lesson_versions.content_json 快照）
lesson/reflection.md          # 教学反思
lesson/observations/*.md      # 评课（可选，导出时勾选）
media/<n>_<原名>              # 课件/图片/视频；文件名为脱敏后名称
checksums.json                # 每个文件的 sha256 + size
ATTRIBUTION.md                # 署名与授权声明（人类可读）
```

强制规则：
1. **不得包含**：学生姓名、学号、家长电话、学生正面照片、教师私人工作记录、任何 AI Key、任何其他案例数据；
2. 学生称谓一律替换为"学生A/B/C"，班级名替换为"某班"（保留年级与学科）；
3. `manifest.json` 必须含 `format_version`、`package_uid`、`author`、`license`、`files[].sha256`；
4. `use_rights` 三态：`view_only` / `allow_adapt` / `allow_reshare`；`allow_reshare=true` 时导入方再导出必须保留 `upstream` 链；
5. 导入方修改不影响原作者：导入即复制，副本 `owner` 是导入者，`case_lineage` 保留来源；
6. 导入时逐文件校验 sha256，任一不符 → 整体拒绝（`E_PACK_FORMAT`），不做"跳过损坏文件"。

---

## 5. 契约测试（阶段 1 必须建立，新增 4 条）

沿用 V1.2 的 5 条（命令映射、错误码、事务、权限、AI 断网），新增：

6. **空间越权测试**：A 班教师读 B 班学生 → `E_SCOPE_DENIED`；即使手工插入 `share_grants` 也不得读出（空间优先）。
7. **归档只读测试**：归档后改标题 → `E_ARCHIVED_READONLY`；恢复后改标题成功。
8. **分享包净化测试**：导出包解压后 `grep` 学生姓名 → 0 命中；`checksums.json` 与实际文件一致。
9. **恢复失败不破坏**：故意截断备份文件 → `E_PASSPHRASE` 或 `E_PACK_FORMAT`，原库校验和不变。

---

## 6. 前端类型（新增/变更）

```ts
export type Scope = { type: 'personal' | 'class' | 'school'; id: string };

export type StudentImportRow = {
  rowNumber: number; studentNo?: string; name: string;
  gender: 'male' | 'female' | 'unknown'; birthYear?: number;
  guardianName?: string; guardianPhone?: string; guardianRelation?: string; note?: string;
};
export type StudentImportPreviewDto = {
  parsed: StudentImportRow[];
  duplicates: { rowNumber: number; studentNo: string; name: string; existingStudentId?: string;
    disposition: 'update' | 'skipped'; reason: string }[];
  invalid: { rowNumber: number; studentNo?: string; name?: string; reason: string }[];
};
export type StudentDto = {
  id: string; studentNo?: string; name: string; gender: 'male' | 'female' | 'unknown';
  birthYear?: number; guardianName?: string; guardianPhone?: string; guardianRelation?: string;
  enrolledStatus: 'active' | 'transferred' | 'graduated' | 'suspended'; note?: string;
  rowVersion: number; currentClassId?: string; currentClassName?: string; currentSemesterId?: string;
  updatedAt: string; history: StudentClassHistoryDto[];
};
export type StudentClassHistoryDto = {
  id: string; classId: string; className: string; semesterId: string; semesterName: string;
  enrolledOn: string; leftOn?: string;
  reason: 'enroll' | 'upgrade' | 'transfer_in' | 'transfer_out' | 'graduate' | 'repeat'; note?: string;
};

export type ClassDto = {
  id: string; name: string; grade: string; academicYearId: string;
  status: 'active' | 'graduated' | 'archived';
  studentCount: number;
  headTeacherName?: string;      // R2: 来自 class_management_roles，不再来自任教表
  subjectTeachers: { subjectId: string; subjectName: string; teacherName: string }[]; // R2
  updatedAt: string;
};

export type TeachingAssignmentDto = {
  id: string; teacherId: string; classId: string; subjectId: string;
  semesterId: string; assignmentKind: 'regular' | 'temporary' | 'long_term_substitute';
  startDate: string; endDate?: string; status: 'planned' | 'active' | 'ended';
  replacedAssignmentId?: string; note?: string;
  voidedAt?: string; voidReason?: string; // V1.2.2 历史保护读取字段
};

export type ClassRoleDto = {
  id: string; teacherId: string; classId: string; semesterId: string;
  role: 'homeroom' | 'assistant_homeroom' | 'grade_coordinator';
  isActing: boolean; startDate: string; endDate?: string; status: 'planned' | 'active' | 'ended';
  replacedRoleId?: string; note?: string;
  voidedAt?: string; voidReason?: string; // V1.2.2 历史保护读取字段
};

export type CaseExportPreview = {
  includedFiles: { path: string; bytes: number; kind: string }[];
  excluded: { what: string; reason: string }[];   // 例：{ what: '学生正面照片 3 张', reason: '含学生肖像' }
  warnings: string[];
};
```
