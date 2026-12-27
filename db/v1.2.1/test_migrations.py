#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""独立验证权威 001/002：全新基线、旧基线升级、软删除与历史维护窗口。"""
import os
import sqlite3
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(HERE, "001_init_p0.sql"), encoding="utf-8") as f:
    CURRENT_001 = f.read()
with open(os.path.join(HERE, "002_v122_history_protection.sql"), encoding="utf-8") as f:
    REAL_002 = f.read()
with open(os.path.join(HERE, "003_schedule_tasks_notes.sql"), encoding="utf-8") as f:
    REAL_003 = f.read()

T0 = "2026-09-01T00:00:00Z"
D0 = "2026-09-01"
results = []


def record(ok, name, detail=""):
    results.append((bool(ok), name, detail))


def expect_reject(name, fn, needle=""):
    try:
        fn()
    except Exception as exc:  # noqa: BLE001
        ok = not needle or needle.lower() in str(exc).lower()
        record(ok, name, f"{type(exc).__name__}: {exc}")
    else:
        record(False, name, "未拦截")


def remove_section(sql, start, end):
    begin = sql.index(start)
    finish = sql.index(end, begin)
    return sql[:begin] + sql[finish:]


def legacy_001():
    """从当前 001 逆向构造测试专用 V1.2.1，不修改任何权威 SQL。"""
    sql = remove_section(CURRENT_001, "-- ---------- 10.9 受控维护窗口", "-- ---------- 11.")
    sql = remove_section(sql, "-- 11.7 任教关系 / 班级管理关系", "-- ---------- 12.")
    lines = []
    for line in sql.splitlines():
        stripped = line.lstrip()
        if stripped.startswith(("voided_at ", "void_reason ", "CHECK (voided_at ")):
            continue
        lines.append(line)
    sql = "\n".join(lines)
    sql = sql.replace(
        "CHECK (end_date IS NULL OR end_date >= start_date),",
        "CHECK (end_date IS NULL OR end_date >= start_date)",
    )
    sql = sql.replace(" AND voided_at IS NULL", "")
    for new, old in (
        ("author_teacher_id", "owner_teacher_id"),
        ("idx_lessons_author", "idx_lessons_owner"),
        ("idx_materials_author", "idx_materials_owner"),
        ("idx_ol_author", "idx_ol_owner"),
        ("trg_ol_author_immutable", "trg_ol_owner_immutable"),
        ("trg_lessons_author_immutable", "trg_lessons_owner_immutable"),
    ):
        sql = sql.replace(new, old)
    assert "CREATE TABLE maintenance_windows" not in sql
    assert "author_teacher_id" not in sql
    assert "void_reason" not in sql
    return sql


def connect(sql):
    con = sqlite3.connect(":memory:")
    con.execute("PRAGMA foreign_keys=ON")
    con.executescript(sql)
    return con


def seed(con):
    con.execute("INSERT INTO teachers (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at) VALUES ('t1','张老师','T-001',NULL,NULL,'active',NULL,?,?,NULL)", (T0, T0))
    con.execute("INSERT INTO teachers (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at) VALUES ('t2','李老师',NULL,NULL,NULL,'active',NULL,?,?,NULL)", (T0, T0))
    con.execute("INSERT INTO academic_years VALUES ('y1','2026-2027','2026-09-01','2027-07-10',1,?,?)", (T0, T0))
    con.execute("INSERT INTO semesters VALUES ('s1','y1','第一学期',1,'2026-09-01','2027-01-20',1,?,?)", (T0, T0))
    con.execute("INSERT INTO classes VALUES ('c1','y1','初三(2)班','初三',1,'active',NULL,1,?,?,NULL)", (T0, T0))
    con.execute(
        "INSERT INTO teaching_assignments VALUES ('tas1','t1','c1','sub_chem','s1','regular',?,NULL,'active',NULL,NULL,?,?"
        + (",NULL,NULL" if has_v2(con) else "") + ")",
        (D0, T0, T0),
    )
    con.execute(
        "INSERT INTO class_management_roles VALUES ('cmr1','t1','c1','s1','homeroom',0,?,NULL,'active',NULL,NULL,?,?"
        + (",NULL,NULL" if has_v2(con) else "") + ")",
        (D0, T0, T0),
    )


def has_v2(con):
    return con.execute(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='maintenance_windows'"
    ).fetchone()[0] == 1


fresh = connect(CURRENT_001)
seed(fresh)
record(has_v2(fresh), "全新 001 已包含 V2 结构")
record(
    fresh.execute("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchone()[0] == 52
    and fresh.execute("SELECT count(*) FROM sqlite_master WHERE type='trigger'").fetchone()[0] == 23,
    "全新 001 结构数量保持 52 表 / 23 触发器",
)

upgraded = connect(legacy_001())
seed(upgraded)
upgraded.execute("INSERT INTO app_meta VALUES ('upgrade-sentinel','保留我',?)", (T0,))
upgraded.executescript(REAL_002)
upgraded.execute("PRAGMA foreign_keys=ON")
record(has_v2(upgraded), "旧 001 执行真实 002 后具备 V2 结构")
record(
    upgraded.execute("SELECT value FROM app_meta WHERE key='upgrade-sentinel'").fetchone()[0] == "保留我"
    and upgraded.execute("SELECT count(*) FROM teachers WHERE id='t1'").fetchone()[0] == 1,
    "001→002 保留既有业务与元数据行",
)
record(not upgraded.execute("PRAGMA foreign_key_check").fetchall(), "001→002 后 foreign_key_check 为空")

for label, con in (("全新", fresh), ("升级", upgraded)):
    con.execute(
        "INSERT INTO open_lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,status,relation,visibility,row_version,created_at,updated_at) "
        "VALUES ('ol1','t1','personal','t1','t1','氧气性质','sub_chem','draft','original','private',1,?,?)",
        (T0, T0),
    )
    expect_reject(
        f"{label}库：作者字段升级后仍不可变",
        lambda con=con: con.execute("UPDATE open_lessons SET author_teacher_id='t2' WHERE id='ol1'"),
        "immutable",
    )
    expect_reject(
        f"{label}库：作废必须填写原因",
        lambda con=con: con.execute("UPDATE class_management_roles SET voided_at=? WHERE id='cmr1'", (T0,)),
    )
    con.execute(
        "UPDATE class_management_roles SET voided_at=?, void_reason='录错角色重新录入' WHERE id='cmr1'",
        (T0,),
    )
    expect_reject(
        f"{label}库：作废终态不可撤销",
        lambda con=con: con.execute("UPDATE class_management_roles SET voided_at=NULL WHERE id='cmr1'"),
        "终态",
    )
    expect_reject(
        f"{label}库：任教历史禁止物理删除",
        lambda con=con: con.execute("DELETE FROM teaching_assignments WHERE id='tas1'"),
        "禁止物理删除",
    )
    expect_reject(
        f"{label}库：维护窗口原因不得过短",
        lambda con=con: con.execute(
            "INSERT INTO maintenance_windows VALUES ('mw-bad','teaching_assignments','短',NULL,?,?)",
            (T0, "2099-01-01T00:00:00Z"),
        ),
        "check",
    )
    con.execute(
        "INSERT INTO teaching_assignments VALUES ('tas-expired','t1','c1','sub_math','s1','regular',?,NULL,'active',NULL,NULL,?,?,NULL,NULL)",
        (D0, T0, T0),
    )
    con.execute(
        "INSERT INTO maintenance_windows VALUES ('mw-expired','teaching_assignments','过期窗口不得继续放行',NULL,'2000-01-01T00:00:00Z','2001-01-01T00:00:00Z')"
    )
    expect_reject(
        f"{label}库：过期维护窗口不得放行",
        lambda con=con: con.execute("DELETE FROM teaching_assignments WHERE id='tas-expired'"),
        "禁止物理删除",
    )
    con.execute(
        "INSERT INTO maintenance_windows VALUES ('mw-tas','teaching_assignments','开发测试清理错误数据',NULL,?,?)",
        (T0, "2099-01-01T00:00:00Z"),
    )
    expect_reject(
        f"{label}库：维护窗口只作用于指定表",
        lambda con=con: con.execute("DELETE FROM class_management_roles WHERE id='cmr1'"),
        "禁止物理删除",
    )
    try:
        con.execute("DELETE FROM teaching_assignments WHERE id='tas1'")
    except Exception as exc:  # noqa: BLE001
        record(False, f"{label}库：有效维护窗口放行指定表", str(exc))
    else:
        record(True, f"{label}库：有效维护窗口放行指定表")

    con.execute("UPDATE teachers SET deleted_at=? WHERE id='t1'", (T0,))
    try:
        con.execute("INSERT INTO teachers (id,name,staff_no,title,primary_subject_id,status,note,created_at,updated_at,deleted_at) VALUES ('t3','新老师','T-001',NULL,NULL,'active',NULL,?,?,NULL)", (T0, T0))
    except Exception as exc:  # noqa: BLE001
        record(False, f"{label}库：教师软删除释放工号且保留历史行", str(exc))
    else:
        record(
            con.execute("SELECT count(*) FROM teachers WHERE id='t1' AND deleted_at IS NOT NULL").fetchone()[0] == 1,
            f"{label}库：教师软删除释放工号且保留历史行",
        )
    con.execute("UPDATE classes SET deleted_at=? WHERE id='c1'", (T0,))
    try:
        con.execute("INSERT INTO classes VALUES ('c2','y1','初三(2)班','初三',2,'active',NULL,1,?,?,NULL)", (T0, T0))
    except Exception as exc:  # noqa: BLE001
        record(False, f"{label}库：班级软删除释放同名唯一槽位", str(exc))
    else:
        record(True, f"{label}库：班级软删除释放同名唯一槽位")

NEW_003_TABLES = ("schedule_rules", "schedule_overrides", "class_sessions",
                  "session_materials", "work_tasks", "quick_notes")


def has_003(con):
    names = {r[0] for r in con.execute(
        "SELECT name FROM sqlite_master WHERE type='table'")}
    return all(t in names for t in NEW_003_TABLES)


# ---- 003：新装直达最新结构 ----
fresh3 = connect(CURRENT_001)
seed(fresh3)
fresh3.executescript(REAL_003)
record(has_003(fresh3), "003 全新安装后六张新表齐备")
record(
    fresh3.execute("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchone()[0] == 58,
    "003 后结构数量为 58 表",
)
record(not fresh3.execute("PRAGMA foreign_key_check").fetchall(), "003 后 foreign_key_check 为空")

# ---- 003：002→003 升级保留旧数据 ----
upgraded3 = connect(legacy_001())
seed(upgraded3)
upgraded3.execute("INSERT INTO app_meta VALUES ('upgrade3-sentinel','保留我',?)", (T0,))
upgraded3.executescript(REAL_002)
upgraded3.executescript(REAL_003)
record(has_003(upgraded3), "002→003 升级后六张新表齐备")
record(
    upgraded3.execute("SELECT value FROM app_meta WHERE key='upgrade3-sentinel'").fetchone()[0] == "保留我"
    and upgraded3.execute("SELECT count(*) FROM teachers WHERE id='t1'").fetchone()[0] == 1
    and upgraded3.execute("SELECT count(*) FROM teaching_assignments WHERE id='tas1'").fetchone()[0] == 1,
    "002→003 保留既有业务与元数据行",
)
record(not upgraded3.execute("PRAGMA foreign_key_check").fetchall(), "002→003 后 foreign_key_check 为空")

# ---- 003：新表关键约束真实生效 ----
fresh3.execute(
    "INSERT INTO schedule_rules VALUES ('sr1','t1','tas1','s1',1,1,'08:00','08:45',NULL,NULL,NULL,NULL,?,?,NULL)",
    (T0, T0),
)
expect_reject(
    "003 同一任教关系同星期同节次规则唯一",
    lambda: fresh3.execute(
        "INSERT INTO schedule_rules VALUES ('sr2','t1','tas1','s1',1,1,'09:00','09:45',NULL,NULL,NULL,NULL,?,?,NULL)",
        (T0, T0),
    ),
    "unique",
)
expect_reject(
    "003 调课必须给新日期",
    lambda: fresh3.execute(
        "INSERT INTO schedule_overrides (id,rule_id,teacher_id,semester_id,session_date,override_type,created_at,updated_at) "
        "VALUES ('ov1','sr1','t1','s1','2026-09-07','reschedule',?,?)",
        (T0, T0),
    ),
    "check",
)
expect_reject(
    "003 补课不得挂规则",
    lambda: fresh3.execute(
        "INSERT INTO schedule_overrides (id,rule_id,teacher_id,semester_id,session_date,override_type,new_date,created_at,updated_at) "
        "VALUES ('ov2','sr1','t1','s1','2026-09-12','makeup','2026-09-12',?,?)",
        (T0, T0),
    ),
    "check",
)
fresh3.execute(
    "INSERT INTO class_sessions (id,session_date,semester_id,teaching_assignment_id,class_id,subject_id,teacher_id,rule_id,created_at,updated_at) "
    "VALUES ('cs1','2026-09-07','s1','tas1','c1','sub_chem','t1','sr1',?,?)",
    (T0, T0),
)
expect_reject(
    "003 同一规则同一天只物化一个实例",
    lambda: fresh3.execute(
        "INSERT INTO class_sessions (id,session_date,semester_id,teaching_assignment_id,class_id,subject_id,teacher_id,rule_id,created_at,updated_at) "
        "VALUES ('cs2','2026-09-07','s1','tas1','c1','sub_chem','t1','sr1',?,?)",
        (T0, T0),
    ),
    "unique",
)
fresh3.execute(
    "INSERT INTO work_tasks (id,teacher_id,category,title,source,session_id,created_at,updated_at) "
    "VALUES ('wt1','t1','prep','备课','schedule','cs1',?,?)",
    (T0, T0),
)
expect_reject(
    "003 同一实例的自动备课任务幂等唯一",
    lambda: fresh3.execute(
        "INSERT INTO work_tasks (id,teacher_id,category,title,source,session_id,created_at,updated_at) "
        "VALUES ('wt2','t1','prep','备课二','schedule','cs1',?,?)",
        (T0, T0),
    ),
    "unique",
)

for ok, name, detail in results:
    print(("PASS" if ok else "FAIL"), "|", name, "|", detail)
passed = sum(ok for ok, _, _ in results)
print(f"RESULT={'PASS' if passed == len(results) else 'FAIL'} {passed}/{len(results)}")
sys.exit(0 if passed == len(results) else 1)
