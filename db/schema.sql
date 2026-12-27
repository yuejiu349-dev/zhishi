-- =============================================================
-- 知师 ZHISHI · 核心库建表草案（V1.2）
-- 目标：SQLite 3.40+ / SQLCipher 4.x，STRICT 表
-- 说明：这是草案，不是最终迁移脚本；migrations/ 目录下按 V001.. 拆分
-- 约定：
--   id        TEXT  UUIDv7
--   时间戳    TEXT  ISO-8601 UTC（'2026-11-25T08:00:00Z'）
--   本地日期  TEXT  'YYYY-MM-DD'（不做时区换算）
--   软删除    deleted_at IS NULL 表示存活
-- =============================================================

PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;

-- ---------- 0. 系统与元信息 ----------
CREATE TABLE app_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
-- 预置：schema_version / install_id / student_hash_salt / last_integrity_check / core_api_version

CREATE TABLE schema_migrations (
  version    INTEGER PRIMARY KEY,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at TEXT NOT NULL
) STRICT;

-- ---------- 1. 教师 / 学校 / 学科 ----------
CREATE TABLE schools (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  region     TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;  -- V1 只有一行（本机教师所在学校），表结构支持将来多校

CREATE TABLE teachers (
  id                 TEXT PRIMARY KEY,
  school_id          TEXT REFERENCES schools(id),
  name               TEXT NOT NULL,
  staff_no           TEXT,
  primary_subject_id TEXT,                -- 延迟外键，见文末
  title              TEXT,                -- 职称，可空
  status             TEXT NOT NULL DEFAULT 'active'
                     CHECK (status IN ('active','left','retired')),
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL,
  deleted_at         TEXT
) STRICT;
CREATE INDEX idx_teachers_school ON teachers(school_id);

CREATE TABLE subjects (
  id         TEXT PRIMARY KEY,
  code       TEXT NOT NULL UNIQUE,        -- CHEM / PHYS / MATH
  name       TEXT NOT NULL,               -- 化学
  stage      TEXT NOT NULL CHECK (stage IN ('primary','junior','senior','any')),
  created_at TEXT NOT NULL
) STRICT;

-- ---------- 2. 学年 / 学期 / 班级 ----------
CREATE TABLE academic_years (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL UNIQUE,        -- 2026-2027
  start_date TEXT NOT NULL,
  end_date   TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE semesters (
  id               TEXT PRIMARY KEY,
  academic_year_id TEXT NOT NULL REFERENCES academic_years(id) ON DELETE RESTRICT,
  name             TEXT NOT NULL,         -- 第一学期
  seq              INTEGER NOT NULL,      -- 1 / 2
  start_date       TEXT NOT NULL,
  end_date         TEXT NOT NULL,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  UNIQUE (academic_year_id, seq)
) STRICT;

CREATE TABLE classes (
  id               TEXT PRIMARY KEY,
  academic_year_id TEXT NOT NULL REFERENCES academic_years(id) ON DELETE RESTRICT,
  name             TEXT NOT NULL,         -- 初三(2)班
  grade            TEXT NOT NULL,         -- 初三
  class_no         INTEGER,
  status           TEXT NOT NULL DEFAULT 'active'
                   CHECK (status IN ('active','graduated','archived')),
  note             TEXT,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT
) STRICT;
CREATE UNIQUE INDEX uq_classes_year_name
  ON classes(academic_year_id, name) WHERE deleted_at IS NULL;

-- ---------- 3. 学生与班级历史 ----------
CREATE TABLE students (
  id               TEXT PRIMARY KEY,
  student_no       TEXT,                  -- 校内学号，可空
  name             TEXT NOT NULL,
  gender           TEXT NOT NULL DEFAULT 'unknown'
                   CHECK (gender IN ('male','female','unknown')),
  birth_year       INTEGER,               -- 仅年份，不存精确生日
  guardian_name    TEXT,
  guardian_phone   TEXT,
  guardian_relation TEXT,
  enrolled_status  TEXT NOT NULL DEFAULT 'active'
                   CHECK (enrolled_status IN ('active','transferred','graduated','suspended')),
  note             TEXT,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT
) STRICT;
CREATE UNIQUE INDEX uq_students_no ON students(student_no) WHERE student_no IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX idx_students_name ON students(name);

CREATE TABLE student_class_history (
  id          TEXT PRIMARY KEY,
  student_id  TEXT NOT NULL REFERENCES students(id) ON DELETE RESTRICT,
  class_id    TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  semester_id TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  enrolled_on TEXT NOT NULL,              -- 本地日期
  left_on     TEXT,                       -- NULL = 仍在读
  reason      TEXT CHECK (reason IN ('enroll','upgrade','transfer_in','transfer_out','graduate','repeat')),
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  UNIQUE (student_id, class_id, semester_id)
) STRICT;
CREATE INDEX idx_sch_student ON student_class_history(student_id, enrolled_on DESC);
CREATE INDEX idx_sch_class   ON student_class_history(class_id, semester_id);
-- 应用层校验：同一学生同一时间段不得在两个班（SQLite 不易表达区间约束，服务层强制）

-- ---------- 4. 任教与管理关系（核心） ----------
CREATE TABLE teacher_assignments (
  id                     TEXT PRIMARY KEY,
  teacher_id             TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  class_id               TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  subject_id             TEXT REFERENCES subjects(id) ON DELETE RESTRICT,
  semester_id            TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  role                   TEXT NOT NULL
                         CHECK (role IN ('homeroom','assistant_homeroom','subject_teacher','substitute')),
  assignment_type        TEXT NOT NULL DEFAULT 'regular'
                         CHECK (assignment_type IN ('regular','temporary','long_term_substitute')),
  start_date             TEXT NOT NULL,
  end_date               TEXT,
  status                 TEXT NOT NULL DEFAULT 'active'
                         CHECK (status IN ('planned','active','ended')),
  replaced_assignment_id TEXT REFERENCES teacher_assignments(id) ON DELETE SET NULL,
  note                   TEXT,
  created_at             TEXT NOT NULL,
  updated_at             TEXT NOT NULL,
  CHECK (role <> 'subject_teacher' OR subject_id IS NOT NULL)   -- 任课必须带学科
) STRICT;
CREATE INDEX idx_ta_teacher ON teacher_assignments(teacher_id, semester_id);
CREATE INDEX idx_ta_class   ON teacher_assignments(class_id, semester_id, role);
CREATE UNIQUE INDEX uq_ta_active
  ON teacher_assignments(teacher_id, class_id, role, COALESCE(subject_id,''), semester_id)
  WHERE status <> 'ended';

-- ---------- 5. 教材 / 章节 / 进度 ----------
CREATE TABLE textbooks (
  id         TEXT PRIMARY KEY,
  subject_id TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  name       TEXT NOT NULL,               -- 人教版九年级化学
  edition    TEXT,
  grade      TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE chapters (
  id          TEXT PRIMARY KEY,
  textbook_id TEXT NOT NULL REFERENCES textbooks(id) ON DELETE CASCADE,
  parent_id   TEXT REFERENCES chapters(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  title       TEXT NOT NULL,              -- 第三单元 / 课题2 氧气
  created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX idx_chapters_book ON chapters(textbook_id, seq);

CREATE TABLE course_plans (
  id           TEXT PRIMARY KEY,
  semester_id  TEXT NOT NULL REFERENCES semesters(id) ON DELETE RESTRICT,
  class_id     TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  chapter_id   TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  planned_from TEXT, planned_to TEXT,
  periods      INTEGER,
  status       TEXT NOT NULL DEFAULT 'planned'
               CHECK (status IN ('planned','ongoing','done','delayed')),
  created_at   TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

-- ---------- 6. 教案（版本化） ----------
CREATE TABLE lesson_templates (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  subject_id    TEXT REFERENCES subjects(id),
  structure_json TEXT NOT NULL,           -- 环节定义
  is_builtin    INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE lessons (
  id                 TEXT PRIMARY KEY,
  owner_teacher_id   TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title              TEXT NOT NULL,
  subject_id         TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  grade              TEXT,
  textbook_id        TEXT REFERENCES textbooks(id) ON DELETE SET NULL,
  chapter_id         TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  template_id        TEXT REFERENCES lesson_templates(id) ON DELETE SET NULL,
  current_version_id TEXT,                -- 循环引用，建表后 ALTER 或应用层维护
  lesson_date        TEXT,                -- 本地日期
  status             TEXT NOT NULL DEFAULT 'draft'
                     CHECK (status IN ('draft','ready','taught','archived')),
  visibility         TEXT NOT NULL DEFAULT 'private'
                     CHECK (visibility IN ('private','group','school')),
  created_at         TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;
CREATE INDEX idx_lessons_owner ON lessons(owner_teacher_id, lesson_date DESC);
CREATE INDEX idx_lessons_subject ON lessons(subject_id, grade);

CREATE TABLE lesson_versions (
  id               TEXT PRIMARY KEY,
  lesson_id        TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
  version_no       INTEGER NOT NULL,
  source           TEXT NOT NULL CHECK (source IN ('manual','ai_draft','ai_edited')),
  parent_version_id TEXT REFERENCES lesson_versions(id) ON DELETE SET NULL,
  content_json     TEXT NOT NULL,         -- 目标/重难点/环节/板书/作业
  ai_request_id    TEXT,                  -- 溯源
  note             TEXT,
  created_at       TEXT NOT NULL,
  UNIQUE (lesson_id, version_no)
) STRICT;
CREATE INDEX idx_lv_lesson ON lesson_versions(lesson_id, version_no DESC);

CREATE TABLE teaching_materials (
  id          TEXT PRIMARY KEY,
  owner_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title       TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('doc','slide','video','image','link','experiment','other')),
  attachment_id TEXT,
  url         TEXT,
  subject_id  TEXT REFERENCES subjects(id),
  grade       TEXT,
  tags        TEXT,                       -- 逗号分隔，P1 可升级为标签表
  note        TEXT,
  created_at  TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;
CREATE INDEX idx_materials_owner ON teaching_materials(owner_teacher_id, created_at DESC);

-- ---------- 7. 公开课 ----------
CREATE TABLE open_lessons (
  id               TEXT PRIMARY KEY,
  owner_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  title            TEXT NOT NULL,
  subject_id       TEXT NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  class_id         TEXT REFERENCES classes(id) ON DELETE SET NULL,
  lesson_id        TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  lesson_date      TEXT,
  location         TEXT,
  lesson_type      TEXT NOT NULL DEFAULT 'school'
                   CHECK (lesson_type IN ('school','district','city','demo','contest','other')),
  status           TEXT NOT NULL DEFAULT 'draft'
                   CHECK (status IN ('draft','preparing','taught','reviewed','archived')),
  source_case_id   TEXT REFERENCES open_lessons(id) ON DELETE SET NULL,
  source_owner_id  TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  relation         TEXT NOT NULL DEFAULT 'original'
                   CHECK (relation IN ('original','adapted','reused')),
  visibility       TEXT NOT NULL DEFAULT 'private'
                   CHECK (visibility IN ('private','group','school')),
  summary          TEXT,
  archived_at      TEXT,
  created_at       TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;
CREATE INDEX idx_ol_owner ON open_lessons(owner_teacher_id, lesson_date DESC);
CREATE INDEX idx_ol_source ON open_lessons(source_case_id);

CREATE TABLE open_lesson_materials (
  id              TEXT PRIMARY KEY,
  open_lesson_id  TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  kind            TEXT NOT NULL CHECK (kind IN ('plan','slide','handout','experiment','video','photo','other')),
  attachment_id   TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  lesson_version_id TEXT REFERENCES lesson_versions(id) ON DELETE SET NULL,
  title           TEXT,
  seq             INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL
) STRICT;
CREATE INDEX idx_olm_case ON open_lesson_materials(open_lesson_id, seq);

CREATE TABLE open_lesson_observations (
  id             TEXT PRIMARY KEY,
  open_lesson_id TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  observer_name  TEXT NOT NULL,
  observer_org   TEXT,
  score_json     TEXT,                    -- 评课量表，结构随学校而变
  comments       TEXT NOT NULL,
  observed_at    TEXT,
  created_at     TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_olo_case ON open_lesson_observations(open_lesson_id);

CREATE TABLE open_lesson_reflections (
  id             TEXT PRIMARY KEY,
  open_lesson_id TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  stage          TEXT NOT NULL CHECK (stage IN ('pre','post')),
  content        TEXT NOT NULL,
  version_no     INTEGER NOT NULL DEFAULT 1,
  created_at     TEXT NOT NULL
) STRICT;

CREATE TABLE case_copies (
  id               TEXT PRIMARY KEY,
  case_id          TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE CASCADE,
  source_case_id   TEXT NOT NULL REFERENCES open_lessons(id) ON DELETE RESTRICT,
  source_owner_id  TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  copied_at        TEXT NOT NULL,
  UNIQUE (case_id)
) STRICT;

-- ---------- 8. 行政事务（通用模型） ----------
CREATE TABLE admin_task_types (
  id                     TEXT PRIMARY KEY,
  name                   TEXT NOT NULL,
  icon                   TEXT,
  field_schema_json      TEXT NOT NULL DEFAULT '[]',
  checklist_template_json TEXT NOT NULL DEFAULT '[]',
  workflow_json          TEXT,            -- P1 声明式工作流
  default_due_offset_days INTEGER,
  is_builtin             INTEGER NOT NULL DEFAULT 0,
  created_at             TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX uq_att_name ON admin_task_types(name);

CREATE TABLE admin_tasks (
  id                  TEXT PRIMARY KEY,
  type_id             TEXT NOT NULL REFERENCES admin_task_types(id) ON DELETE RESTRICT,
  title               TEXT NOT NULL,
  description         TEXT,
  due_at              TEXT,
  remind_at           TEXT,
  status              TEXT NOT NULL DEFAULT 'todo'
                      CHECK (status IN ('todo','doing','blocked','done','archived')),
  priority            INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  assignee_teacher_id TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  related_class_id    TEXT REFERENCES classes(id) ON DELETE SET NULL,
  related_student_id  TEXT REFERENCES students(id) ON DELETE SET NULL,
  source              TEXT NOT NULL DEFAULT 'manual'
                      CHECK (source IN ('manual','template','import','system')),
  archived_at         TEXT,
  created_at          TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  row_version         INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX idx_at_status ON admin_tasks(status, due_at);
CREATE INDEX idx_at_type ON admin_tasks(type_id);
CREATE INDEX idx_at_due ON admin_tasks(due_at) WHERE status IN ('todo','doing');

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
  required      INTEGER NOT NULL DEFAULT 1,
  attachment_id TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  status        TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending','submitted','accepted','waived')),
  note          TEXT,
  seq           INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_atm_task ON admin_task_materials(task_id, seq);

CREATE TABLE admin_task_events (
  id         TEXT PRIMARY KEY,
  task_id    TEXT NOT NULL REFERENCES admin_tasks(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL CHECK (kind IN ('created','status_changed','field_changed','material_added','material_status','archived','restored')),
  payload_json TEXT,
  at         TEXT NOT NULL
) STRICT;
CREATE INDEX idx_ate_task ON admin_task_events(task_id, at);

CREATE TABLE admin_task_templates (
  id                 TEXT PRIMARY KEY,
  type_id            TEXT NOT NULL REFERENCES admin_task_types(id) ON DELETE CASCADE,
  name               TEXT NOT NULL,
  attachment_id      TEXT REFERENCES attachments(id) ON DELETE SET NULL,
  field_mapping_json TEXT,
  created_at         TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

-- ---------- 9. 成绩 / 作业 / 知识点（P1，结构先定） ----------
CREATE TABLE knowledge_points (
  id         TEXT PRIMARY KEY,
  subject_id TEXT NOT NULL REFERENCES subjects(id),
  parent_id  TEXT REFERENCES knowledge_points(id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;

CREATE TABLE exams (
  id          TEXT PRIMARY KEY,
  subject_id  TEXT NOT NULL REFERENCES subjects(id),
  name        TEXT NOT NULL,
  exam_type   TEXT NOT NULL CHECK (exam_type IN ('quiz','monthly','midterm','final','other')),
  exam_date   TEXT NOT NULL,
  full_score  REAL NOT NULL DEFAULT 100,
  created_at  TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;

CREATE TABLE exam_class_scope (
  exam_id  TEXT NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  class_id TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  PRIMARY KEY (exam_id, class_id)
) STRICT;

CREATE TABLE exam_scores (
  id              TEXT PRIMARY KEY,
  exam_id         TEXT NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  student_id      TEXT NOT NULL REFERENCES students(id) ON DELETE RESTRICT,
  score           REAL,
  absent          INTEGER NOT NULL DEFAULT 0,
  import_batch_id TEXT,
  source          TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual','import')),
  created_at      TEXT NOT NULL, updated_at TEXT NOT NULL,
  UNIQUE (exam_id, student_id)
) STRICT;
CREATE INDEX idx_es_exam ON exam_scores(exam_id);
CREATE INDEX idx_es_student ON exam_scores(student_id);

CREATE TABLE exam_questions (
  id               TEXT PRIMARY KEY,
  exam_id          TEXT NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  seq              INTEGER NOT NULL,
  knowledge_point_id TEXT REFERENCES knowledge_points(id) ON DELETE SET NULL,
  full_score       REAL,
  score_json       TEXT,                 -- {"mean":..,"rate":..} 题目级统计，P1
  UNIQUE (exam_id, seq)
) STRICT;

CREATE TABLE assignments (
  id          TEXT PRIMARY KEY,
  class_id    TEXT NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  subject_id  TEXT NOT NULL REFERENCES subjects(id),
  title       TEXT NOT NULL,
  assigned_on TEXT NOT NULL,
  due_on      TEXT,
  created_at  TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;

CREATE TABLE assignment_records (
  id            TEXT PRIMARY KEY,
  assignment_id TEXT NOT NULL REFERENCES assignments(id) ON DELETE CASCADE,
  student_id    TEXT NOT NULL REFERENCES students(id) ON DELETE RESTRICT,
  state         TEXT NOT NULL DEFAULT 'unmarked'
                CHECK (state IN ('unmarked','submitted','late','missing','exempt')),
  corrected     INTEGER NOT NULL DEFAULT 0,
  note          TEXT,
  updated_at    TEXT NOT NULL,
  UNIQUE (assignment_id, student_id)
) STRICT;

-- ---------- 10. 班主任助手（P1） ----------
CREATE TABLE teacher_logs (
  id              TEXT PRIMARY KEY,
  teacher_id      TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  class_id        TEXT REFERENCES classes(id) ON DELETE SET NULL,
  log_date        TEXT NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('class_daily','talk','home_school','affair','other')),
  title           TEXT,
  content         TEXT NOT NULL,
  follow_up       TEXT,
  created_at      TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;
CREATE INDEX idx_tl_date ON teacher_logs(teacher_id, log_date DESC);

CREATE TABLE student_observations (
  id                   TEXT PRIMARY KEY,
  student_id           TEXT NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  observed_on          TEXT NOT NULL,
  source               TEXT NOT NULL
                       CHECK (source IN ('fact','teacher_note','student_self','system_calc')),
  category             TEXT,
  content              TEXT NOT NULL,
  observation_context  TEXT,           -- {场合,科目,在场者,处置,跟进}
  related_lesson_id    TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  related_exam_id      TEXT REFERENCES exams(id) ON DELETE SET NULL,
  created_at           TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
) STRICT;
CREATE INDEX idx_so_student ON student_observations(student_id, observed_on DESC);

CREATE TABLE attendances (
  id         TEXT PRIMARY KEY,
  class_id   TEXT NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
  student_id TEXT NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  day        TEXT NOT NULL,
  state      TEXT NOT NULL CHECK (state IN ('present','late','leave','absent')),
  note       TEXT,
  UNIQUE (student_id, day)
) STRICT;

CREATE TABLE contacts (
  id           TEXT PRIMARY KEY,
  student_id   TEXT NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  contact_date TEXT NOT NULL,
  channel      TEXT NOT NULL CHECK (channel IN ('phone','wechat','sms','meeting','other')),
  with_whom    TEXT,
  summary      TEXT NOT NULL,
  created_at   TEXT NOT NULL
) STRICT;

-- ---------- 11. 成长引擎 ----------
CREATE TABLE usage_events (
  id               TEXT PRIMARY KEY,
  occurred_at      TEXT NOT NULL,
  local_date       TEXT NOT NULL,
  teacher_id       TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  module           TEXT NOT NULL,
  action           TEXT NOT NULL,
  target_type      TEXT,
  target_id        TEXT,
  session_id       TEXT NOT NULL,
  entry_point      TEXT,               -- 从哪个入口进入
  duration_ms      INTEGER,
  is_special_period INTEGER NOT NULL DEFAULT 0,
  context_json     TEXT
  -- 注意：此表不得写入学生姓名/内容，只记对象 id
) STRICT;
CREATE INDEX idx_ue_time ON usage_events(occurred_at);
CREATE INDEX idx_ue_module ON usage_events(module, action, local_date);
CREATE INDEX idx_ue_session ON usage_events(session_id);

CREATE TABLE profile_evidence (
  id               TEXT PRIMARY KEY,
  item_kind        TEXT NOT NULL,      -- 如 'lesson_template_pref'
  independence_key TEXT NOT NULL,      -- hash(session|entry|date)
  occurred_on      TEXT NOT NULL,
  weight           REAL NOT NULL DEFAULT 1.0,
  is_special_period INTEGER NOT NULL DEFAULT 0,
  context_json     TEXT,
  usage_event_id   TEXT REFERENCES usage_events(id) ON DELETE SET NULL,
  created_at       TEXT NOT NULL,
  UNIQUE (item_kind, independence_key)
) STRICT;

CREATE TABLE profile_items (
  id              TEXT PRIMARY KEY,
  teacher_id      TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  layer           INTEGER NOT NULL CHECK (layer IN (1,2,3)),
  level           TEXT NOT NULL CHECK (level IN ('teacher_stated','system_observed','system_inferred','teacher_confirmed')),
  kind            TEXT NOT NULL,
  content         TEXT NOT NULL,
  confidence      REAL NOT NULL DEFAULT 0 CHECK (confidence BETWEEN 0 AND 1),
  evidence_ids_json TEXT NOT NULL DEFAULT '[]',
  status          TEXT NOT NULL DEFAULT 'active'
                  CHECK (status IN ('active','questioning','suspended','locked')),
  first_seen      TEXT NOT NULL,
  last_evidence   TEXT,
  confirmed_at    TEXT,
  corrected_count INTEGER NOT NULL DEFAULT 0,
  expires_at      TEXT,
  created_at      TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_pi_teacher ON profile_items(teacher_id, layer, status);

CREATE TABLE adaptation_history (
  id            TEXT PRIMARY KEY,
  teacher_id    TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  item_id       TEXT REFERENCES profile_items(id) ON DELETE SET NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('ui_order','shortcut','template_suggest','workflow','entry_priority')),
  payload_json  TEXT NOT NULL,
  applied_at    TEXT NOT NULL,
  reverted_at   TEXT,
  revert_reason TEXT,
  teacher_locked INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE learning_feedback (
  id         TEXT PRIMARY KEY,
  item_id    TEXT REFERENCES profile_items(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL CHECK (kind IN ('confirm','correct','dismiss','reject','silent','revert')),
  note       TEXT,
  created_at TEXT NOT NULL
) STRICT;

CREATE TABLE growth_log (
  id         TEXT PRIMARY KEY,
  teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  at         TEXT NOT NULL,
  kind       TEXT NOT NULL,   -- discovered/confirmed/corrected/adapted/reverted/decayed/suggestion
  title      TEXT NOT NULL,
  detail_json TEXT
) STRICT;
CREATE INDEX idx_gl_at ON growth_log(teacher_id, at DESC);

CREATE TABLE growth_settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
-- collect_l1_l2_l3 / suggestion_budget_per_week / k_factor / decay / question_threshold ...

-- ---------- 12. AI ----------
CREATE TABLE ai_providers (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  kind          TEXT NOT NULL DEFAULT 'openai_compatible'
                CHECK (kind IN ('openai_compatible','deepseek','ollama')),
  base_url      TEXT NOT NULL,
  default_model TEXT NOT NULL,
  params_json   TEXT,
  key_ref       TEXT,                  -- 'dpapi:ai.key' 或 NULL（本地模型）
  is_default    INTEGER NOT NULL DEFAULT 0,
  status        TEXT NOT NULL DEFAULT 'unconfigured'
                CHECK (status IN ('unconfigured','ok','error','disabled')),
  last_tested_at TEXT,
  created_at    TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE data_grants (
  id            TEXT PRIMARY KEY,
  teacher_id    TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  purpose       TEXT NOT NULL,         -- lesson_draft / class_stats / student_analysis
  level         TEXT NOT NULL CHECK (level IN ('L0','L1','L2')),
  scope_json    TEXT NOT NULL,
  payload_hash  TEXT,
  include_names INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL,
  expires_at    TEXT NOT NULL,
  used_at       TEXT,
  revoked_at    TEXT
) STRICT;
CREATE INDEX idx_dg_teacher ON data_grants(teacher_id, created_at DESC);

CREATE TABLE ai_requests (
  id            TEXT PRIMARY KEY,
  teacher_id    TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  provider_id   TEXT REFERENCES ai_providers(id) ON DELETE SET NULL,
  model         TEXT NOT NULL,
  purpose       TEXT NOT NULL,
  grant_id      TEXT REFERENCES data_grants(id) ON DELETE SET NULL,
  prompt_hash   TEXT,
  tokens_in     INTEGER,
  tokens_out    INTEGER,
  status        TEXT NOT NULL CHECK (status IN ('ok','cancelled','error','timeout')),
  error_code    TEXT,
  created_at    TEXT NOT NULL
) STRICT;

-- ---------- 13. 扩展包 ----------
CREATE TABLE packs (
  id                 TEXT PRIMARY KEY,   -- 反向域名，如 cn.zhishi.chem.junior
  name               TEXT NOT NULL,
  version            TEXT NOT NULL,
  kind               TEXT NOT NULL CHECK (kind IN ('resource','feature','declarative')),
  core_compat        TEXT NOT NULL,      -- semver range
  data_schema_version INTEGER NOT NULL DEFAULT 0,
  status             TEXT NOT NULL DEFAULT 'enabled'
                     CHECK (status IN ('enabled','disabled','orphan')),
  manifest_hash      TEXT NOT NULL,
  signature_verified INTEGER NOT NULL DEFAULT 0,
  installed_at       TEXT NOT NULL,
  updated_at         TEXT NOT NULL
) STRICT;

CREATE TABLE pack_migrations (
  pack_id    TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
  version    INTEGER NOT NULL,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at TEXT NOT NULL,
  PRIMARY KEY (pack_id, version)
) STRICT;

-- ---------- 14. 附件 / 审计 / 撤销 / 备份 / 分享 / 自定义字段 ----------
CREATE TABLE attachments (
  id         TEXT PRIMARY KEY,
  sha256     TEXT NOT NULL UNIQUE,     -- 内容寻址，去重
  file_name  TEXT NOT NULL,
  mime       TEXT,
  size_bytes INTEGER NOT NULL,
  enc        TEXT NOT NULL DEFAULT 'aes-gcm' CHECK (enc IN ('aes-gcm','none')),
  created_at TEXT NOT NULL,
  deleted_at TEXT
) STRICT;

CREATE TABLE attachment_links (
  id            TEXT PRIMARY KEY,
  attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
  link_type     TEXT NOT NULL CHECK (link_type IN
                ('lesson','lesson_version','open_lesson','open_lesson_material','material',
                 'admin_task','admin_material','observation','teacher_log','student','other')),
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
  object_ref_hash  TEXT,             -- 学生等对象只存哈希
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
  undone_at   TEXT
) STRICT;
CREATE INDEX idx_undo_op ON undo_snapshots(op_id);

CREATE TABLE backups (
  id          TEXT PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('auto','manual','external','pre_upgrade','pre_restore')),
  path        TEXT NOT NULL,
  size_bytes  INTEGER,
  sha256      TEXT,
  schema_version INTEGER,
  created_at  TEXT NOT NULL,
  verified_at TEXT,
  note        TEXT
) STRICT;

CREATE TABLE share_grants (
  id            TEXT PRIMARY KEY,
  grantor_teacher_id TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  grantee_type  TEXT NOT NULL CHECK (grantee_type IN ('teacher','group','school')),
  grantee_id    TEXT NOT NULL,
  resource_type TEXT NOT NULL CHECK (resource_type IN ('open_lesson','lesson','material','report')),
  resource_id   TEXT NOT NULL,
  actions       TEXT NOT NULL,      -- 'read' / 'read,copy'
  created_at    TEXT NOT NULL,
  expires_at    TEXT,
  revoked_at    TEXT
) STRICT;
CREATE INDEX idx_sg_resource ON share_grants(resource_type, resource_id);

CREATE TABLE custom_fields (
  id           TEXT PRIMARY KEY,
  entity       TEXT NOT NULL CHECK (entity IN ('student','class','lesson','open_lesson')),
  field_key    TEXT NOT NULL,
  label        TEXT NOT NULL,
  type         TEXT NOT NULL CHECK (type IN ('text','number','date')),
  created_at   TEXT NOT NULL,
  UNIQUE (entity, field_key)
) STRICT;

-- ---------- 15. updated_at 触发器（示例：核心表） ----------
CREATE TRIGGER trg_teachers_updated AFTER UPDATE ON teachers
FOR EACH ROW WHEN NEW.updated_at = OLD.updated_at
BEGIN
  UPDATE teachers SET updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = NEW.id;
END;
-- 其余表同构（迁移脚本中逐个生成），此处省略重复内容

-- ---------- 16. 延迟外键（SQLite 不支持 ALTER ADD CONSTRAINT，改用触发器近似） ----------
CREATE TRIGGER trg_lessons_current_version AFTER UPDATE OF current_version_id ON lessons
FOR EACH ROW WHEN NEW.current_version_id IS NOT NULL
BEGIN
  SELECT CASE WHEN NOT EXISTS (
    SELECT 1 FROM lesson_versions WHERE id = NEW.current_version_id AND lesson_id = NEW.id
  ) THEN RAISE(ABORT, 'current_version_id must belong to the same lesson') END;
END;

CREATE TRIGGER trg_owner_immutable_open_lesson BEFORE UPDATE OF owner_teacher_id ON open_lessons
FOR EACH ROW WHEN NEW.owner_teacher_id <> OLD.owner_teacher_id
BEGIN
  SELECT RAISE(ABORT, 'owner_teacher_id is immutable');
END;

-- ---------- 17. 常用视图 ----------
CREATE VIEW v_student_current_class AS
SELECT s.id AS student_id, s.name, h.class_id, h.semester_id, h.enrolled_on
FROM students s
JOIN student_class_history h ON h.student_id = s.id AND h.left_on IS NULL
WHERE s.deleted_at IS NULL;

CREATE VIEW v_class_head_teacher AS
SELECT ta.class_id, ta.semester_id, t.id AS teacher_id, t.name AS teacher_name, ta.role
FROM teacher_assignments ta
JOIN teachers t ON t.id = ta.teacher_id
WHERE ta.role IN ('homeroom','assistant_homeroom') AND ta.status <> 'ended';
