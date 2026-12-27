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
with open(os.path.join(HERE, "003_workbench_schedule_workflow.sql"), encoding="utf-8") as f:
    REAL_003 = f.read()
with open(os.path.join(HERE, "004_profile_multi_teacher.sql"), encoding="utf-8") as f:
    REAL_004 = f.read()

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
    con.execute("INSERT INTO classes (id,academic_year_id,name,grade,class_no,status,note,row_version,created_at,updated_at,deleted_at) VALUES ('c1','y1','初三(2)班','初三',1,'active',NULL,1,?,?,NULL)", (T0, T0))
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

def has_v3(con):
    return con.execute(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='schedule_occurrences'"
    ).fetchone()[0] == 1


# ---- V003：新库直装（001+002 内嵌后追加 003） ----
fresh_v3 = connect(CURRENT_001)
seed(fresh_v3)
fresh_v3.executescript(REAL_003)
fresh_v3.execute("PRAGMA foreign_keys=ON")
record(has_v3(fresh_v3), "全新 001 追加 003 后具备 V3 结构（4 新表）")
record(
    fresh_v3.execute("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchone()[0] == 56
    and fresh_v3.execute("SELECT count(*) FROM sqlite_master WHERE type='trigger'").fetchone()[0] == 23,
    "全新 001+003 结构数量保持 56 表 / 23 触发器",
)

# ---- V003：旧库升级链（001 → 真实 002 → 真实 003） ----
upgraded_v3 = connect(legacy_001())
seed(upgraded_v3)
upgraded_v3.executescript(REAL_002)
upgraded_v3.executescript(REAL_003)
upgraded_v3.execute("PRAGMA foreign_keys=ON")
record(has_v3(upgraded_v3), "旧库执行真实 002+003 后具备 V3 结构")
record(
    upgraded_v3.execute("SELECT count(*) FROM teachers WHERE id='t1'").fetchone()[0] == 1
    and upgraded_v3.execute("SELECT value FROM app_meta WHERE key='schema_version'").fetchone()[0] == "3",
    "旧库升级 003 保留既有业务数据且版本标记为 3",
)

# ---- V003 核心约束：唯一槽（排除 cancelled）+ 调课外键 ----
for label, con in (("全新", fresh_v3), ("升级", upgraded_v3)):
    con.execute(
        "INSERT INTO lessons (id,author_teacher_id,scope_type,scope_id,created_by,title,subject_id,status,visibility,row_version,created_at,updated_at) "
        "VALUES ('l1','t1','personal','t1','t1','氧气性质','sub_chem','draft','private',1,?,?)",
        (T0, T0),
    )
    con.execute(
        "INSERT INTO schedule_occurrences (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,is_recurring,status,created_at,updated_at) "
        "VALUES ('so1','s1','c1','sub_chem','t1','l1','2026-09-02',1,0,'scheduled',?,?)",
        (T0, T0),
    )
    expect_reject(
        f"{label}库：同日期同节次唯一槽被拒",
        lambda con=con: con.execute(
            "INSERT INTO schedule_occurrences (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,is_recurring,status,created_at,updated_at) "
            "VALUES ('so2','s1','c1','sub_chem','t1','l1','2026-09-02',1,0,'scheduled',?,?)",
            (T0, T0),
        ),
        "unique",
    )
    # cancelled 行不占槽：同一槽允许补一个 cancelled（再补 scheduled 仍被拒，由后续调课登记而不是重复插入）
    con.execute(
        "INSERT INTO schedule_occurrences (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,is_recurring,status,created_at,updated_at) "
        "VALUES ('so3','s1','c1','sub_chem',NULL,NULL,'2026-09-03',2,0,'cancelled',?,?)",
        (T0, T0),
    )
    con.execute(
        "INSERT INTO schedule_occurrences (id,semester_id,class_id,subject_id,teacher_id,lesson_id,occurrence_date,slot,is_recurring,status,created_at,updated_at) "
        "VALUES ('so4','s1','c1','sub_chem',NULL,NULL,'2026-09-03',2,0,'scheduled',?,?)",
        (T0, T0),
    )
    record(True, f"{label}库：cancelled 不占唯一槽，可补回 scheduled")
    con.execute(
        "INSERT INTO schedule_adjustments (id,occurrence_id,adjustment_kind,target_date,target_slot,reason,applied_at,applied_by) "
        "VALUES ('sa1','so1','reschedule','2026-09-03',2,'临时调课至周四',?, 't1')",
        (T0,),
    )
    expect_reject(
        f"{label}库：调课登记外键指向不存在课节被拒",
        lambda con=con: con.execute(
            "INSERT INTO schedule_adjustments (id,occurrence_id,adjustment_kind,reason,applied_at,applied_by) "
            "VALUES ('sa2','no-such-so','cancel','原因足够长',?, 't1')",
            (T0,),
        ),
        "FOREIGN KEY",
    )
    record(
        con.execute("SELECT adjustment_kind FROM schedule_adjustments WHERE id='sa1'").fetchone()[0] == "reschedule",
        f"{label}库：调课登记可写且 kind=reschedule",
    )

# ---- V004：旧库升级链（001 → 002 → 003 → 004） ----
# 先在 V3 库里造真实业务数据，验证 004 回填不丢、不改、不重。
upgraded_v4 = connect(legacy_001())
seed(upgraded_v4)
upgraded_v4.execute("INSERT INTO app_meta VALUES ('self_teacher_id','t1',?)", (T0,))
upgraded_v4.execute("INSERT INTO classes (id,academic_year_id,name,grade,class_no,status,note,row_version,created_at,updated_at,deleted_at) VALUES ('c2','y1','初三(3)班','初三',3,'active',NULL,1,?,?,NULL)", (T0, T0))
upgraded_v4.executescript(REAL_002)
upgraded_v4.executescript(REAL_003)
upgraded_v4.execute("PRAGMA foreign_keys=ON")
# V3 状态下插入学生与教材（V3 的这两张表还没有 owner_teacher_id 列）
upgraded_v4.execute(
    "INSERT INTO students (id,student_no,name,gender,enrolled_status,note,row_version,created_at,updated_at,deleted_at)"
    " VALUES ('st_pre','S001','升级前学生','unknown','active',NULL,1,?,?,NULL)",
    (T0, T0),
)
upgraded_v4.execute("INSERT INTO textbooks (id,subject_id,name,created_at,updated_at) VALUES ('tb_pre','sub_chem','升级前教材',?,?)", (T0, T0))
upgraded_v4.executescript(REAL_004)
upgraded_v4.execute("PRAGMA foreign_keys=ON")
# 升级后补一条班级归属历史：学生应按最近班级（c2 → t1）推导归属
upgraded_v4.execute(
    "INSERT INTO student_class_history (id,student_id,class_id,semester_id,enrolled_on,left_on,reason,note,created_at,updated_at)"
    " VALUES ('sch1','st_pre','c2','s1',?,NULL,'enroll','升级后补录',?,?)",
    (D0, T0, T0),
)


def has_v4(con):
    return con.execute(
        "SELECT count(*) FROM pragma_table_info('teachers') WHERE name='password_hash'"
    ).fetchone()[0] == 1 and con.execute(
        "SELECT count(*) FROM pragma_table_info('classes') WHERE name='owner_teacher_id'"
    ).fetchone()[0] == 1


record(has_v4(upgraded_v4), "旧库执行真实 002+003+004 后具备 V4 结构（9+4 新列）")
record(
    upgraded_v4.execute("SELECT value FROM app_meta WHERE key='schema_version'").fetchone()[0] == "4"
    and upgraded_v4.execute("SELECT count(*) FROM schema_migrations WHERE version=4").fetchone()[0] == 1,
    "旧库升级 004 版本标记为 4 且迁移记录唯一",
)
record(
    upgraded_v4.execute("SELECT owner_teacher_id FROM classes WHERE id IN ('c1','c2')").fetchall() == [("t1",), ("t1",)]
    and upgraded_v4.execute("SELECT owner_teacher_id FROM textbooks WHERE id='tb_pre'").fetchone()[0] == "t1"
    and upgraded_v4.execute("SELECT owner_teacher_id FROM students WHERE id='st_pre'").fetchone()[0] == "t1",
    "004 旧数据全部回填给升级前当前教师 t1（班级/教材/学生）",
)
record(
    upgraded_v4.execute("SELECT count(*) FROM students WHERE id='st_pre'").fetchone()[0] == 1
    and upgraded_v4.execute("SELECT name FROM students WHERE id='st_pre'").fetchone()[0] == "升级前学生"
    and upgraded_v4.execute("SELECT name FROM classes WHERE id='c2'").fetchone()[0] == "初三(3)班",
    "004 升级不重复导入、不改动原有记录内容",
)
record(
    upgraded_v4.execute("SELECT count(*) FROM teachers").fetchone()[0] == 2
    and upgraded_v4.execute("SELECT password_hash FROM teachers WHERE id='t1'").fetchone()[0] is None
    and upgraded_v4.execute("SELECT startup_lock FROM teachers WHERE id='t1'").fetchone()[0] == 0,
    "004 升级后原教师无密码、不启用启动锁（默认可进）",
)
record(not upgraded_v4.execute("PRAGMA foreign_key_check").fetchall(), "004 后 foreign_key_check 为空")
expect_reject(
    "升级库：startup_lock 只接受 0/1",
    lambda: upgraded_v4.execute("UPDATE teachers SET startup_lock=2 WHERE id='t1'"),
    "check",
)
expect_reject(
    "升级库：classes.owner_teacher_id 指向不存在教师被拒",
    lambda: upgraded_v4.execute("UPDATE classes SET owner_teacher_id='no-such' WHERE id='c1'"),
    "FOREIGN KEY",
)

# ---- V004：全新库直装（001 → 003 → 004），无 self_teacher_id 时回填为 NULL 而非失败 ----
fresh_v4 = connect(CURRENT_001)
seed(fresh_v4)
fresh_v4.executescript(REAL_003)
fresh_v4.executescript(REAL_004)
fresh_v4.execute("PRAGMA foreign_keys=ON")
record(has_v4(fresh_v4), "全新 001+003+004 具备 V4 结构")
record(
    fresh_v4.execute("SELECT count(*) FROM classes WHERE owner_teacher_id IS NULL").fetchone()[0] == 1
    and fresh_v4.execute("SELECT value FROM app_meta WHERE key='schema_version'").fetchone()[0] == "4",
    "无 self_teacher_id 的全新库：owner 留空、升级不失败",
)

for ok, name, detail in results:
    print(("PASS" if ok else "FAIL"), "|", name, "|", detail)
passed = sum(ok for ok, _, _ in results)
print(f"RESULT={'PASS' if passed == len(results) else 'FAIL'} {passed}/{len(results)}")
sys.exit(0 if passed == len(results) else 1)
