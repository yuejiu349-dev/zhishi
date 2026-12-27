#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
知师 V1.2.2 · P0 库不变式负向测试
目的：证明"约束真的会拦"，而不是"建表成功了"。
运行：python db/v1.2.1/test_invariants.py
退出码：0 全过；1 有失败
"""
import os
import sqlite3
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SQL = os.path.join(HERE, "001_init_p0.sql")

T0 = "2026-09-01T00:00:00Z"
D = "2026-09-01"

results = []


def check(name, fn, expect_fail=True, needle=""):
    """fn 抛异常=约束生效（expect_fail=True 时为 PASS）"""
    try:
        fn()
        ok = not expect_fail
        detail = "未拦截" if expect_fail else "正常通过"
    except Exception as e:  # noqa: BLE001
        ok = expect_fail and (needle.lower() in str(e).lower() if needle else True)
        detail = type(e).__name__ + ": " + str(e)[:90]
    results.append((ok, name, detail))


def fresh():
    p = os.path.join(tempfile.gettempdir(), "zhishi_inv_%d.db" % id(object()))
    if os.path.exists(p):
        os.remove(p)
    con = sqlite3.connect(p)
    con.execute("PRAGMA foreign_keys = ON")
    con.executescript(open(SQL, encoding="utf-8").read())
    return con


def fixture(con):
    con.execute("INSERT INTO schools VALUES ('sch1','某中学',NULL,?,?)", (T0, T0))
    con.execute("INSERT INTO teachers VALUES ('t1','张老师',NULL,NULL,'sub_chem','active',NULL,?,?,NULL)",
                (T0, T0))
    con.execute("INSERT INTO teachers VALUES ('t2','李老师',NULL,NULL,'sub_chem','active',NULL,?,?,NULL)",
                (T0, T0))
    con.execute("INSERT INTO teacher_employments VALUES ('e1','t1','sch1',?,NULL,'full_time','active',NULL,?,?)",
                (D, T0, T0))
    con.execute("INSERT INTO academic_years VALUES ('y1','2026-2027',?,?,1,?,?)",
                ("2026-09-01", "2027-07-10", T0, T0))
    con.execute("INSERT INTO semesters VALUES ('s1','y1','第一学期',1,?,?,1,?,?)",
                ("2026-09-01", "2027-01-20", T0, T0))
    con.execute("INSERT INTO classes VALUES ('c1','y1','初三(2)班','初三',2,'active',NULL,1,?,?,NULL)",
                (T0, T0))
    con.execute("INSERT INTO teachers VALUES ('t3','王老师',NULL,NULL,'sub_chem','active',NULL,?,?,NULL)",
                (T0, T0))


c = fresh()
fixture(c)

# ---------- 1. 成果所有者不可变 ----------
c.execute("INSERT INTO open_lessons (id, author_teacher_id, scope_type, scope_id, created_by, title, "
          "subject_id, status, relation, visibility, row_version, created_at, updated_at) "
          "VALUES ('ol1','t1','personal','t1','t1','氧气性质','sub_chem','draft','original','private',1,?,?)",
          (T0, T0))
check("公开课 owner 不可篡改", lambda: c.execute(
    "UPDATE open_lessons SET author_teacher_id='t2' WHERE id='ol1'"), True, "immutable")

# ---------- 2. 归档只读 ----------
c.execute("UPDATE open_lessons SET archived_at=? WHERE id='ol1'", (T0,))
check("归档后改业务列被拒", lambda: c.execute(
    "UPDATE open_lessons SET title='改标题' WHERE id='ol1'"), True, "read-only")
check("归档行允许恢复（archived_at 置空）", lambda: c.execute(
    "UPDATE open_lessons SET archived_at=NULL WHERE id='ol1'"), False)

# ---------- 3. 学生历史只增不删 ----------
c.execute("INSERT INTO students (id,name,created_at,updated_at) VALUES ('st1','张三',?,?)", (T0, T0))
c.execute("INSERT INTO student_class_history VALUES ('h1','st1','c1','s1',?,NULL,'enroll',NULL,?,?)",
          (D, T0, T0))
check("学生历史禁止 DELETE", lambda: c.execute(
    "DELETE FROM student_class_history WHERE id='h1'"), True, "append-only")
check("同一学生不得同时有两个在读班", lambda: c.execute(
    "INSERT INTO student_class_history VALUES ('h2','st1','c1','s1',?,NULL,'enroll',NULL,?,?)",
    (D, T0, T0)), True, "unique")

# ---------- 4. 任教关系唯一性 ----------
c.execute("INSERT INTO teaching_assignments VALUES "
          "('tas1','t1','c1','sub_chem','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
          (D, T0, T0))
check("同一教师同班同科同学期不可重复（在任）", lambda: c.execute(
    "INSERT INTO teaching_assignments VALUES ('tas2','t1','c1','sub_chem','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), True, "unique")
check("同学期换学科可新增（化学+物理）", lambda: c.execute(
    "INSERT INTO teaching_assignments VALUES ('tas3','t1','c1','sub_phys','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), False)

# ---------- 5. 班级管理角色 ----------
c.execute("INSERT INTO class_management_roles VALUES "
          "('cmr1','t1','c1','s1','homeroom',0,?,NULL,'active',NULL,NULL,?,?,NULL,NULL)", (D, T0, T0))
check("同班同学期不能有两个在任班主任", lambda: c.execute(
    "INSERT INTO class_management_roles VALUES ('cmr2','t2','c1','s1','homeroom',0,?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), True, "unique")
check("副班主任可以多人", lambda: c.execute(
    "INSERT INTO class_management_roles VALUES ('cmr3','t2','c1','s1','assistant_homeroom',0,?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), False)
check("班主任与任教可并存（同一人同班）", lambda: c.execute(
    "INSERT INTO class_management_roles VALUES ('cmr4','t1','c1','s1','grade_coordinator',0,?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), False)

# ---------- 6. 归属空间一致性 ----------
check("personal 空间必须指向真实教师", lambda: c.execute(
    "INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,"
    "status,visibility,row_version,created_at,updated_at) "
    "VALUES ('l_bad','t1','personal','NO_SUCH','t1','x','sub_chem','draft','private',1,?,?)", (T0, T0)),
    True, "scope_id")
check("class 空间必须指向真实班级", lambda: c.execute(
    "INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,"
    "status,visibility,row_version,created_at,updated_at) "
    "VALUES ('l_bad2','t1','class','NO_SUCH','t1','x','sub_chem','draft','private',1,?,?)", (T0, T0)),
    True, "scope_id")
check("class 空间正常写入", lambda: c.execute(
    "INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,"
    "status,visibility,row_version,created_at,updated_at) "
    "VALUES ('l1','t1','class','c1','t1','氧气','sub_chem','draft','private',1,?,?)", (T0, T0)), False)

# ---------- 7. 教案版本归属 ----------
c.execute("INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,"
          "status,visibility,row_version,created_at,updated_at) "
          "VALUES ('l2','t1','personal','t1','t1','燃烧','sub_chem','draft','private',1,?,?)", (T0, T0))
c.execute("INSERT INTO lesson_versions VALUES ('v1','l1',1,'manual',NULL,NULL,'{}',NULL,NULL,?)", (T0,))
check("current_version 必须属于本教案（UPDATE）", lambda: c.execute(
    "UPDATE lessons SET current_version_id='v1' WHERE id='l2'"), True, "same lesson")
check("current_version 正确指向本教案时放行", lambda: c.execute(
    "UPDATE lessons SET current_version_id='v1' WHERE id='l1'"), False)

# ---------- 8. 归档状态与业务状态不重复表达 ----------
check("status 不允许 'archived'（归档走 archived_at）", lambda: c.execute(
    "INSERT INTO admin_task_types VALUES ('ty1','材料上报',NULL,'[]','[]',NULL,NULL,0,?,?)", (T0, T0)) and
    c.execute("INSERT INTO admin_tasks (id,type_id,scope_type,scope_id,created_by,title,status,priority,"
              "source,row_version,created_at,updated_at) "
              "VALUES ('at_bad','ty1','personal','t1','t1','x','archived',2,'manual',1,?,?)", (T0, T0)),
    True, "check")

# ---------- 9. 附件内容寻址在软删除后可重传 ----------
c.execute("INSERT INTO attachments VALUES ('a1',?,'x.pdf','application/pdf',10,'aes-gcm',?,NULL)",
          ("a" * 64, T0))
check("同 sha256 同时存活被拒", lambda: c.execute(
    "INSERT INTO attachments VALUES ('a2',?,'y.pdf','application/pdf',10,'aes-gcm',?,NULL)",
    ("a" * 64, T0)), True, "unique")
c.execute("UPDATE attachments SET deleted_at=? WHERE id='a1'", (T0,))
check("原附件软删除后同内容可重传", lambda: c.execute(
    "INSERT INTO attachments VALUES ('a3',?,'z.pdf','application/pdf',10,'aes-gcm',?,NULL)",
    ("a" * 64, T0)), False)

# ---------- 10. 视图 ----------
check("v_teacher_current_school 正确解析当前任职", lambda: (
    (lambda r: (_ for _ in ()).throw(AssertionError("school_name=%r" % (r,)))
     if r is None or r[2] != "某中学" else None)(
        c.execute("SELECT teacher_id, school_id, school_name FROM v_teacher_current_school "
                  "WHERE teacher_id='t1'").fetchone())), False)

check("v_class_head_teacher 来自管理关系表", lambda: (
    (lambda rows: (_ for _ in ()).throw(AssertionError("rows=%r" % (rows,)))
     if not any(r[4] == "homeroom" and r[2] == "t1" for r in rows) else None)(
        c.execute("SELECT * FROM v_class_head_teacher WHERE class_id='c1'").fetchall())), False)

check("v_scope_orphans 为空", lambda: (
    (lambda n: (_ for _ in ()).throw(AssertionError("orphans=%d" % n)) if n else None)(
        c.execute("SELECT COUNT(*) FROM v_scope_orphans").fetchone()[0])), False)

# ---------- 11. 外键 ----------
check("外键检查无违规", lambda: (
    (lambda bad: (_ for _ in ()).throw(AssertionError(str(bad[:3]))) if bad else None)(
        c.execute("PRAGMA foreign_key_check").fetchall())), False)

# ---------- 12. 归档视图分流 ----------
c.execute("INSERT INTO admin_tasks (id,type_id,scope_type,scope_id,created_by,title,status,priority,"
          "source,row_version,created_at,updated_at) "
          "VALUES ('at1','ty1','personal','t1','t1','教学检查','todo',2,'manual',1,?,?)", (T0, T0))
c.execute("UPDATE admin_tasks SET archived_at=?, archive_batch_id=NULL WHERE id='at1'", (T0,))
check("归档后从 active 视图消失", lambda: (
    (lambda n: (_ for _ in ()).throw(AssertionError("active=%d" % n)) if n != 0 else None)(
        c.execute("SELECT COUNT(*) FROM v_admin_tasks_active WHERE id='at1'").fetchone()[0])), False)
check("归档后出现在 archived 视图", lambda: (
    (lambda n: (_ for _ in ()).throw(AssertionError("archived=%d" % n)) if n != 1 else None)(
        c.execute("SELECT COUNT(*) FROM v_admin_tasks_archived WHERE id='at1'").fetchone()[0])), False)

# ---------- 13. 任教/管理关系历史保护（V1.2.2 新增） ----------
c.execute("INSERT INTO teaching_assignments VALUES "
          "('tas_h','t2','c1','sub_math','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
          (D, T0, T0))
check("任教关系禁止物理删除", lambda: c.execute(
    "DELETE FROM teaching_assignments WHERE id='tas_h'"), True, "禁止物理删除")
check("管理关系禁止物理删除", lambda: c.execute(
    "DELETE FROM class_management_roles WHERE id='cmr3'"), True, "禁止物理删除")
check("结束关系=填 end_date，允许", lambda: c.execute(
    "UPDATE teaching_assignments SET status='ended', end_date='2027-01-20' WHERE id='tas_h'"), False)
check("已结束关系禁改身份列（改教师）", lambda: c.execute(
    "UPDATE teaching_assignments SET teacher_id='t1' WHERE id='tas_h'"), True, "不可改写身份列")
check("已结束关系仍可补备注", lambda: c.execute(
    "UPDATE teaching_assignments SET note='学期末调整' WHERE id='tas_h'"), False)
check("作废必须写原因（否则 CHECK 拒绝）", lambda: c.execute(
    "UPDATE teaching_assignments SET voided_at=? WHERE id='tas_h'", (T0,)), True, "check")
check("作废原因过短被拒", lambda: c.execute(
    "UPDATE teaching_assignments SET voided_at=?, void_reason='错' WHERE id='tas_h'", (T0,)),
    True, "check")
check("带原因作废成功", lambda: c.execute(
    "UPDATE teaching_assignments SET voided_at=?, void_reason='录错班级，重新录入' WHERE id='tas_h'",
    (T0,)), False)
check("作废后同维度可重建关系（唯一索引排除作废行）", lambda: c.execute(
    "INSERT INTO teaching_assignments VALUES "
    "('tas_h2','t2','c1','sub_math','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
    (D, T0, T0)), False)
check("作废不可撤销（voided_at 是终态）", lambda: c.execute(
    "UPDATE teaching_assignments SET voided_at=NULL WHERE id='tas_h'"), True, "终态")
check("维护窗口未开时删不掉（受控通道之外无后门）", lambda: c.execute(
    "DELETE FROM teaching_assignments WHERE id='tas_h2'"), True, "禁止物理删除")
c.execute("INSERT INTO maintenance_windows VALUES "
          "('mw1','teaching_assignments','开发期清理测试脏数据',NULL,?,?)",
          (T0, "2099-01-01T00:00:00Z"))
check("维护窗口开启后放行物理清理", lambda: c.execute(
    "DELETE FROM teaching_assignments WHERE id='tas_h2'"), False)
check("维护窗口只作用于指定表", lambda: c.execute(
    "DELETE FROM class_management_roles WHERE id='cmr3'"), True, "禁止物理删除")
check("维护窗口原因不得过短", lambda: c.execute(
    "INSERT INTO maintenance_windows VALUES ('mw_bad','x','短',NULL,?,?)",
    (T0, "2099-01-01T00:00:00Z")), True, "check")

# ---------- 输出 ----------
passed = sum(1 for ok, _, _ in results if ok)
print("=" * 74)
for ok, name, detail in results:
    print(("PASS" if ok else "FAIL"), "|", name, "|", detail)
print("=" * 74)
print("RESULT=%s  %d/%d" % ("PASS" if passed == len(results) else "FAIL", passed, len(results)))
sys.exit(0 if passed == len(results) else 1)
