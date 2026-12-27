-- =====================================================================
-- 知师 ZHISHI · V1.2.2 数据库 schema（P0 实建部分）
-- 版本：1.2.2    日期：2026-11-25
-- ---------------------------------------------------------------------
-- 本文件是**派生副本**，权威源为同目录下的迁移脚本：
--     db/v1.2.1/001_init_p0.sql
-- 运行期一律执行迁移脚本，不执行本文件。二者内容必须完全一致，
-- 由 tools/check_consistency.py 的 C14 项按 SHA-256 比对，防漂移。
-- 权威源 SHA-256：e108c477518ffc1b2f5265bdf8392d357b05f0b8e9977e069a73b4425fe16cbe
-- ---------------------------------------------------------------------
-- 范围：52 表 / 9 视图 / 23 触发器 / 56 显式索引（P0 第一版真正写入的表）
-- P1 12 张表只存在于 preview_p1_p2.sql（禁止执行）
-- 关键设计：
--   * 不存 teachers.school_id —— 任职走 teacher_employments 历史表
--   * 不存 students.class_id —— 归属走 student_class_history 历史表
--   * 作品作者用 author_teacher_id（≠ 归属空间 scope_type/scope_id）
--   * 任教/管理关系禁止物理删除；结束填 end_date，纠错用 voided_at + 原因
--   * 归档 = 单库 archived_at + 只读触发器（不拆归档库）
-- =====================================================================

-- =============================================================
-- 知师 ZHISHI · P0 初始化迁移 V001（V1.2.2 定稿，未发布）
-- 目标：SQLite 3.40+ / SQLCipher 4.x，全部 STRICT 表
-- 定位：V1.2.2 定稿版。**首次正式发布后**本文件冻结，改表一律新增 002_xxx.sql
-- 约定：
--   id         TEXT   UUIDv7（时间有序）
--   时间戳     TEXT   ISO-8601 UTC  '2026-11-25T08:00:00Z'
--   本地日期   TEXT   'YYYY-MM-DD'
--   布尔       INTEGER 0/1（STRICT 表不支持 BOOLEAN）
--   软删除     deleted_at IS NULL 表示存活
--   归属空间   scope_type + scope_id（与 author_teacher_id / created_by 三者分离）
--   历史关系   关系表禁止物理删除；结束靠 end_date，纠错靠 voided_at + 原因
-- =============================================================

PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;

-- ---------- 0. 系统元信息 ----------
CREATE TABLE app_meta (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
-- 预置键：schema_version / core_api_version / install_id / self_teacher_id
--         student_hash_salt / last_integrity_check / last_auto_backup_at

CREATE TABLE schema_migrations (
  version    INTEGER PRIMARY KEY,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at TEXT NOT NULL
) STRICT;

-- ---------- 1. 组织 / 教师 / 学科 ----------
CREATE TABLE schools (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  region     TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

-- 教师。注意：**不存 school_id**——任职是历史关系，见 teacher_employments
CREATE TABLE teachers (
  id                 TEXT PRIMARY KEY,
  name               TEXT NOT NULL,
  staff_no           TEXT,
  title              TEXT,
  primary_subject_id TEXT REFERENCES subjects(id) ON DELETE SET NULL,
  status             TEXT NOT NULL DEFAULT 'active'
                     CHECK (status IN ('active','left','retired')),
  note               TEXT,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL,
  deleted_at         TEXT
) STRICT;
CREATE UNIQUE INDEX uq_teachers_staff_no
  ON teachers(staff_no) WHERE staff_no IS NOT NULL AND deleted_at IS NULL;

-- 任职历史：换校、借调、离职都只追加行，不改旧行
CREATE TABLE teacher_employments (
  id              TEXT PRIMARY KEY,
  teacher_id      TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  school_id       TEXT NOT NULL REFERENCES schools(id) ON DELETE RESTRICT,
  start_date      TEXT NOT NULL,
  end_date        TEXT,                    -- NULL = 至今
  employment_type TEXT NOT NULL DEFAULT 'full_time'
                  CHECK (employment_type IN ('full_time','part_time','substitute','intern','other')),
  status          TEXT NOT NULL DEFAULT 'active'
                  CHECK (status IN ('active','ended')),
  note            TEXT,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL,
  CHECK (end_date IS NULL OR end_date >= start_date)
) STRICT;
CREATE INDEX idx_te_teacher ON teacher_employments(teacher_id, start_date DESC);
CREATE INDEX idx_te_school  ON teacher_employments(school_id, start_date DESC);

CREATE TABLE subjects (
  id         TEXT PRIMARY KEY,
  code       TEXT NOT NULL UNIQUE,          -- CHEM / PHYS / MATH
  name       TEXT NOT NULL,
  stage      TEXT NOT NULL CHECK (stage IN ('primary','junior','senior','any')),
  created_at TEXT NOT NULL
) STRICT;

CREATE TABLE academic_years (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL UNIQUE,          -- 2026-2027
  start_date TEXT NOT NULL,
  end_date   TEXT NOT NULL,
  is_current INTEGER NOT NULL DEFAULT 0 CHECK (is_current IN (0,1)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CHECK (end_date > start_date)
) STRICT;
CREATE UNIQUE INDEX uq_year_current ON academic_years(is_current) WHERE is_current = 1;

CREATE TABLE semesters (
  id               TEXT PRIMARY KEY,
  academic_year_id TEXT NOT NULL REFERENCES academic_years(id) ON DELETE RESTRICT,
  name             TEXT NOT NULL,
  seq              INTEGER NOT NULL CHECK (seq > 0),
  start_date       TEXT NOT NULL,
  end_date         TEXT NOT NULL,
  is_current       INTEGER NOT NULL DEFAULT 0 CHECK (is_current IN (0,1)),
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  UNIQUE (academic_year_id, seq),
  CHECK (end_date > start_date)
) STRICT;
CREATE UNIQUE INDEX uq_semester_current ON semesters(is_current) WHERE is_current = 1;

-- ---------- 2. 班级 / 学生 / 历史关系 ----------
CREATE TABLE classes (
  id               TEXT PRIMARY KEY,
  academic_year_id TEXT NOT NULL REFERENCES academic_years(id) ON DELETE RESTRICT,
  name             TEXT NOT NULL,
  grade            TEXT NOT NULL,
  class_no         INTEGER,
  status           TEXT NOT NULL DEFAULT 'active'
                   CHECK (status IN ('active','graduated','archived')),
  note             TEXT,
  row_version      INTEGER NOT NULL DEFAULT 1,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT
) STRICT;
CREATE UNIQUE INDEX uq_classes_year_name
  ON classes(academic_year_id, name) WHERE deleted_at IS NULL;
CREATE INDEX idx_classes_status ON classes(status, academic_year_id);

-- 学生。采集范围严格最小化：**不存身份证号、住址、精确生日、民族、照片**
-- 学生不挂 class_id，也不挂归属空间：归属由 student_class_history 派生
CREATE TABLE students (
  id                TEXT PRIMARY KEY,
  student_no        TEXT,
  name              TEXT NOT NULL,
  gender            TEXT NOT NULL DEFAULT 'unknown'
                    CHECK (gender IN ('male','female','unknown')),
  birth_year        INTEGER CHECK (birth_year IS NULL OR (birth_year BETWEEN 1990 AND 2035)),
  guardian_name     TEXT,
  guardian_phone    TEXT,
  guardian_relation TEXT,
  enrolled_status   TEXT NOT NULL DEFAULT 'active'
                    CHECK (enrolled_status IN ('active','transferred','graduated','suspended')),
  note              TEXT,
  row_version       INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  deleted_at        TEXT
) STRICT;
CREATE UNIQUE INDEX uq_students_no
  ON students(student_no) WHERE student_no IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX idx_students_name ON students(name);

-- 班级历史：升年级 / 转班 / 毕业只追加，绝不覆盖
CREATE TABLE student_class_history (
  id          TEXT PRIMARY KEY,
  student_id  TEXT NOT NULL REFERENCES students(id) ON DELETE RESTRICT,
  class_id    TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  semester_id TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  enrolled_on TEXT NOT NULL,
  left_on     TEXT,
  reason      TEXT NOT NULL DEFAULT 'enroll'
              CHECK (reason IN ('enroll','upgrade','transfer_in','transfer_out','graduate','repeat')),
  note        TEXT,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  CHECK (left_on IS NULL OR left_on >= enrolled_on)
) STRICT;
CREATE UNIQUE INDEX uq_sch_open
  ON student_class_history(student_id) WHERE left_on IS NULL;   -- 同一学生同时只能有一个在读班
CREATE INDEX idx_sch_student ON student_class_history(student_id, enrolled_on DESC);
CREATE INDEX idx_sch_class   ON student_class_history(class_id, semester_id);

-- ---------- 3. 任教关系 / 班级管理关系（拆开，不混一张表） ----------
-- A. 任教：谁在哪个班教哪一科
CREATE TABLE teaching_assignments (
  id                     TEXT PRIMARY KEY,
  teacher_id             TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  class_id               TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  subject_id             TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  semester_id            TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  assignment_kind        TEXT NOT NULL DEFAULT 'regular'
                         CHECK (assignment_kind IN ('regular','temporary','long_term_substitute')),
  start_date             TEXT NOT NULL,
  end_date               TEXT,
  status                 TEXT NOT NULL DEFAULT 'active'
                         CHECK (status IN ('planned','active','ended')),
  replaced_assignment_id TEXT REFERENCES teaching_assignments(id) ON DELETE SET NULL,
  note                   TEXT,
  created_at             TEXT NOT NULL,
  updated_at             TEXT NOT NULL,
  voided_at              TEXT,
  void_reason            TEXT,
  CHECK (end_date IS NULL OR end_date >= start_date),
  CHECK (voided_at IS NULL OR (void_reason IS NOT NULL AND length(trim(void_reason)) >= 4))
) STRICT;
CREATE INDEX idx_tas_teacher ON teaching_assignments(teacher_id, semester_id);
CREATE INDEX idx_tas_class   ON teaching_assignments(class_id, semester_id, subject_id);
CREATE UNIQUE INDEX uq_tas_active
  ON teaching_assignments(teacher_id, class_id, subject_id, semester_id)
  WHERE status <> 'ended' AND voided_at IS NULL;

-- B. 班级管理：班主任 / 副班主任 / 年级组长（与学科无关）
CREATE TABLE class_management_roles (
  id                TEXT PRIMARY KEY,
  teacher_id        TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  class_id          TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  semester_id       TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  role              TEXT NOT NULL
                    CHECK (role IN ('homeroom','assistant_homeroom','grade_coordinator')),
  is_acting         INTEGER NOT NULL DEFAULT 0 CHECK (is_acting IN (0,1)),  -- 临时代理
  start_date        TEXT NOT NULL,
  end_date          TEXT,
  status            TEXT NOT NULL DEFAULT 'active'
                    CHECK (status IN ('planned','active','ended')),
  replaced_role_id  TEXT REFERENCES class_management_roles(id) ON DELETE SET NULL,
  note              TEXT,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  voided_at         TEXT,
  void_reason       TEXT,
  CHECK (end_date IS NULL OR end_date >= start_date),
  CHECK (voided_at IS NULL OR (void_reason IS NOT NULL AND length(trim(void_reason)) >= 4))
) STRICT;
CREATE INDEX idx_cmr_class   ON class_management_roles(class_id, semester_id, role);
CREATE INDEX idx_cmr_teacher ON class_management_roles(teacher_id, semester_id);
-- 同一班同学期同角色只允许一个在任班主任（副班主任可多个）
CREATE UNIQUE INDEX uq_cmr_homeroom
  ON class_management_roles(class_id, semester_id)
  WHERE role = 'homeroom' AND status <> 'ended' AND voided_at IS NULL;

-- ---------- 4. 教材 / 章节 / 教案（版本化） ----------
CREATE TABLE textbooks (
  id         TEXT PRIMARY KEY,
  subject_id TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  name       TEXT NOT NULL,
  edition    TEXT,
  grade      TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_textbooks_subject ON textbooks(subject_id, grade);

CREATE TABLE chapters (
  id          TEXT PRIMARY KEY,
  textbook_id TEXT NOT NULL REFERENCES textbooks(id) ON DELETE CASCADE,
  parent_id   TEXT REFERENCES chapters(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  title       TEXT NOT NULL,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX idx_chapters_book ON chapters(textbook_id, seq);

CREATE TABLE lesson_templates (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  subject_id     TEXT REFERENCES subjects(id) ON DELETE SET NULL,
  structure_json TEXT NOT NULL,
  is_builtin     INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0,1)),
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
) STRICT;

-- 教案：个人空间资产，所有者不可变
CREATE TABLE lessons (
  id                    TEXT PRIMARY KEY,
  author_teacher_id      TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  scope_type            TEXT NOT NULL DEFAULT 'personal'
                        CHECK (scope_type IN ('personal','class','school')),
  scope_id              TEXT NOT NULL,
  created_by            TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title                 TEXT NOT NULL,
  subject_id            TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  grade                 TEXT,
  textbook_id           TEXT REFERENCES textbooks(id) ON DELETE SET NULL,
  chapter_id            TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  semester_id           TEXT REFERENCES semesters(id) ON DELETE SET NULL,
  teaching_assignment_id TEXT REFERENCES teaching_assignments(id) ON DELETE SET NULL,
  template_id           TEXT REFERENCES lesson_templates(id) ON DELETE SET NULL,
  current_version_id    TEXT,
  lesson_date           TEXT,
  status                TEXT NOT NULL DEFAULT 'draft'
                        CHECK (status IN ('draft','ready','taught','archived')),
  visibility            TEXT NOT NULL DEFAULT 'private'
                        CHECK (visibility IN ('private','group','school')),
  row_version           INTEGER NOT NULL DEFAULT 1,
  created_at            TEXT NOT NULL,
  updated_at            TEXT NOT NULL,
  deleted_at            TEXT
) STRICT;
CREATE INDEX idx_lessons_author   ON lessons(author_teacher_id, lesson_date DESC) WHERE deleted_at IS NULL;
CREATE INDEX idx_lessons_subject ON lessons(subject_id, grade);
CREATE INDEX idx_lessons_scope   ON lessons(scope_type, scope_id);
CREATE INDEX idx_lessons_semester ON lessons(semester_id);

CREATE TABLE lesson_versions (
  id                TEXT PRIMARY KEY,
  lesson_id         TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
  version_no        INTEGER NOT NULL,
  source            TEXT NOT NULL CHECK (source IN ('manual','ai_draft','ai_edited','import')),
  parent_version_id TEXT REFERENCES lesson_versions(id) ON DELETE SET NULL,
  title             TEXT,
  content_json      TEXT NOT NULL,
  ai_request_id     TEXT,
  note              TEXT,
  created_at        TEXT NOT NULL,
  UNIQUE (lesson_id, version_no)
) STRICT;
CREATE INDEX idx_lv_lesson ON lesson_versions(lesson_id, version_no DESC);

-- 教学资源：个人空间；附件走 attachments 内容寻址
CREATE TABLE teaching_materials (
  id               TEXT PRIMARY KEY,
  author_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  scope_type       TEXT NOT NULL DEFAULT 'personal'
                   CHECK (scope_type IN ('personal','class','school')),
  scope_id         TEXT NOT NULL,
  created_by       TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title            TEXT NOT NULL,
  kind             TEXT NOT NULL
                   CHECK (kind IN ('doc','slide','video','image','link','experiment','other')),
  attachment_id    TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  url              TEXT,
  subject_id       TEXT REFERENCES subjects(id) ON DELETE SET NULL,
  grade            TEXT,
  tags             TEXT,
  note             TEXT,
  row_version      INTEGER NOT NULL DEFAULT 1,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT
) STRICT;
CREATE INDEX idx_materials_author ON teaching_materials(author_teacher_id, created_at DESC);
CREATE INDEX idx_materials_scope ON teaching_materials(scope_type, scope_id);

-- ---------- 5. 行政事务（通用模型，新增事项不改表） ----------
CREATE TABLE admin_task_types (
  id                      TEXT PRIMARY KEY,
  name                    TEXT NOT NULL,
  icon                    TEXT,
  field_schema_json       TEXT NOT NULL DEFAULT '[]',
  checklist_template_json TEXT NOT NULL DEFAULT '[]',
  workflow_json           TEXT,
  default_due_offset_days INTEGER,
  is_builtin              INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0,1)),
  created_at              TEXT NOT NULL,
  updated_at              TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX uq_att_name ON admin_task_types(name);

CREATE TABLE admin_tasks (
  id                  TEXT PRIMARY KEY,
  type_id             TEXT NOT NULL REFERENCES admin_task_types(id) ON DELETE RESTRICT,
  scope_type          TEXT NOT NULL DEFAULT 'personal'
                      CHECK (scope_type IN ('personal','class','school')),
  scope_id            TEXT NOT NULL,
  created_by          TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title               TEXT NOT NULL,
  description         TEXT,
  due_at              TEXT,
  remind_at           TEXT,
  status              TEXT NOT NULL DEFAULT 'todo'
                      CHECK (status IN ('todo','doing','blocked','done','cancelled')),
  priority            INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  assignee_teacher_id TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  related_class_id    TEXT REFERENCES classes(id) ON DELETE SET NULL,
  related_student_id  TEXT REFERENCES students(id) ON DELETE SET NULL,
  source              TEXT NOT NULL DEFAULT 'manual'
                      CHECK (source IN ('manual','template','import','system')),
  archived_at         TEXT,
  archive_batch_id    TEXT,
  row_version         INTEGER NOT NULL DEFAULT 1,
  created_at          TEXT NOT NULL,
  updated_at          TEXT NOT NULL,
  deleted_at          TEXT
) STRICT;
CREATE INDEX idx_at_status ON admin_tasks(status, due_at) WHERE archived_at IS NULL;
CREATE INDEX idx_at_type   ON admin_tasks(type_id);
CREATE INDEX idx_at_scope  ON admin_tasks(scope_type, scope_id);
CREATE INDEX idx_at_archive ON admin_tasks(archived_at) WHERE archived_at IS NOT NULL;

CREATE TABLE admin_task_field_values (
  task_id    TEXT NOT NULL REFERENCES admin_tasks(id) ON DELETE CASCADE,
  field_key  TEXT NOT NULL,
  value_json TEXT,
  PRIMARY KEY (task_id, field_key)
) STRICT;

CREATE TABLE admin_task_materials (
  id            TEXT PRIMARY KEY,
  task_id       TEXT NOT NULL REFERENCES admin_tasks(id) ON DELETE CASCADE,
  name          TEXT NOT NULL,
  required      INTEGER NOT NULL DEFAULT 1 CHECK (required IN (0,1)),
  attachment_id TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  status        TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending','submitted','accepted','waived')),
  note          TEXT,
  seq           INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL
) STRICT;
CREATE INDEX idx_atm_task ON admin_task_materials(task_id, seq);

CREATE TABLE admin_task_events (
  id           TEXT PRIMARY KEY,
  task_id      TEXT NOT NULL REFERENCES admin_tasks(id) ON DELETE CASCADE,
  kind         TEXT NOT NULL
               CHECK (kind IN ('created','status_changed','field_changed','material_added',
                               'material_status','archived','restored','edited')),
  payload_json TEXT,
  at           TEXT NOT NULL
) STRICT;
CREATE INDEX idx_ate_task ON admin_task_events(task_id, at);

CREATE TABLE admin_task_templates (
  id                 TEXT PRIMARY KEY,
  type_id            TEXT NOT NULL REFERENCES admin_task_types(id) ON DELETE CASCADE,
  name               TEXT NOT NULL,
  attachment_id      TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  field_mapping_json TEXT,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
) STRICT;

-- 归档批次：单库归档，不拆库、不搬表
CREATE TABLE archive_batches (
  id               TEXT PRIMARY KEY,
  kind             TEXT NOT NULL CHECK (kind IN ('admin_task','open_lesson','manual')),
  academic_year_id TEXT REFERENCES academic_years(id) ON DELETE SET NULL,
  note             TEXT,
  item_count       INTEGER NOT NULL DEFAULT 0,
  created_at       TEXT NOT NULL,
  restored_at      TEXT,
  restored_by      TEXT REFERENCES teachers(id) ON DELETE SET NULL
) STRICT;

-- ---------- 6. 公开课（含离线分享） ----------
CREATE TABLE open_lessons (
  id               TEXT PRIMARY KEY,
  author_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  scope_type       TEXT NOT NULL DEFAULT 'personal'
                   CHECK (scope_type IN ('personal','class','school')),
  scope_id         TEXT NOT NULL,
  created_by       TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title            TEXT NOT NULL,
  subject_id       TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  grade            TEXT,
  textbook_id      TEXT REFERENCES textbooks(id) ON DELETE SET NULL,
  class_id         TEXT REFERENCES classes(id) ON DELETE SET NULL,
  lesson_id        TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  lesson_date      TEXT,
  location         TEXT,
  lesson_type      TEXT NOT NULL DEFAULT 'school'
                   CHECK (lesson_type IN ('school','district','city','demo','contest','other')),
  status           TEXT NOT NULL DEFAULT 'draft'
                   CHECK (status IN ('draft','preparing','taught','reviewed','archived')),
  relation         TEXT NOT NULL DEFAULT 'original'
                   CHECK (relation IN ('original','adapted','reused')),
  visibility       TEXT NOT NULL DEFAULT 'private'
                   CHECK (visibility IN ('private','group','school')),
  summary          TEXT,
  archived_at      TEXT,
  archive_batch_id TEXT,
  row_version      INTEGER NOT NULL DEFAULT 1,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT
) STRICT;
CREATE INDEX idx_ol_author ON open_lessons(author_teacher_id, lesson_date DESC) WHERE deleted_at IS NULL;
CREATE INDEX idx_ol_status ON open_lessons(status);

CREATE TABLE open_lesson_materials (
  id                TEXT PRIMARY KEY,
  open_lesson_id    TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL
                    CHECK (kind IN ('plan','slide','handout','experiment','video','photo','other')),
  attachment_id     TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  lesson_version_id TEXT REFERENCES lesson_versions(id) ON DELETE SET NULL,
  title             TEXT,
  seq               INTEGER NOT NULL DEFAULT 0,
  created_at        TEXT NOT NULL
) STRICT;
CREATE INDEX idx_olm_case ON open_lesson_materials(open_lesson_id, seq);

CREATE TABLE open_lesson_observations (
  id             TEXT PRIMARY KEY,
  open_lesson_id TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  observer_name  TEXT NOT NULL,
  observer_org   TEXT,
  score_json     TEXT,
  comments       TEXT NOT NULL,
  observed_at    TEXT,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
) STRICT;
CREATE INDEX idx_olo_case ON open_lesson_observations(open_lesson_id);

CREATE TABLE open_lesson_reflections (
  id             TEXT PRIMARY KEY,
  open_lesson_id TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  stage          TEXT NOT NULL CHECK (stage IN ('pre','post')),
  content        TEXT NOT NULL,
  version_no     INTEGER NOT NULL DEFAULT 1,
  created_at     TEXT NOT NULL,
  UNIQUE (open_lesson_id, stage, version_no)
) STRICT;

-- 离线分享：导出记录（导出后无法追回，只留痕）
CREATE TABLE case_exports (
  id               TEXT PRIMARY KEY,
  open_lesson_id   TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  format_version   INTEGER NOT NULL,
  file_name        TEXT NOT NULL,
  file_sha256      TEXT NOT NULL,
  encrypted        INTEGER NOT NULL DEFAULT 0 CHECK (encrypted IN (0,1)),
  includes_media   INTEGER NOT NULL DEFAULT 0 CHECK (includes_media IN (0,1)),
  includes_observer INTEGER NOT NULL DEFAULT 0 CHECK (includes_observer IN (0,1)),
  manifest_json    TEXT NOT NULL,
  created_at       TEXT NOT NULL,
  note             TEXT
) STRICT;
CREATE INDEX idx_ce_case ON case_exports(open_lesson_id, created_at DESC);

-- 课例来源血缘：内部复制与 .zscase 导入共用一张表
CREATE TABLE case_lineage (
  id                     TEXT PRIMARY KEY,
  case_id                TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  source_kind            TEXT NOT NULL CHECK (source_kind IN ('internal','zscase')),
  source_case_id         TEXT REFERENCES open_lessons(id) ON DELETE SET NULL,
  source_package_uid     TEXT,
  source_package_sha256  TEXT,
  source_title           TEXT,
  source_author_name     TEXT,
  source_author_ref_hash TEXT,
  source_exported_at     TEXT,
  imported_at            TEXT,
  note                   TEXT,
  UNIQUE (case_id)
) STRICT;

-- ---------- 7. 成长引擎 ----------
CREATE TABLE usage_events (
  id                TEXT PRIMARY KEY,
  occurred_at       TEXT NOT NULL,
  local_date        TEXT NOT NULL,
  teacher_id        TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  module            TEXT NOT NULL,
  action            TEXT NOT NULL,
  target_type       TEXT,
  target_id         TEXT,
  session_id        TEXT NOT NULL,
  entry_point       TEXT,
  duration_ms       INTEGER,
  is_special_period INTEGER NOT NULL DEFAULT 0 CHECK (is_special_period IN (0,1)),
  context_json      TEXT
  -- 红线：此表不得写入学生姓名/内容，只记对象 id
) STRICT;
CREATE INDEX idx_ue_time    ON usage_events(occurred_at);
CREATE INDEX idx_ue_module  ON usage_events(module, action, local_date);
CREATE INDEX idx_ue_session ON usage_events(session_id);

CREATE TABLE profile_evidence (
  id                TEXT PRIMARY KEY,
  item_kind         TEXT NOT NULL,
  independence_key  TEXT NOT NULL,
  occurred_on       TEXT NOT NULL,
  weight            REAL NOT NULL DEFAULT 1.0 CHECK (weight > 0),
  is_special_period INTEGER NOT NULL DEFAULT 0 CHECK (is_special_period IN (0,1)),
  context_json      TEXT,
  usage_event_id    TEXT REFERENCES usage_events(id) ON DELETE SET NULL,
  created_at        TEXT NOT NULL,
  UNIQUE (item_kind, independence_key)
) STRICT;
CREATE INDEX idx_pe_kind ON profile_evidence(item_kind, occurred_on);

CREATE TABLE profile_items (
  id                TEXT PRIMARY KEY,
  teacher_id        TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  layer             INTEGER NOT NULL CHECK (layer IN (1,2,3)),
  level             TEXT NOT NULL
                    CHECK (level IN ('teacher_stated','system_observed','system_inferred','teacher_confirmed')),
  kind              TEXT NOT NULL,
  content           TEXT NOT NULL,
  confidence        REAL NOT NULL DEFAULT 0 CHECK (confidence BETWEEN 0 AND 1),
  evidence_ids_json TEXT NOT NULL DEFAULT '[]',
  status            TEXT NOT NULL DEFAULT 'active'
                    CHECK (status IN ('active','questioning','suspended','locked','deleted')),
  first_seen        TEXT NOT NULL,
  last_evidence     TEXT,
  confirmed_at      TEXT,
  corrected_count   INTEGER NOT NULL DEFAULT 0,
  expires_at        TEXT,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL
) STRICT;
CREATE INDEX idx_pi_teacher ON profile_items(teacher_id, layer, status);

CREATE TABLE adaptation_history (
  id             TEXT PRIMARY KEY,
  teacher_id     TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  item_id        TEXT REFERENCES profile_items(id) ON DELETE SET NULL,
  kind           TEXT NOT NULL
                 CHECK (kind IN ('ui_order','shortcut','template_suggest','workflow','entry_priority')),
  payload_json   TEXT NOT NULL,
  applied_at     TEXT NOT NULL,
  reverted_at    TEXT,
  revert_reason  TEXT,
  teacher_locked INTEGER NOT NULL DEFAULT 0 CHECK (teacher_locked IN (0,1))
) STRICT;

CREATE TABLE learning_feedback (
  id         TEXT PRIMARY KEY,
  item_id    TEXT REFERENCES profile_items(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL
             CHECK (kind IN ('confirm','correct','dismiss','reject','silent','revert')),
  note       TEXT,
  created_at TEXT NOT NULL
) STRICT;

CREATE TABLE growth_log (
  id          TEXT PRIMARY KEY,
  teacher_id  TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  at          TEXT NOT NULL,
  kind        TEXT NOT NULL,
  title       TEXT NOT NULL,
  detail_json TEXT
) STRICT;
CREATE INDEX idx_gl_at ON growth_log(teacher_id, at DESC);

CREATE TABLE growth_settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

-- ---------- 8. AI ----------
CREATE TABLE ai_providers (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  kind           TEXT NOT NULL DEFAULT 'openai_compatible'
                 CHECK (kind IN ('openai_compatible','deepseek','ollama')),
  base_url       TEXT NOT NULL,
  default_model  TEXT NOT NULL,          -- 自由文本，不硬编码模型名
  params_json    TEXT,
  key_ref        TEXT,                   -- 'dpapi:ai.<provider_id>' 或 NULL
  is_default     INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1)),
  status         TEXT NOT NULL DEFAULT 'unconfigured'
                 CHECK (status IN ('unconfigured','ok','error','disabled')),
  last_tested_at TEXT,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
) STRICT;

CREATE TABLE data_grants (
  id            TEXT PRIMARY KEY,
  teacher_id    TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  purpose       TEXT NOT NULL,
  level         TEXT NOT NULL CHECK (level IN ('L0','L1','L2')),
  scope_json    TEXT NOT NULL,
  payload_hash  TEXT,
  include_names INTEGER NOT NULL DEFAULT 0 CHECK (include_names IN (0,1)),
  created_at    TEXT NOT NULL,
  expires_at    TEXT NOT NULL,
  used_at       TEXT,
  revoked_at    TEXT
) STRICT;
CREATE INDEX idx_dg_teacher ON data_grants(teacher_id, created_at DESC);

CREATE TABLE ai_requests (
  id          TEXT PRIMARY KEY,
  teacher_id  TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  provider_id TEXT REFERENCES ai_providers(id) ON DELETE SET NULL,
  model       TEXT NOT NULL,
  purpose     TEXT NOT NULL,
  grant_id    TEXT REFERENCES data_grants(id) ON DELETE SET NULL,
  prompt_hash TEXT,
  tokens_in   INTEGER,
  tokens_out  INTEGER,
  status      TEXT NOT NULL CHECK (status IN ('ok','cancelled','error','timeout')),
  error_code  TEXT,
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX idx_ar_teacher ON ai_requests(teacher_id, created_at DESC);

-- ---------- 9. 扩展包（V1 只支持资源包 / 声明式包） ----------
CREATE TABLE packs (
  id                  TEXT PRIMARY KEY,
  name                TEXT NOT NULL,
  version             TEXT NOT NULL,
  kind                TEXT NOT NULL CHECK (kind IN ('resource','declarative')),
  core_compat         TEXT NOT NULL,
  data_schema_version INTEGER NOT NULL DEFAULT 0,
  status              TEXT NOT NULL DEFAULT 'enabled'
                      CHECK (status IN ('enabled','disabled','orphan')),
  manifest_hash       TEXT NOT NULL,
  signature_verified  INTEGER NOT NULL DEFAULT 0 CHECK (signature_verified IN (0,1)),
  installed_at        TEXT NOT NULL,
  updated_at          TEXT NOT NULL
) STRICT;

CREATE TABLE pack_migrations (
  pack_id    TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
  version    INTEGER NOT NULL,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at TEXT NOT NULL,
  PRIMARY KEY (pack_id, version)
) STRICT;

-- ---------- 10. 附件 / 审计 / 撤销 / 备份 / 授权 ----------
CREATE TABLE attachments (
  id         TEXT PRIMARY KEY,
  sha256     TEXT NOT NULL,             -- 内容寻址；唯一性由部分索引保证（软删除后可重传）
  file_name  TEXT NOT NULL,
  mime       TEXT,
  size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
  enc        TEXT NOT NULL DEFAULT 'aes-gcm' CHECK (enc IN ('aes-gcm','none')),
  created_at TEXT NOT NULL,
  deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX uq_att_sha ON attachments(sha256) WHERE deleted_at IS NULL;

CREATE TABLE attachment_links (
  id            TEXT PRIMARY KEY,
  attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
  link_type     TEXT NOT NULL
                CHECK (link_type IN ('lesson','lesson_version','open_lesson','open_lesson_material',
                                     'material','admin_task','admin_material','observation',
                                     'teacher_log','student','case_package','other')),
  link_id       TEXT NOT NULL,
  created_at    TEXT NOT NULL,
  UNIQUE (attachment_id, link_type, link_id)
) STRICT;
CREATE INDEX idx_al_target ON attachment_links(link_type, link_id);

CREATE TABLE audit_log (
  id               TEXT PRIMARY KEY,
  at               TEXT NOT NULL,
  actor_teacher_id TEXT,
  action           TEXT NOT NULL,
  object_type      TEXT,
  object_ref_hash  TEXT,                -- 学生等对象只存哈希，不存明文
  scope_type       TEXT,
  scope_id         TEXT,
  result           TEXT NOT NULL CHECK (result IN ('ok','denied','error')),
  meta_json        TEXT,
  retention_until  TEXT NOT NULL
) STRICT;
CREATE INDEX idx_audit_at ON audit_log(at DESC);

CREATE TABLE undo_snapshots (
  id          TEXT PRIMARY KEY,
  op_id       TEXT NOT NULL,
  entity      TEXT NOT NULL,
  entity_id   TEXT NOT NULL,
  before_json TEXT NOT NULL,
  at          TEXT NOT NULL,
  undone_at   TEXT,
  undone_by   TEXT REFERENCES teachers(id) ON DELETE SET NULL
) STRICT;
CREATE INDEX idx_undo_op ON undo_snapshots(op_id);
CREATE INDEX idx_undo_at ON undo_snapshots(at DESC);

CREATE TABLE backups (
  id                TEXT PRIMARY KEY,
  kind              TEXT NOT NULL
                    CHECK (kind IN ('auto','manual','external','pre_upgrade','pre_restore')),
  target_kind       TEXT NOT NULL CHECK (target_kind IN ('local','removable','network')),
  path              TEXT NOT NULL,
  size_bytes        INTEGER,
  sha256            TEXT,
  schema_version    INTEGER,
  enc               TEXT NOT NULL CHECK (enc IN ('machine_key','passphrase')),
  kdf               TEXT,                -- 'argon2id' / NULL（本机密钥备份）
  kdf_params_json   TEXT,
  wrapped_dek       TEXT,
  includes_media    INTEGER NOT NULL DEFAULT 1 CHECK (includes_media IN (0,1)),
  consistency       TEXT NOT NULL DEFAULT 'best-effort'
                    CHECK (consistency IN ('consistent','best-effort')),
  verified_at       TEXT,
  created_at        TEXT NOT NULL,
  note              TEXT,
  deleted_at        TEXT
) STRICT;
CREATE INDEX idx_backups_kind ON backups(kind, created_at DESC);

CREATE TABLE share_grants (
  id                 TEXT PRIMARY KEY,
  grantor_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  grantee_type       TEXT NOT NULL CHECK (grantee_type IN ('teacher','group','school')),
  grantee_id         TEXT NOT NULL,
  resource_type      TEXT NOT NULL
                     CHECK (resource_type IN ('open_lesson','lesson','material','report','case_package')),
  resource_id        TEXT NOT NULL,
  actions            TEXT NOT NULL,      -- 'read' / 'read,copy'
  created_at         TEXT NOT NULL,
  expires_at         TEXT,
  revoked_at         TEXT,
  note               TEXT
) STRICT;
CREATE INDEX idx_sg_resource ON share_grants(resource_type, resource_id);
CREATE INDEX idx_sg_grantee  ON share_grants(grantee_type, grantee_id);

CREATE TABLE custom_fields (
  id         TEXT PRIMARY KEY,
  entity     TEXT NOT NULL CHECK (entity IN ('student','class','lesson','open_lesson')),
  field_key  TEXT NOT NULL,
  label      TEXT NOT NULL,
  type       TEXT NOT NULL CHECK (type IN ('text','number','date')),
  created_at TEXT NOT NULL,
  UNIQUE (entity, field_key)
) STRICT;

-- ---------- 10.9 受控维护窗口（唯一允许物理清理历史关系的通道） ----------
-- 没有"删关系"这个业务动作。历史关系的物理清理只发生在受控维护流程中：
--   开窗口（写原因、限时） → 执行清理 → 窗口自动过期。
-- 触发器据此放行 DELETE，其余一律拒绝。窗口记录本身进入审计。
CREATE TABLE maintenance_windows (
  id           TEXT PRIMARY KEY,
  target_table TEXT NOT NULL,
  reason       TEXT NOT NULL,
  requested_by TEXT,
  opened_at    TEXT NOT NULL,
  expires_at   TEXT NOT NULL,
  CHECK (length(trim(reason)) >= 8),
  CHECK (datetime(expires_at) > datetime(opened_at))
) STRICT;
CREATE INDEX idx_mw_target ON maintenance_windows(target_table, expires_at);

-- ---------- 11. 触发器：业务不变式 ----------
-- 11.1 updated_at 自动维护（仅当调用方未显式改时间）
CREATE TRIGGER trg_teachers_updated AFTER UPDATE ON teachers
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE teachers SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

CREATE TRIGGER trg_classes_updated AFTER UPDATE ON classes
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE classes SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

CREATE TRIGGER trg_students_updated AFTER UPDATE ON students
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE students SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

CREATE TRIGGER trg_lessons_updated AFTER UPDATE ON lessons
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE lessons SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

CREATE TRIGGER trg_open_lessons_updated AFTER UPDATE ON open_lessons
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE open_lessons SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

CREATE TRIGGER trg_admin_tasks_updated AFTER UPDATE ON admin_tasks
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE admin_tasks SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;

-- 11.2 current_version_id 必须属于同一教案（INSERT 与 UPDATE 都校验）
CREATE TRIGGER trg_lessons_current_version_ins AFTER INSERT ON lessons
FOR EACH ROW WHEN NEW.current_version_id IS NOT NULL
BEGIN
  SELECT CASE WHEN NOT EXISTS (
    SELECT 1 FROM lesson_versions WHERE id = NEW.current_version_id AND lesson_id = NEW.id
  ) THEN RAISE(ABORT, 'current_version_id must belong to the same lesson') END;
END;

CREATE TRIGGER trg_lessons_current_version_upd AFTER UPDATE OF current_version_id ON lessons
FOR EACH ROW WHEN NEW.current_version_id IS NOT NULL
BEGIN
  SELECT CASE WHEN NOT EXISTS (
    SELECT 1 FROM lesson_versions WHERE id = NEW.current_version_id AND lesson_id = NEW.id
  ) THEN RAISE(ABORT, 'current_version_id must belong to the same lesson') END;
END;

-- 11.3 成果作者不可变（著作权归属不被改写；作者 ≠ 数据空间所有者）
CREATE TRIGGER trg_ol_author_immutable BEFORE UPDATE OF author_teacher_id ON open_lessons
FOR EACH ROW WHEN NEW.author_teacher_id <> OLD.author_teacher_id
BEGIN
  SELECT RAISE(ABORT, 'open_lessons.author_teacher_id is immutable');
END;

CREATE TRIGGER trg_lessons_author_immutable BEFORE UPDATE OF author_teacher_id ON lessons
FOR EACH ROW WHEN NEW.author_teacher_id <> OLD.author_teacher_id
BEGIN
  SELECT RAISE(ABORT, 'lessons.author_teacher_id is immutable');
END;

-- 11.4 归属空间一致性：personal → teachers，class → classes，school → schools
CREATE TRIGGER trg_lessons_scope_ins AFTER INSERT ON lessons
FOR EACH ROW
BEGIN
  SELECT CASE
    WHEN NEW.scope_type = 'personal' AND NOT EXISTS (SELECT 1 FROM teachers WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'lessons.scope_id must be a teacher id when scope_type=personal')
    WHEN NEW.scope_type = 'class' AND NOT EXISTS (SELECT 1 FROM classes WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'lessons.scope_id must be a class id when scope_type=class')
    WHEN NEW.scope_type = 'school' AND NOT EXISTS (SELECT 1 FROM schools WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'lessons.scope_id must be a school id when scope_type=school')
  END;
END;

CREATE TRIGGER trg_ol_scope_ins AFTER INSERT ON open_lessons
FOR EACH ROW
BEGIN
  SELECT CASE
    WHEN NEW.scope_type = 'personal' AND NOT EXISTS (SELECT 1 FROM teachers WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'open_lessons.scope_id invalid for personal scope')
    WHEN NEW.scope_type = 'class' AND NOT EXISTS (SELECT 1 FROM classes WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'open_lessons.scope_id invalid for class scope')
    WHEN NEW.scope_type = 'school' AND NOT EXISTS (SELECT 1 FROM schools WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'open_lessons.scope_id invalid for school scope')
  END;
END;

CREATE TRIGGER trg_at_scope_ins AFTER INSERT ON admin_tasks
FOR EACH ROW
BEGIN
  SELECT CASE
    WHEN NEW.scope_type = 'personal' AND NOT EXISTS (SELECT 1 FROM teachers WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'admin_tasks.scope_id invalid for personal scope')
    WHEN NEW.scope_type = 'class' AND NOT EXISTS (SELECT 1 FROM classes WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'admin_tasks.scope_id invalid for class scope')
    WHEN NEW.scope_type = 'school' AND NOT EXISTS (SELECT 1 FROM schools WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'admin_tasks.scope_id invalid for school scope')
  END;
END;

CREATE TRIGGER trg_mat_scope_ins AFTER INSERT ON teaching_materials
FOR EACH ROW
BEGIN
  SELECT CASE
    WHEN NEW.scope_type = 'personal' AND NOT EXISTS (SELECT 1 FROM teachers WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'teaching_materials.scope_id invalid for personal scope')
    WHEN NEW.scope_type = 'class' AND NOT EXISTS (SELECT 1 FROM classes WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'teaching_materials.scope_id invalid for class scope')
    WHEN NEW.scope_type = 'school' AND NOT EXISTS (SELECT 1 FROM schools WHERE id = NEW.scope_id)
      THEN RAISE(ABORT, 'teaching_materials.scope_id invalid for school scope')
  END;
END;

-- 11.5 归档只读：archived_at 非空时禁止改"业务列"
-- 只在业务列真的变化时拦截；否则 updated_at 自动维护也会被自己挡住（实测踩过）
-- 恢复 = 同一条语句把 archived_at 置回 NULL（NEW.archived_at IS NOT OLD.archived_at，不进本触发器）
CREATE TRIGGER trg_at_archived_readonly BEFORE UPDATE ON admin_tasks
FOR EACH ROW WHEN OLD.archived_at IS NOT NULL AND NEW.archived_at IS OLD.archived_at
  AND (NEW.title IS NOT OLD.title
    OR NEW.description IS NOT OLD.description
    OR NEW.status IS NOT OLD.status
    OR NEW.priority IS NOT OLD.priority
    OR NEW.due_at IS NOT OLD.due_at
    OR NEW.remind_at IS NOT OLD.remind_at
    OR NEW.assignee_teacher_id IS NOT OLD.assignee_teacher_id
    OR NEW.related_class_id IS NOT OLD.related_class_id
    OR NEW.related_student_id IS NOT OLD.related_student_id
    OR NEW.scope_type IS NOT OLD.scope_type
    OR NEW.scope_id IS NOT OLD.scope_id)
BEGIN
  SELECT RAISE(ABORT, 'archived admin_task is read-only; call admin_task_restore first');
END;

CREATE TRIGGER trg_ol_archived_readonly BEFORE UPDATE ON open_lessons
FOR EACH ROW WHEN OLD.archived_at IS NOT NULL AND NEW.archived_at IS OLD.archived_at
  AND (NEW.title IS NOT OLD.title
    OR NEW.summary IS NOT OLD.summary
    OR NEW.status IS NOT OLD.status
    OR NEW.lesson_date IS NOT OLD.lesson_date
    OR NEW.class_id IS NOT OLD.class_id
    OR NEW.lesson_id IS NOT OLD.lesson_id
    OR NEW.visibility IS NOT OLD.visibility
    OR NEW.scope_type IS NOT OLD.scope_type
    OR NEW.scope_id IS NOT OLD.scope_id)
BEGIN
  SELECT RAISE(ABORT, 'archived open_lesson is read-only; call open_lesson_restore first');
END;

-- 11.6 学生历史只增不改（防止"升年级覆盖历史"这类事故）
CREATE TRIGGER trg_sch_no_delete BEFORE DELETE ON student_class_history
FOR EACH ROW
BEGIN
  SELECT RAISE(ABORT, 'student_class_history is append-only; use left_on to close a row');
END;

-- 11.7 任教关系 / 班级管理关系：历史只增不删（不是"接口不提供删除"，是库层拒绝）
-- 语义：结束关系 = 填 end_date + status='ended'；录错 = voided_at + void_reason 作废后重建。
-- 物理清理只允许在 maintenance_windows 未过期时执行（受控维护流程，单独审计）。
CREATE TRIGGER trg_tas_no_delete BEFORE DELETE ON teaching_assignments
FOR EACH ROW WHEN NOT EXISTS (
  SELECT 1 FROM maintenance_windows
   WHERE target_table = 'teaching_assignments' AND datetime(expires_at) > datetime('now'))
BEGIN
  SELECT RAISE(ABORT, 'teaching_assignments 禁止物理删除：请填 end_date 结束，或 void 作废并写明原因');
END;

CREATE TRIGGER trg_cmr_no_delete BEFORE DELETE ON class_management_roles
FOR EACH ROW WHEN NOT EXISTS (
  SELECT 1 FROM maintenance_windows
   WHERE target_table = 'class_management_roles' AND datetime(expires_at) > datetime('now'))
BEGIN
  SELECT RAISE(ABORT, 'class_management_roles 禁止物理删除：请填 end_date 结束，或 void 作废并写明原因');
END;

-- 已结束/已作废的关系，其"身份列"不可改写（否则等于偷偷篡改历史）
CREATE TRIGGER trg_tas_history_immutable
BEFORE UPDATE OF teacher_id, class_id, subject_id, semester_id, start_date ON teaching_assignments
FOR EACH ROW WHEN (OLD.status = 'ended' OR OLD.voided_at IS NOT NULL)
  AND (NEW.teacher_id   <> OLD.teacher_id   OR NEW.class_id    <> OLD.class_id
    OR NEW.subject_id   <> OLD.subject_id   OR NEW.semester_id <> OLD.semester_id
    OR NEW.start_date   <> OLD.start_date)
BEGIN
  SELECT RAISE(ABORT, '已结束/已作废的任教关系不可改写身份列：请作废该行并新建正确关系');
END;

CREATE TRIGGER trg_cmr_history_immutable
BEFORE UPDATE OF teacher_id, class_id, role, semester_id, start_date ON class_management_roles
FOR EACH ROW WHEN (OLD.status = 'ended' OR OLD.voided_at IS NOT NULL)
  AND (NEW.teacher_id   <> OLD.teacher_id   OR NEW.class_id    <> OLD.class_id
    OR NEW.role         <> OLD.role         OR NEW.semester_id <> OLD.semester_id
    OR NEW.start_date   <> OLD.start_date)
BEGIN
  SELECT RAISE(ABORT, '已结束/已作废的管理关系不可改写身份列：请作废该行并新建正确关系');
END;

-- 作废不可撤销（撤销作废就会丢掉原因；误判则新建关系）
CREATE TRIGGER trg_tas_void_immutable BEFORE UPDATE OF voided_at ON teaching_assignments
FOR EACH ROW WHEN OLD.voided_at IS NOT NULL AND NEW.voided_at IS NOT OLD.voided_at
BEGIN
  SELECT RAISE(ABORT, 'voided_at 已是终态；如判断有误请新建正确关系并注明来源');
END;

CREATE TRIGGER trg_cmr_void_immutable BEFORE UPDATE OF voided_at ON class_management_roles
FOR EACH ROW WHEN OLD.voided_at IS NOT NULL AND NEW.voided_at IS NOT OLD.voided_at
BEGIN
  SELECT RAISE(ABORT, 'voided_at 已是终态；如判断有误请新建正确关系并注明来源');
END;

-- ---------- 12. 视图 ----------
CREATE VIEW v_student_current_class AS
SELECT s.id AS student_id, s.name, h.class_id, h.semester_id, h.enrolled_on
FROM students s
JOIN student_class_history h ON h.student_id = s.id AND h.left_on IS NULL
WHERE s.deleted_at IS NULL;

-- 学生归属空间：学生属于"它曾所在的每一个班级工作空间"
CREATE VIEW v_student_scope AS
SELECT DISTINCT h.student_id, c.id AS class_id, h.semester_id
FROM student_class_history h
JOIN classes c ON c.id = h.class_id;

-- 班主任（来自管理关系表，不再从任教表推）
CREATE VIEW v_class_head_teacher AS
SELECT cmr.class_id, cmr.semester_id, t.id AS teacher_id, t.name AS teacher_name,
       cmr.role, cmr.is_acting
FROM class_management_roles cmr
JOIN teachers t ON t.id = cmr.teacher_id
WHERE cmr.role IN ('homeroom','assistant_homeroom') AND cmr.status <> 'ended';

-- 任教一览（学科必填）
CREATE VIEW v_teacher_teaching AS
SELECT ta.teacher_id, t.name AS teacher_name, ta.class_id, c.name AS class_name,
       ta.subject_id, s.name AS subject_name, ta.semester_id, ta.assignment_kind, ta.status
FROM teaching_assignments ta
JOIN teachers t ON t.id = ta.teacher_id
JOIN classes  c ON c.id = ta.class_id
JOIN subjects s ON s.id = ta.subject_id
WHERE ta.status <> 'ended';

-- 教师当前所在学校（任职历史派生，不存冗余列）
CREATE VIEW v_teacher_current_school AS
SELECT e.teacher_id, e.school_id, sch.name AS school_name, e.start_date
FROM teacher_employments e
JOIN schools sch ON sch.id = e.school_id
WHERE e.status = 'active' AND e.end_date IS NULL;

-- 行政事务：活跃 / 归档
CREATE VIEW v_admin_tasks_active AS
SELECT * FROM admin_tasks WHERE archived_at IS NULL AND deleted_at IS NULL;

CREATE VIEW v_admin_tasks_archived AS
SELECT * FROM admin_tasks WHERE archived_at IS NOT NULL AND deleted_at IS NULL;

-- 归属空间孤儿检测（integrity_check 会跑它，必须始终为空）
CREATE VIEW v_scope_orphans AS
SELECT 'lessons' AS tbl, id, scope_type, scope_id FROM lessons
 WHERE (scope_type='personal' AND scope_id NOT IN (SELECT id FROM teachers))
    OR (scope_type='class'    AND scope_id NOT IN (SELECT id FROM classes))
    OR (scope_type='school'   AND scope_id NOT IN (SELECT id FROM schools))
UNION ALL
SELECT 'open_lessons', id, scope_type, scope_id FROM open_lessons
 WHERE (scope_type='personal' AND scope_id NOT IN (SELECT id FROM teachers))
    OR (scope_type='class'    AND scope_id NOT IN (SELECT id FROM classes))
    OR (scope_type='school'   AND scope_id NOT IN (SELECT id FROM schools))
UNION ALL
SELECT 'admin_tasks', id, scope_type, scope_id FROM admin_tasks
 WHERE (scope_type='personal' AND scope_id NOT IN (SELECT id FROM teachers))
    OR (scope_type='class'    AND scope_id NOT IN (SELECT id FROM classes))
    OR (scope_type='school'   AND scope_id NOT IN (SELECT id FROM schools))
UNION ALL
SELECT 'teaching_materials', id, scope_type, scope_id FROM teaching_materials
 WHERE (scope_type='personal' AND scope_id NOT IN (SELECT id FROM teachers))
    OR (scope_type='class'    AND scope_id NOT IN (SELECT id FROM classes))
    OR (scope_type='school'   AND scope_id NOT IN (SELECT id FROM schools));

-- 工作空间枚举（任务 6「教师工作空间」的落地方式）
-- 设计决定：**不为"空间"单独建表**。空间完全由 (scope_type, scope_id) 派生，
-- 建实体表就会出现"空间表有记录但业务行 scope_id 指向别处"的双写不一致。
-- 需要列举/选择空间时读此视图，需要校验合法性时用 v_scope_orphans + 触发器。
-- school 空间在第一版为空（无学校账号体系），视图可查只是为了未来不改进口。
CREATE VIEW v_workspaces AS
SELECT 'personal'    AS scope_type,
       t.id          AS scope_id,
       t.name        AS label,
       '个人空间'     AS kind_label,
       t.id          AS anchor_id
  FROM teachers t
 WHERE t.deleted_at IS NULL AND t.status = 'active'
UNION ALL
SELECT 'class', c.id, c.name || '（' || c.grade || '）', '班级空间', c.id
  FROM classes c
 WHERE c.deleted_at IS NULL
UNION ALL
SELECT 'school', s.id, s.name, '学校空间', s.id
  FROM schools s;

-- ---------- 13. 种子：学科 ----------
INSERT INTO subjects (id, code, name, stage, created_at) VALUES
  ('sub_chem',  'CHEM',  '化学', 'junior', '2026-01-01T00:00:00Z'),
  ('sub_phys',  'PHYS',  '物理', 'junior', '2026-01-01T00:00:00Z'),
  ('sub_math',  'MATH',  '数学', 'any',    '2026-01-01T00:00:00Z'),
  ('sub_chinese','CHN',  '语文', 'any',    '2026-01-01T00:00:00Z'),
  ('sub_english','ENG',  '英语', 'any',    '2026-01-01T00:00:00Z'),
  ('sub_bio',   'BIO',   '生物', 'junior', '2026-01-01T00:00:00Z'),
  ('sub_geo',   'GEO',   '地理', 'junior', '2026-01-01T00:00:00Z'),
  ('sub_history','HIST', '历史', 'junior', '2026-01-01T00:00:00Z'),
  ('sub_politics','POL', '道德与法治', 'junior', '2026-01-01T00:00:00Z');

INSERT INTO app_meta (key, value, updated_at) VALUES
  ('schema_version', '1', '2026-01-01T00:00:00Z'),
  ('core_api_version', '1.2.1', '2026-01-01T00:00:00Z'),
  ('student_hash_salt', 'PLEASE_REPLACE_AT_FIRST_RUN', '2026-01-01T00:00:00Z');

-- ---------- 迁移 003（本轮集中完善追加，权威源 003_schedule_tasks_notes.sql） ----------
-- =====================================================================
-- 知师 ZHISHI · 迁移 003：课程表 / 授课实例 / 通用工作任务 / 随手记录
-- 版本：V1.2.2 后续增量（本轮集中完善，2026-11-26）
-- ---------------------------------------------------------------------
-- 原则：
--   * 只新增表与索引，不改 001/002 任何既有结构，不动 T0–T5 冻结行为。
--   * 课程表 = 基础周课表规则（schedule_rules）+ 特殊日期调整
--     （schedule_overrides）；调整永不改写规则本身。
--   * 授课实例（class_sessions）由规则与调整在读取时物化落库；
--     实例确认教案时写入 lesson_version_id 快照，教案后续改版
--     不影响已产生的历史实例。
--   * work_tasks 是通用工作任务（区别于 admin_tasks 行政事务）：
--     分类 prep/teaching/classwork/admin_research，来源
--     manual/schedule/admin；课前准备任务由课程实例幂等生成。
--   * quick_notes 是随手记录：先存后理，可转入 work_tasks 或
--     growth_log，归档后保留 filed_* 留痕，不物理删除原文。
-- =====================================================================

-- ---------- 13.1 基础周课表规则 ----------
CREATE TABLE schedule_rules (
  id                     TEXT PRIMARY KEY,
  teacher_id             TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  teaching_assignment_id TEXT NOT NULL REFERENCES teaching_assignments(id) ON DELETE RESTRICT,
  semester_id            TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  weekday                INTEGER NOT NULL CHECK (weekday BETWEEN 1 AND 7),  -- 1=周一 … 7=周日
  period_no              INTEGER NOT NULL CHECK (period_no > 0),
  start_time             TEXT NOT NULL,  -- HH:MM
  end_time               TEXT NOT NULL,  -- HH:MM
  room                   TEXT,
  default_lesson_id      TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  default_chapter_id     TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  note                   TEXT,
  created_at             TEXT NOT NULL,
  updated_at             TEXT NOT NULL,
  deleted_at             TEXT,
  CHECK (end_time > start_time)
) STRICT;
CREATE INDEX idx_sched_rules_semester
  ON schedule_rules(semester_id, weekday, period_no) WHERE deleted_at IS NULL;
CREATE INDEX idx_sched_rules_teacher
  ON schedule_rules(teacher_id, semester_id) WHERE deleted_at IS NULL;
-- 同一任教关系在同一星期同一节次只允许一条有效规则（连堂用相邻节次多条规则表达）
CREATE UNIQUE INDEX uq_sched_rules_slot
  ON schedule_rules(teaching_assignment_id, weekday, period_no) WHERE deleted_at IS NULL;

-- ---------- 13.2 特殊日期调整（调课/代课/停课/补课/换教室/考试/活动占用） ----------
CREATE TABLE schedule_overrides (
  id                     TEXT PRIMARY KEY,
  rule_id                TEXT REFERENCES schedule_rules(id) ON DELETE CASCADE,
  teacher_id             TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  teaching_assignment_id TEXT REFERENCES teaching_assignments(id) ON DELETE SET NULL,
  class_id               TEXT REFERENCES classes(id) ON DELETE SET NULL,
  subject_id             TEXT REFERENCES subjects(id) ON DELETE SET NULL,
  semester_id            TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  session_date           TEXT NOT NULL,  -- 被调整的原上课日期 YYYY-MM-DD
  override_type          TEXT NOT NULL
                         CHECK (override_type IN ('reschedule','substitute','cancelled','makeup','room_change','exam','activity')),
  new_date               TEXT,           -- reschedule / makeup 的实际上课日期
  new_period_no          INTEGER CHECK (new_period_no IS NULL OR new_period_no > 0),
  new_start_time         TEXT,
  new_end_time           TEXT,
  substitute_teacher_id  TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  substitute_name        TEXT,
  room                   TEXT,
  note                   TEXT,
  created_at             TEXT NOT NULL,
  updated_at             TEXT NOT NULL,
  deleted_at             TEXT,
  CHECK (override_type <> 'reschedule' OR new_date IS NOT NULL),
  CHECK (override_type <> 'makeup' OR new_date IS NOT NULL),
  CHECK (override_type <> 'makeup' OR rule_id IS NULL)
) STRICT;
CREATE INDEX idx_sched_ovr_date
  ON schedule_overrides(session_date) WHERE deleted_at IS NULL;
CREATE INDEX idx_sched_ovr_rule
  ON schedule_overrides(rule_id, session_date) WHERE deleted_at IS NULL;
CREATE INDEX idx_sched_ovr_new_date
  ON schedule_overrides(new_date) WHERE deleted_at IS NULL AND new_date IS NOT NULL;

-- ---------- 13.3 授课实例（一节真实的课：规则 × 日期，叠加调整） ----------
CREATE TABLE class_sessions (
  id                     TEXT PRIMARY KEY,
  session_date           TEXT NOT NULL,  -- YYYY-MM-DD
  semester_id            TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  teaching_assignment_id TEXT REFERENCES teaching_assignments(id) ON DELETE SET NULL,
  class_id               TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  subject_id             TEXT REFERENCES subjects(id) ON DELETE SET NULL,
  teacher_id             TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  rule_id                TEXT REFERENCES schedule_rules(id) ON DELETE SET NULL,
  override_id            TEXT REFERENCES schedule_overrides(id) ON DELETE SET NULL,
  period_no              INTEGER CHECK (period_no IS NULL OR period_no > 0),
  start_time             TEXT,
  end_time               TEXT,
  room                   TEXT,
  substitute_name        TEXT,
  session_kind           TEXT NOT NULL DEFAULT 'regular'
                         CHECK (session_kind IN ('regular','makeup','exam','activity')),
  status                 TEXT NOT NULL DEFAULT 'planned'
                         CHECK (status IN ('planned','done','cancelled')),
  lesson_id              TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  lesson_version_id      TEXT REFERENCES lesson_versions(id) ON DELETE SET NULL,  -- 确认教案时的版本快照
  chapter_id             TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  prep_status            TEXT NOT NULL DEFAULT 'todo'
                         CHECK (prep_status IN ('todo','doing','done')),
  prep_note              TEXT,
  actual_progress        TEXT,
  unfinished             TEXT,
  reflection             TEXT,
  next_adjustments       TEXT,
  observations           TEXT,
  homework               TEXT,
  class_adjustments      TEXT,  -- 针对本班的实例级调整记录（不复制教案）
  row_version            INTEGER NOT NULL DEFAULT 1,
  created_at             TEXT NOT NULL,
  updated_at             TEXT NOT NULL
) STRICT;
CREATE INDEX idx_sessions_teacher_date
  ON class_sessions(teacher_id, session_date);
CREATE INDEX idx_sessions_class_subject
  ON class_sessions(class_id, subject_id, session_date DESC);
CREATE INDEX idx_sessions_semester
  ON class_sessions(semester_id, session_date);
-- 同一规则同一天只物化一个实例；rule_id 为 NULL 的独立实例不受此约束
CREATE UNIQUE INDEX uq_sessions_rule_date
  ON class_sessions(session_date, rule_id) WHERE rule_id IS NOT NULL;
-- 一条调整只落一个实例
CREATE UNIQUE INDEX uq_sessions_override
  ON class_sessions(override_id) WHERE override_id IS NOT NULL;

-- ---------- 13.4 实例 ↔ 教学材料（多对多） ----------
CREATE TABLE session_materials (
  id          TEXT PRIMARY KEY,
  session_id  TEXT NOT NULL REFERENCES class_sessions(id) ON DELETE CASCADE,
  material_id TEXT NOT NULL REFERENCES teaching_materials(id) ON DELETE CASCADE,
  created_at  TEXT NOT NULL,
  UNIQUE (session_id, material_id)
) STRICT;
CREATE INDEX idx_session_materials_material ON session_materials(material_id);

-- ---------- 13.5 通用工作任务 ----------
CREATE TABLE work_tasks (
  id            TEXT PRIMARY KEY,
  teacher_id    TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  category      TEXT NOT NULL
                CHECK (category IN ('prep','teaching','classwork','admin_research')),
  title         TEXT NOT NULL,
  detail        TEXT,
  source        TEXT NOT NULL DEFAULT 'manual'
                CHECK (source IN ('manual','schedule','admin')),
  source_ref_id TEXT,  -- 来源对象 id（如行政事务 id），仅留痕
  session_id    TEXT REFERENCES class_sessions(id) ON DELETE SET NULL,
  class_id      TEXT REFERENCES classes(id) ON DELETE SET NULL,
  priority      TEXT NOT NULL DEFAULT 'normal'
                CHECK (priority IN ('low','normal','high')),
  status        TEXT NOT NULL DEFAULT 'todo'
                CHECK (status IN ('todo','doing','done')),
  due_at        TEXT,
  completed_at  TEXT,
  row_version   INTEGER NOT NULL DEFAULT 1,
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL,
  deleted_at    TEXT
) STRICT;
CREATE INDEX idx_work_tasks_teacher
  ON work_tasks(teacher_id, status, due_at) WHERE deleted_at IS NULL;
-- 课前准备任务按实例幂等：同一实例最多一条自动生成的备课任务
CREATE UNIQUE INDEX uq_work_tasks_prep
  ON work_tasks(session_id) WHERE source = 'schedule' AND category = 'prep' AND deleted_at IS NULL;

-- ---------- 13.6 随手记录 ----------
CREATE TABLE quick_notes (
  id           TEXT PRIMARY KEY,
  teacher_id   TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  content      TEXT NOT NULL,
  filed_kind   TEXT CHECK (filed_kind IS NULL OR filed_kind IN ('work_task','growth_log')),
  filed_ref_id TEXT,
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL,
  deleted_at   TEXT
) STRICT;
CREATE INDEX idx_quick_notes_teacher
  ON quick_notes(teacher_id, created_at DESC) WHERE deleted_at IS NULL;
