//! 基础数据：教师 / 学年学期 / 学科 / 班级 / 学生 / 任教关系
use crate::{new_id, now_ts, Core, CoreError, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Teacher {
    pub id: String,
    pub name: String,
    pub employee_no: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcademicYear {
    pub id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Semester {
    pub id: String,
    pub academic_year_id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subject {
    pub id: String,
    pub code: String,
    pub name: String,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolClass {
    pub id: String,
    pub name: String,
    pub grade: Option<String>,
    pub academic_year_id: Option<String>,
    pub student_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Student {
    pub id: String,
    pub name: String,
    pub student_no: Option<String>,
    pub gender: Option<String>,
    pub guardian_name: Option<String>,
    pub guardian_phone: Option<String>,
    pub note: Option<String>,
    pub status: String,
    pub current_class_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassHistoryEntry {
    pub id: String,
    pub student_id: String,
    pub class_id: String,
    pub class_name: Option<String>,
    pub start_date: String,
    pub end_date: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub id: String,
    pub teacher_id: String,
    pub class_id: String,
    pub class_name: Option<String>,
    pub subject_id: Option<String>,
    pub subject_name: Option<String>,
    pub semester_id: Option<String>,
    pub role: String,
    pub status: String,
}

impl Core {
    // ---------- 教师 ----------
    pub fn create_teacher(&self, name: &str, employee_no: Option<&str>, phone: Option<&str>) -> Result<Teacher> {
        if name.trim().is_empty() {
            return Err(CoreError::validation("教师姓名不能为空"));
        }
        let id = new_id("tea");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO teachers (id, name, employee_no, phone, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
            params![id, name.trim(), employee_no, phone, now],
        )?;
        Ok(Teacher { id, name: name.trim().to_string(), employee_no: employee_no.map(str::to_string), phone: phone.map(str::to_string) })
    }

    pub fn list_teachers(&self) -> Result<Vec<Teacher>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, employee_no, phone FROM teachers WHERE deleted_at IS NULL ORDER BY created_at",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Teacher { id: r.get(0)?, name: r.get(1)?, employee_no: r.get(2)?, phone: r.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn current_teacher(&self) -> Result<Option<Teacher>> {
        Ok(self.list_teachers()?.into_iter().next())
    }

    // ---------- 学年 / 学期 ----------
    pub fn create_academic_year(&self, name: &str, start_date: &str, end_date: &str, term1_end: &str, term2_start: &str) -> Result<AcademicYear> {
        let id = new_id("yr");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE academic_years SET is_current = 0", [])?;
        conn.execute("UPDATE semesters SET is_current = 0", [])?;
        conn.execute(
            "INSERT INTO academic_years (id, name, start_date, end_date, is_current, created_at) VALUES (?1,?2,?3,?4,1,?5)",
            params![id, name, start_date, end_date, now],
        )?;
        let s1 = new_id("sem");
        let s2 = new_id("sem");
        conn.execute(
            "INSERT INTO semesters (id, academic_year_id, name, start_date, end_date, is_current, created_at) VALUES (?1,?2,'第一学期',?3,?4,1,?5)",
            params![s1, id, start_date, term1_end, now],
        )?;
        conn.execute(
            "INSERT INTO semesters (id, academic_year_id, name, start_date, end_date, is_current, created_at) VALUES (?1,?2,'第二学期',?3,?4,0,?5)",
            params![s2, id, term2_start, end_date, now],
        )?;
        Ok(AcademicYear { id, name: name.to_string(), start_date: start_date.to_string(), end_date: end_date.to_string(), is_current: true })
    }

    pub fn list_semesters(&self) -> Result<Vec<Semester>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, academic_year_id, name, start_date, end_date, is_current FROM semesters ORDER BY start_date",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Semester {
                id: r.get(0)?, academic_year_id: r.get(1)?, name: r.get(2)?,
                start_date: r.get(3)?, end_date: r.get(4)?, is_current: r.get::<_, i64>(5)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn current_semester(&self) -> Result<Option<Semester>> {
        Ok(self.list_semesters()?.into_iter().find(|s| s.is_current))
    }

    // ---------- 学科 ----------
    pub fn create_subject(&self, code: &str, name: &str, stage: &str) -> Result<Subject> {
        let id = new_id("sub");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO subjects (id, code, name, stage, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![id, code, name, stage, now_ts()],
        )?;
        Ok(Subject { id, code: code.to_string(), name: name.to_string(), stage: stage.to_string() })
    }

    pub fn list_subjects(&self) -> Result<Vec<Subject>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, code, name, stage FROM subjects ORDER BY code")?;
        let rows = stmt.query_map([], |r| {
            Ok(Subject { id: r.get(0)?, code: r.get(1)?, name: r.get(2)?, stage: r.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---------- 班级 ----------
    pub fn create_class(&self, name: &str, grade: Option<&str>, academic_year_id: Option<&str>) -> Result<SchoolClass> {
        if name.trim().is_empty() {
            return Err(CoreError::validation("班级名称不能为空"));
        }
        let id = new_id("cls");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, grade, academic_year_id, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
            params![id, name.trim(), grade, academic_year_id, now],
        )?;
        Ok(SchoolClass { id, name: name.trim().to_string(), grade: grade.map(str::to_string), academic_year_id: academic_year_id.map(str::to_string), student_count: 0 })
    }

    pub fn list_classes(&self) -> Result<Vec<SchoolClass>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT c.id, c.name, c.grade, c.academic_year_id,
                    (SELECT COUNT(*) FROM student_class_history h WHERE h.class_id = c.id AND h.end_date IS NULL)
             FROM classes c WHERE c.deleted_at IS NULL ORDER BY c.created_at",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SchoolClass { id: r.get(0)?, name: r.get(1)?, grade: r.get(2)?, academic_year_id: r.get(3)?, student_count: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---------- 学生 ----------
    pub fn create_student(&self, name: &str, student_no: Option<&str>, gender: Option<&str>, class_id: Option<&str>, start_date: &str) -> Result<Student> {
        if name.trim().is_empty() {
            return Err(CoreError::validation("学生姓名不能为空"));
        }
        let id = new_id("stu");
        let now = now_ts();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO students (id, name, student_no, gender, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
            params![id, name.trim(), student_no, gender, now],
        )?;
        if let Some(cid) = class_id {
            conn.execute(
                "INSERT INTO student_class_history (id, student_id, class_id, start_date, created_at) VALUES (?1,?2,?3,?4,?5)",
                params![new_id("sch"), id, cid, start_date, now],
            )?;
        }
        Ok(Student {
            id, name: name.trim().to_string(), student_no: student_no.map(str::to_string),
            gender: gender.map(str::to_string), guardian_name: None, guardian_phone: None,
            note: None, status: "active".into(), current_class_id: class_id.map(str::to_string),
        })
    }

    /// 粘贴导入：每行一个学生，格式「姓名,学号,性别」（学号/性别可省略，逗号或 Tab 分隔）。返回 (成功数, 错误行说明)
    pub fn import_students_paste(&self, class_id: &str, text: &str, start_date: &str) -> Result<(i64, Vec<String>)> {
        let mut ok = 0i64;
        let mut errors = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split(|c| c == ',' || c == '\t' || c == '，').map(|s| s.trim()).collect();
            if parts.is_empty() || parts[0].is_empty() || parts[0] == "姓名" {
                if parts.get(0) == Some(&"姓名") { continue; }
                errors.push(format!("第 {} 行无法识别", i + 1));
                continue;
            }
            match self.create_student(parts[0], parts.get(1).filter(|s| !s.is_empty()).copied(), parts.get(2).filter(|s| !s.is_empty()).copied(), Some(class_id), start_date) {
                Ok(_) => ok += 1,
                Err(e) => errors.push(format!("第 {} 行：{}", i + 1, e.message)),
            }
        }
        Ok((ok, errors))
    }

    pub fn list_students(&self, class_id: Option<&str>) -> Result<Vec<Student>> {
        let conn = self.conn.lock().unwrap();
        let sql = "SELECT s.id, s.name, s.student_no, s.gender, s.guardian_name, s.guardian_phone, s.note, s.status,
                          (SELECT h.class_id FROM student_class_history h WHERE h.student_id = s.id AND h.end_date IS NULL ORDER BY h.start_date DESC LIMIT 1)
                   FROM students s WHERE s.deleted_at IS NULL ORDER BY s.student_no, s.name";
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(Student {
                id: r.get(0)?, name: r.get(1)?, student_no: r.get(2)?, gender: r.get(3)?,
                guardian_name: r.get(4)?, guardian_phone: r.get(5)?, note: r.get(6)?,
                status: r.get(7)?, current_class_id: r.get(8)?,
            })
        })?;
        let all = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(match class_id {
            Some(cid) => all.into_iter().filter(|s| s.current_class_id.as_deref() == Some(cid)).collect(),
            None => all,
        })
    }

    /// 转班：关闭旧区间，追加新区间，历史完整保留
    pub fn transfer_student(&self, student_id: &str, to_class_id: &str, date: &str, reason: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_ts();
        conn.execute(
            "UPDATE student_class_history SET end_date = ?1 WHERE student_id = ?2 AND end_date IS NULL",
            params![date, student_id],
        )?;
        conn.execute(
            "INSERT INTO student_class_history (id, student_id, class_id, start_date, reason, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![new_id("sch"), student_id, to_class_id, date, reason, now],
        )?;
        conn.execute("UPDATE students SET updated_at = ?1 WHERE id = ?2", params![now, student_id])?;
        Ok(())
    }

    pub fn student_history(&self, student_id: &str) -> Result<Vec<ClassHistoryEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT h.id, h.student_id, h.class_id, c.name, h.start_date, h.end_date, h.reason
             FROM student_class_history h LEFT JOIN classes c ON c.id = h.class_id
             WHERE h.student_id = ?1 ORDER BY h.start_date",
        )?;
        let rows = stmt.query_map([student_id], |r| {
            Ok(ClassHistoryEntry { id: r.get(0)?, student_id: r.get(1)?, class_id: r.get(2)?, class_name: r.get(3)?, start_date: r.get(4)?, end_date: r.get(5)?, reason: r.get(6)? })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---------- 任教关系 ----------
    pub fn create_assignment(&self, teacher_id: &str, class_id: &str, subject_id: Option<&str>, semester_id: Option<&str>, role: &str) -> Result<Assignment> {
        if role == "subject" && subject_id.is_none() {
            return Err(CoreError::validation("任教关系必须选择学科"));
        }
        let id = new_id("asg");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO teaching_assignments (id, teacher_id, class_id, subject_id, semester_id, role, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            params![id, teacher_id, class_id, subject_id, semester_id, role, now_ts()],
        )?;
        drop(conn);
        self.list_assignments()?.into_iter().find(|a| a.id == id).ok_or_else(|| CoreError::not_found("任教关系创建后未找到"))
    }

    pub fn list_assignments(&self) -> Result<Vec<Assignment>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT a.id, a.teacher_id, a.class_id, c.name, a.subject_id, s.name, a.semester_id, a.role, a.status
             FROM teaching_assignments a
             LEFT JOIN classes c ON c.id = a.class_id
             LEFT JOIN subjects s ON s.id = a.subject_id
             ORDER BY a.created_at",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Assignment {
                id: r.get(0)?, teacher_id: r.get(1)?, class_id: r.get(2)?, class_name: r.get(3)?,
                subject_id: r.get(4)?, subject_name: r.get(5)?, semester_id: r.get(6)?,
                role: r.get(7)?, status: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}
