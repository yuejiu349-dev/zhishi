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
