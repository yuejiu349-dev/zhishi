-- =============================================================
-- 知师 ZHISHI · 迁移 V004（个人中心 / 多教师档案 / 本地密码）
-- 用途：给已有 V3 库升级；新装用户跑 V001 后按顺序应用 002/003/004
-- -------------------------------------------------------------
-- 本次变更（0 张新表，5 张扩展，全部只增不改不删）：
--   1. teachers     +9 列：头像、教龄、任教年级、职务、简介、密码哈希、密码算法、
--                    密码更新时间、启动锁开关
--   2. classes / students / textbooks / ai_providers 各 +owner_teacher_id
--      —— 这四张表原本无教师归属，是全校共享表；多档案下必须按归属隔离。
--   3. 旧数据回填：全部归入当前 app_meta.self_teacher_id（即升级前的那位教师）。
--                    学生优先按最近一次班级归属推导，推导不出再兜底当前教师。
-- 设计要点：
--   * owner 列允许 NULL：升级路径里不因外键失败而阻断；运行时所有写入都必须带 owner。
--   * 密码用 Argon2id PHC 串存 password_hash；password_algo 记录算法名以便将来轮换。
--     登录密码与数据库密钥完全分离（库密钥仍由 keystore/DPAPI 派生）。
--   * 任教班级不落列：由 teaching_assignments / class_management_roles 派生，单一事实来源。
-- 执行约定：整个脚本单事务；失败整体回滚。回滚方案：用升级前快照整库替换
--   （Db::open_with_backup 自动落在 backups/pre_upgrade/），或按 schema_migrations
--   删除 version=4 记录并 DROP 新增列（SQLite 3.35+ 支持 DROP COLUMN）。
-- =============================================================

PRAGMA foreign_keys = OFF;
BEGIN IMMEDIATE;

-- ---------- 1. teachers：个人资料 + 本地密码 ----------
ALTER TABLE teachers ADD COLUMN avatar_attachment_id TEXT;     -- 软引用 attachments(id)，不做外键以免附件清理被阻塞
ALTER TABLE teachers ADD COLUMN teaching_years      INTEGER CHECK (teaching_years IS NULL OR teaching_years >= 0);
ALTER TABLE teachers ADD COLUMN grade_scope         TEXT;      -- 任教年级，自由文本（可多值，如"初三"）
ALTER TABLE teachers ADD COLUMN duty                TEXT;      -- 职务及兼任工作
ALTER TABLE teachers ADD COLUMN bio                 TEXT;      -- 个人简介
ALTER TABLE teachers ADD COLUMN password_hash       TEXT;      -- Argon2id PHC 串；NULL = 未设密码
ALTER TABLE teachers ADD COLUMN password_algo       TEXT;      -- 'argon2id'
ALTER TABLE teachers ADD COLUMN password_updated_at TEXT;
ALTER TABLE teachers ADD COLUMN startup_lock        INTEGER NOT NULL DEFAULT 0 CHECK (startup_lock IN (0,1));

-- ---------- 2. 四张共享表加教师归属 ----------
ALTER TABLE classes      ADD COLUMN owner_teacher_id TEXT REFERENCES teachers(id) ON DELETE RESTRICT;
ALTER TABLE students     ADD COLUMN owner_teacher_id TEXT REFERENCES teachers(id) ON DELETE RESTRICT;
ALTER TABLE textbooks    ADD COLUMN owner_teacher_id TEXT REFERENCES teachers(id) ON DELETE RESTRICT;
ALTER TABLE ai_providers ADD COLUMN owner_teacher_id TEXT REFERENCES teachers(id) ON DELETE RESTRICT;

CREATE INDEX idx_classes_owner      ON classes(owner_teacher_id)      WHERE deleted_at IS NULL;
CREATE INDEX idx_students_owner     ON students(owner_teacher_id)     WHERE deleted_at IS NULL;
CREATE INDEX idx_textbooks_owner    ON textbooks(owner_teacher_id);
CREATE INDEX idx_ai_providers_owner ON ai_providers(owner_teacher_id);

-- ---------- 3. 旧数据回填：全部归入升级前的当前教师 ----------
UPDATE classes      SET owner_teacher_id = (SELECT value FROM app_meta WHERE key='self_teacher_id') WHERE owner_teacher_id IS NULL;
UPDATE textbooks    SET owner_teacher_id = (SELECT value FROM app_meta WHERE key='self_teacher_id') WHERE owner_teacher_id IS NULL;
UPDATE ai_providers SET owner_teacher_id = (SELECT value FROM app_meta WHERE key='self_teacher_id') WHERE owner_teacher_id IS NULL;
UPDATE students SET owner_teacher_id = COALESCE(
  (SELECT c.owner_teacher_id
     FROM student_class_history h JOIN classes c ON c.id = h.class_id
    WHERE h.student_id = students.id
    ORDER BY h.enrolled_on DESC, h.id DESC LIMIT 1),
  (SELECT value FROM app_meta WHERE key='self_teacher_id'))
WHERE owner_teacher_id IS NULL;

-- ---------- 4. 版本记录 ----------
UPDATE app_meta SET value = '4', updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE key = 'schema_version';
INSERT INTO schema_migrations (version, name, checksum, applied_at)
VALUES (4, '004_profile_multi_teacher', 'sha256-recorded-by-runner', strftime('%Y-%m-%dT%H:%M:%SZ','now'));

COMMIT;
PRAGMA foreign_keys = ON;
