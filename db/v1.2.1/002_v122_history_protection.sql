-- =============================================================
-- 知师 ZHISHI · 迁移 V002（V1.2.1 → V1.2.2）
-- 用途：给**已经用 v1.2.1 的 001_init_p0.sql 建过库**的开发机升级
-- 新装用户：直接跑 V001 即可，V001 已包含本文件全部变更
-- -------------------------------------------------------------
-- 本次变更（6 项）：
--   1. lessons / teaching_materials / open_lessons 的 owner_teacher_id
--      → author_teacher_id（语义是"作者"，不是"数据空间所有者"）
--   2. 对应索引与不可变触发器改名
--   3. teaching_assignments / class_management_roles 增加
--      voided_at / void_reason（作废机制，纠错不改历史）
--   4. 唯一索引增加 voided_at IS NULL 条件（作废后允许重建）
--   5. 新增 maintenance_windows（唯一放行物理清理的受控通道）
--   6. 新增 6 个历史保护触发器
-- -------------------------------------------------------------
-- 执行约定：
--   * 执行前必须已有可用备份（应用层负责，本脚本不代替备份）
--   * 整个脚本应在单一事务中执行；任一语句失败即回滚
--   * SQLite 的 ALTER TABLE ADD COLUMN 不支持带 CHECK，
--     因此 void_reason 的必填性由触发器补足（见 6.b）
-- -------------------------------------------------------------
-- ⚠ 状态：**未实测**。本次修订直接就地升级了 V001，未保留 v1.2.1 库快照。
--   首次正式发布前必须补测：用 v1.2.1 安装包造库 → 跑本脚本 → 跑
--   test_invariants.py 全绿，方可认为 002 可信。
-- =============================================================

PRAGMA foreign_keys = OFF;   -- 重建索引期间避免中间态误判
BEGIN;

-- ---------- 1. 列改名 ----------
ALTER TABLE lessons            RENAME COLUMN owner_teacher_id TO author_teacher_id;
ALTER TABLE teaching_materials RENAME COLUMN owner_teacher_id TO author_teacher_id;
ALTER TABLE open_lessons       RENAME COLUMN owner_teacher_id TO author_teacher_id;

-- ---------- 2. 索引与触发器改名（SQLite 不支持重命名，只能重建） ----------
DROP INDEX IF EXISTS idx_lessons_owner;
CREATE INDEX idx_lessons_author ON lessons(author_teacher_id, lesson_date DESC) WHERE deleted_at IS NULL;

DROP INDEX IF EXISTS idx_materials_owner;
CREATE INDEX idx_materials_author ON teaching_materials(author_teacher_id, created_at DESC);

DROP INDEX IF EXISTS idx_ol_owner;
CREATE INDEX idx_ol_author ON open_lessons(author_teacher_id, lesson_date DESC) WHERE deleted_at IS NULL;

DROP TRIGGER IF EXISTS trg_ol_owner_immutable;
DROP TRIGGER IF EXISTS trg_lessons_owner_immutable;

-- ---------- 3. 作废列 ----------
ALTER TABLE teaching_assignments   ADD COLUMN voided_at   TEXT;
ALTER TABLE teaching_assignments   ADD COLUMN void_reason TEXT;
ALTER TABLE class_management_roles ADD COLUMN voided_at   TEXT;
ALTER TABLE class_management_roles ADD COLUMN void_reason TEXT;

-- ---------- 4. 唯一索引：作废行不占用唯一槽位 ----------
DROP INDEX IF EXISTS uq_tas_active;
CREATE UNIQUE INDEX uq_tas_active
  ON teaching_assignments(teacher_id, class_id, subject_id, semester_id)
  WHERE status <> 'ended' AND voided_at IS NULL;

DROP INDEX IF EXISTS uq_cmr_homeroom;
CREATE UNIQUE INDEX uq_cmr_homeroom
  ON class_management_roles(class_id, semester_id)
  WHERE role = 'homeroom' AND status <> 'ended' AND voided_at IS NULL;

-- ---------- 5. 受控维护窗口 ----------
CREATE TABLE IF NOT EXISTS maintenance_windows (
  id           TEXT PRIMARY KEY,
  target_table TEXT NOT NULL,
  reason       TEXT NOT NULL,
  requested_by TEXT,
  opened_at    TEXT NOT NULL,
  expires_at   TEXT NOT NULL,
  CHECK (length(trim(reason)) >= 8),
  CHECK (datetime(expires_at) > datetime(opened_at))
) STRICT;
CREATE INDEX IF NOT EXISTS idx_mw_target ON maintenance_windows(target_table, expires_at);

-- ---------- 6.a 作者不可变（重建） ----------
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

-- ---------- 6.b 作废原因必填（补 ADD COLUMN 无法带 CHECK 的缺口） ----------
CREATE TRIGGER trg_tas_void_reason_required
BEFORE UPDATE OF voided_at, void_reason ON teaching_assignments
FOR EACH ROW WHEN NEW.voided_at IS NOT NULL
  AND (NEW.void_reason IS NULL OR length(trim(NEW.void_reason)) < 4)
BEGIN
  SELECT RAISE(ABORT, '作废必须写明原因（>=4 字）');
END;

CREATE TRIGGER trg_cmr_void_reason_required
BEFORE UPDATE OF voided_at, void_reason ON class_management_roles
FOR EACH ROW WHEN NEW.voided_at IS NOT NULL
  AND (NEW.void_reason IS NULL OR length(trim(NEW.void_reason)) < 4)
BEGIN
  SELECT RAISE(ABORT, '作废必须写明原因（>=4 字）');
END;

-- ---------- 6.c 历史保护 ----------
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

-- ---------- 7. 记录迁移 ----------
UPDATE app_meta SET value = '1.2.2', updated_at = '2026-11-25T00:00:00Z' WHERE key = 'schema_version';
INSERT INTO schema_migrations (version, name, checksum, applied_at)
VALUES (2, '002_v122_history_protection', 'sha256-of-this-file', '2026-11-25T00:00:00Z');

COMMIT;
PRAGMA foreign_keys = ON;
