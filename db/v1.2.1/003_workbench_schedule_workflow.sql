-- =============================================================
-- 知师 ZHISHI · 迁移 V003（MVP 0.4：今日工作台 / 课程表 / 课程工作流）
-- 用途：给已有 V2 库升级；新装用户跑 V001 后按顺序应用 002/003
-- -------------------------------------------------------------
-- 本次变更（4 张新表 + 3 张扩展，全部只增不改不删）：
--   1. schedule_occurrences 课程安排实例（基础周课表 + 特殊日期统一为一行）
--   2. schedule_adjustments 调课/代课/停课/补课登记（审计式，不改原行）
--   3. quick_notes 随手记录（inbox → 归属转换）
--   4. lesson_workflows 课前/课中/课后工作流（append-only 快照式）
--   5. lessons 增加 is_template（复用母案标记）
--   6. textbooks 增加 is_archived（停用≠删除）
--   7. admin_tasks 增加 source_ref（来源课程/工作流引用）
-- 设计要点：
--   * schedule_occurrences 用 (semester_id, date, slot) 唯一——基础周课表
--     展开成"每个上课日的实例行"，调课/代课/停课以 override 行表达，
--     不破坏基础安排的历史。
--   * lesson_workflows 每阶段一行快照（stage + lesson_id + occurrence_id），
--     编辑即新版本（workflow_version 递增），历史授课记录永不覆盖。
-- 执行约定：整个脚本单事务；失败整体回滚。回滚方案：按 schema_migrations
--   删除 version=3 记录并 DROP 四张新表 + DROP 新增列（SQLite 3.35+ 支持 DROP COLUMN）。
-- =============================================================

PRAGMA foreign_keys = OFF;
BEGIN IMMEDIATE;

-- ---------- 1. 课程安排实例（基础周课表 + 特殊日期统一模型） ----------
CREATE TABLE schedule_occurrences (
  id              TEXT PRIMARY KEY,
  semester_id     TEXT NOT NULL REFERENCES semesters(id) ON DELETE CASCADE,
  class_id        TEXT REFERENCES classes(id) ON DELETE SET NULL,
  subject_id      TEXT REFERENCES subjects(id) ON DELETE RESTRICT,
  teacher_id      TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  lesson_id       TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  occurrence_date TEXT NOT NULL,            -- 该节课真实发生的日期 YYYY-MM-DD
  slot            INTEGER NOT NULL CHECK (slot BETWEEN 1 AND 12),  -- 节次
  start_time      TEXT,                     -- '08:00'（可选，教师可后补）
  end_time        TEXT,
  room            TEXT,                     -- 教室（可被临时更换）
  is_recurring    INTEGER NOT NULL DEFAULT 0 CHECK (is_recurring IN (0,1)),
  weekday         INTEGER CHECK (weekday BETWEEN 1 AND 7),  -- 基础周课表的星期
  status          TEXT NOT NULL DEFAULT 'scheduled'
                  CHECK (status IN ('scheduled','ready','ongoing','done','cancelled')),
  notes           TEXT,
  row_version     INTEGER NOT NULL DEFAULT 1,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL,
  deleted_at      TEXT,
  CHECK ((is_recurring = 1 AND weekday IS NOT NULL) OR (is_recurring = 0))
) STRICT;
CREATE INDEX idx_so_date    ON schedule_occurrences(occurrence_date, slot) WHERE deleted_at IS NULL;
CREATE INDEX idx_so_semester ON schedule_occurrences(semester_id, class_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_so_lesson  ON schedule_occurrences(lesson_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_so_teacher ON schedule_occurrences(teacher_id, occurrence_date) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX uq_so_slot ON schedule_occurrences(semester_id, occurrence_date, slot)
  WHERE deleted_at IS NULL AND status <> 'cancelled';

-- ---------- 2. 调课 / 代课 / 停课 / 补课 / 换教室登记（审计式） ----------
CREATE TABLE schedule_adjustments (
  id                TEXT PRIMARY KEY,
  occurrence_id     TEXT NOT NULL REFERENCES schedule_occurrences(id) ON DELETE CASCADE,
  adjustment_kind   TEXT NOT NULL
                    CHECK (adjustment_kind IN ('reschedule','substitute','cancel','makeup','room_change')),
  target_date       TEXT,                   -- reschedule/makeup：新日期
  target_slot       INTEGER CHECK (target_slot BETWEEN 1 AND 12),
  substitute_teacher_id TEXT REFERENCES teachers(id) ON DELETE SET NULL,
  new_room          TEXT,
  reason            TEXT NOT NULL CHECK (length(trim(reason)) >= 2),
  applied_at        TEXT NOT NULL,
  applied_by        TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  reverted_at       TEXT
) STRICT;
CREATE INDEX idx_sa_occurrence ON schedule_adjustments(occurrence_id, applied_at DESC);

-- ---------- 3. 随手记录 ----------
CREATE TABLE quick_notes (
  id             TEXT PRIMARY KEY,
  teacher_id     TEXT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
  content        TEXT NOT NULL CHECK (length(trim(content)) > 0),
  category       TEXT NOT NULL DEFAULT 'inbox'
                 CHECK (category IN ('inbox','class_observation','student_note','idea','todo','teaching')),
  occurred_at    TEXT NOT NULL,
  class_id       TEXT REFERENCES classes(id) ON DELETE SET NULL,
  student_id     TEXT REFERENCES students(id) ON DELETE SET NULL,
  lesson_id      TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  occurrence_id  TEXT REFERENCES schedule_occurrences(id) ON DELETE SET NULL,
  task_id        TEXT REFERENCES admin_tasks(id) ON DELETE SET NULL,
  row_version    INTEGER NOT NULL DEFAULT 1,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL,
  deleted_at     TEXT
) STRICT;
CREATE INDEX idx_qn_time   ON quick_notes(teacher_id, occurred_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX idx_qn_lesson ON quick_notes(lesson_id) WHERE deleted_at IS NULL;

-- ---------- 4. 单节课工作流（课前/课中/课后，快照式 append） ----------
CREATE TABLE lesson_workflows (
  id                 TEXT PRIMARY KEY,
  occurrence_id      TEXT NOT NULL REFERENCES schedule_occurrences(id) ON DELETE CASCADE,
  lesson_id          TEXT REFERENCES lessons(id) ON DELETE SET NULL,
  stage              TEXT NOT NULL CHECK (stage IN ('pre','during','post')),
  workflow_version   INTEGER NOT NULL DEFAULT 1,
  content_json       TEXT NOT NULL,
  captured_at        TEXT NOT NULL,
  captured_by        TEXT NOT NULL REFERENCES teachers(id) ON DELETE RESTRICT,
  UNIQUE (occurrence_id, stage, workflow_version)
) STRICT;
CREATE INDEX idx_lw_occurrence ON lesson_workflows(occurrence_id, stage);

-- ---------- 5. lessons：复用母案标记 ----------
ALTER TABLE lessons ADD COLUMN is_template INTEGER NOT NULL DEFAULT 0 CHECK (is_template IN (0,1));

-- ---------- 6. textbooks：停用 ≠ 删除 ----------
ALTER TABLE textbooks ADD COLUMN is_archived INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0,1));

-- ---------- 7. admin_tasks：任务来源引用 ----------
ALTER TABLE admin_tasks ADD COLUMN source_ref TEXT;

-- ---------- 8. 版本记录 ----------
UPDATE app_meta SET value = '3', updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE key = 'schema_version';
INSERT INTO schema_migrations (version, name, checksum, applied_at)
VALUES (3, '003_workbench_schedule_workflow', 'sha256-recorded-by-runner', strftime('%Y-%m-%dT%H:%M:%SZ','now'));

COMMIT;
PRAGMA foreign_keys = ON;
