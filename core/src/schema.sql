-- 知师 ZHISHI 全新工程 · 001 初始 schema（SQLCipher 加密库）
-- 约定：id 为文本主键（前缀_随机十六进制）；时间戳为 Unix 秒；日期为 YYYY-MM-DD；软删用 deleted_at。

CREATE TABLE IF NOT EXISTS app_meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS secrets (
  ref TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS teachers (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  employee_no TEXT,
  phone TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS academic_years (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  start_date TEXT NOT NULL,
  end_date TEXT NOT NULL,
  is_current INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS semesters (
  id TEXT PRIMARY KEY,
  academic_year_id TEXT NOT NULL REFERENCES academic_years(id),
  name TEXT NOT NULL,
  start_date TEXT NOT NULL,
  end_date TEXT NOT NULL,
  is_current INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS subjects (
  id TEXT PRIMARY KEY,
  code TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  stage TEXT NOT NULL DEFAULT 'any',
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS classes (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  grade TEXT,
  academic_year_id TEXT REFERENCES academic_years(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS students (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  student_no TEXT,
  gender TEXT,
  guardian_name TEXT,
  guardian_phone TEXT,
  note TEXT,
  status TEXT NOT NULL DEFAULT 'active',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS student_class_history (
  id TEXT PRIMARY KEY,
  student_id TEXT NOT NULL REFERENCES students(id),
  class_id TEXT NOT NULL REFERENCES classes(id),
  start_date TEXT NOT NULL,
  end_date TEXT,
  reason TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sch_student ON student_class_history(student_id);
CREATE INDEX IF NOT EXISTS idx_sch_class ON student_class_history(class_id);

CREATE TABLE IF NOT EXISTS teaching_assignments (
  id TEXT PRIMARY KEY,
  teacher_id TEXT NOT NULL REFERENCES teachers(id),
  class_id TEXT NOT NULL REFERENCES classes(id),
  subject_id TEXT REFERENCES subjects(id),
  semester_id TEXT REFERENCES semesters(id),
  role TEXT NOT NULL DEFAULT 'subject' CHECK (role IN ('subject','head')),
  start_date TEXT,
  end_date TEXT,
  status TEXT NOT NULL DEFAULT 'active',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS textbooks (
  id TEXT PRIMARY KEY,
  subject_id TEXT REFERENCES subjects(id),
  name TEXT NOT NULL,
  edition TEXT,
  grade TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS chapters (
  id TEXT PRIMARY KEY,
  textbook_id TEXT NOT NULL REFERENCES textbooks(id),
  parent_id TEXT REFERENCES chapters(id),
  seq INTEGER NOT NULL DEFAULT 0,
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_chapters_textbook ON chapters(textbook_id, parent_id, seq);

CREATE TABLE IF NOT EXISTS lesson_templates (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  subject_id TEXT REFERENCES subjects(id),
  structure_json TEXT NOT NULL DEFAULT '[]',
  is_builtin INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS lessons (
  id TEXT PRIMARY KEY,
  author_teacher_id TEXT REFERENCES teachers(id),
  title TEXT NOT NULL,
  subject_id TEXT REFERENCES subjects(id),
  textbook_id TEXT REFERENCES textbooks(id),
  chapter_id TEXT REFERENCES chapters(id),
  template_id TEXT REFERENCES lesson_templates(id),
  current_version_id TEXT,
  status TEXT NOT NULL DEFAULT 'active',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS lesson_versions (
  id TEXT PRIMARY KEY,
  lesson_id TEXT NOT NULL REFERENCES lessons(id),
  version_no INTEGER NOT NULL,
  source TEXT NOT NULL DEFAULT 'edit',
  parent_version_id TEXT,
  title TEXT NOT NULL,
  content_json TEXT NOT NULL DEFAULT '[]',
  note TEXT,
  created_at INTEGER NOT NULL,
  UNIQUE (lesson_id, version_no)
);

CREATE TABLE IF NOT EXISTS teaching_materials (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'file',
  attachment_id TEXT REFERENCES attachments(id),
  url TEXT,
  subject_id TEXT REFERENCES subjects(id),
  note TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS schedule_rules (
  id TEXT PRIMARY KEY,
  semester_id TEXT NOT NULL REFERENCES semesters(id),
  assignment_id TEXT NOT NULL REFERENCES teaching_assignments(id),
  weekday INTEGER NOT NULL CHECK (weekday BETWEEN 1 AND 7),
  period_no INTEGER NOT NULL DEFAULT 1,
  start_time TEXT NOT NULL,
  end_time TEXT NOT NULL,
  room TEXT,
  lesson_id TEXT REFERENCES lessons(id),
  chapter_id TEXT REFERENCES chapters(id),
  span_periods INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_rules_semester ON schedule_rules(semester_id, weekday);

CREATE TABLE IF NOT EXISTS schedule_overrides (
  id TEXT PRIMARY KEY,
  rule_id TEXT REFERENCES schedule_rules(id),
  date TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('swap','substitute','cancel','makeup','double','room','exam','activity','extra')),
  new_date TEXT,
  new_start_time TEXT,
  new_end_time TEXT,
  substitute_assignment_id TEXT REFERENCES teaching_assignments(id),
  room TEXT,
  note TEXT,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_overrides_date ON schedule_overrides(date);

CREATE TABLE IF NOT EXISTS class_sessions (
  id TEXT PRIMARY KEY,
  rule_id TEXT REFERENCES schedule_rules(id),
  override_id TEXT REFERENCES schedule_overrides(id),
  semester_id TEXT REFERENCES semesters(id),
  assignment_id TEXT NOT NULL REFERENCES teaching_assignments(id),
  class_id TEXT NOT NULL REFERENCES classes(id),
  subject_id TEXT REFERENCES subjects(id),
  date TEXT NOT NULL,
  period_no INTEGER NOT NULL DEFAULT 1,
  start_time TEXT NOT NULL,
  end_time TEXT NOT NULL,
  room TEXT,
  lesson_id TEXT REFERENCES lessons(id),
  lesson_version_id TEXT REFERENCES lesson_versions(id),
  status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned','taught','cancelled')),
  prep_status TEXT NOT NULL DEFAULT 'none' CHECK (prep_status IN ('none','preparing','prepared')),
  prep_note TEXT,
  taught_content TEXT,
  unfinished TEXT,
  reflection TEXT,
  next_adjustments TEXT,
  observation TEXT,
  homework TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (rule_id, date)
);
CREATE INDEX IF NOT EXISTS idx_sessions_date ON class_sessions(date);
CREATE INDEX IF NOT EXISTS idx_sessions_class_subject ON class_sessions(class_id, subject_id, date);

CREATE TABLE IF NOT EXISTS session_materials (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES class_sessions(id),
  material_id TEXT NOT NULL REFERENCES teaching_materials(id),
  created_at INTEGER NOT NULL,
  UNIQUE (session_id, material_id)
);

CREATE TABLE IF NOT EXISTS work_tasks (
  id TEXT PRIMARY KEY,
  teacher_id TEXT REFERENCES teachers(id),
  category TEXT NOT NULL CHECK (category IN ('prep','teaching','classwork','admin')),
  title TEXT NOT NULL,
  detail TEXT,
  source TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual','schedule_auto','admin')),
  source_ref TEXT,
  session_id TEXT REFERENCES class_sessions(id),
  lesson_id TEXT REFERENCES lessons(id),
  due_at TEXT,
  priority INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  done_at INTEGER,
  deleted_at INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_work_tasks_prep_unique
  ON work_tasks(session_id) WHERE source = 'schedule_auto' AND session_id IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_work_tasks_due ON work_tasks(due_at, status);

CREATE TABLE IF NOT EXISTS quick_notes (
  id TEXT PRIMARY KEY,
  teacher_id TEXT REFERENCES teachers(id),
  content TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'inbox' CHECK (status IN ('inbox','filed')),
  filed_task_id TEXT REFERENCES work_tasks(id),
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS attachments (
  id TEXT PRIMARY KEY,
  sha256 TEXT NOT NULL UNIQUE,
  file_name TEXT NOT NULL,
  mime TEXT,
  size_bytes INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS attachment_links (
  id TEXT PRIMARY KEY,
  attachment_id TEXT NOT NULL REFERENCES attachments(id),
  link_type TEXT NOT NULL,
  link_id TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE (attachment_id, link_type, link_id)
);

CREATE TABLE IF NOT EXISTS ai_providers (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'openai_compatible',
  base_url TEXT NOT NULL,
  default_model TEXT NOT NULL,
  key_ref TEXT,
  is_default INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'untested',
  last_tested_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE IF NOT EXISTS data_grants (
  id TEXT PRIMARY KEY,
  teacher_id TEXT REFERENCES teachers(id),
  purpose TEXT NOT NULL,
  payload_hash TEXT NOT NULL,
  include_names INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  used_at INTEGER,
  revoked_at INTEGER
);

CREATE TABLE IF NOT EXISTS ai_requests (
  id TEXT PRIMARY KEY,
  teacher_id TEXT REFERENCES teachers(id),
  provider_id TEXT REFERENCES ai_providers(id),
  model TEXT,
  purpose TEXT,
  grant_id TEXT REFERENCES data_grants(id),
  prompt_hash TEXT,
  tokens_in INTEGER,
  tokens_out INTEGER,
  status TEXT NOT NULL,
  error_code TEXT,
  created_at INTEGER NOT NULL
);
