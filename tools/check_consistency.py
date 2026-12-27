#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
知师 V1.2.1 · 工程一致性检查
比对对象：P0 建表 SQL / ER 图 / 接口契约 / 任务清单 / 分享包 manifest
运行：python tools/check_consistency.py
退出码：0 全过；1 有 FAIL；2 文件缺失
"""
import json
import os
import re
import sqlite3
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SQL = os.path.join(ROOT, "db", "v1.2.1", "001_init_p0.sql")
V003 = os.path.join(ROOT, "db", "v1.2.1", "003_workbench_schedule_workflow.sql")
PREVIEW = os.path.join(ROOT, "db", "v1.2.1", "preview_p1_p2.sql")
ER = os.path.join(ROOT, "db", "v1.2.1", "er.mmd")
API = os.path.join(ROOT, "docs", "api-contract-v1.2.1.md")
TASKS = os.path.join(ROOT, "docs", "P0-P1-P2-任务拆分-v1.2.1.md")
ZSCASE = os.path.join(ROOT, "docs", "zscase-manifest.example.json")

for f in (SQL, V003, PREVIEW, ER, API, TASKS, ZSCASE):
    if not os.path.isfile(f):
        print("MISSING FILE:", f)
        sys.exit(2)

findings = []


def add(ok, code, title, detail=""):
    """detail 为空串时显示占位，避免 "缺：" 这种半截文案"""
    findings.append((ok, code, title, detail if detail else "—"))


def diff_detail(items, ok_text):
    return ("缺：" + ", ".join(items)) if items else ok_text


def read(p):
    with open(p, encoding="utf-8") as fh:
        return fh.read()


sql_text = read(SQL)
er_text = read(ER)
api_text = read(API)
task_text = read(TASKS)

# ---------- 1. 从真实库读出表/索引/触发器/视图（不靠正则猜） ----------
db = os.path.join(tempfile.gettempdir(), "zhishi_consistency.db")
if os.path.exists(db):
    os.remove(db)
con = sqlite3.connect(db)
try:
    con.executescript(sql_text)
    # V003 附加结构：新表/新列不进入 001（001 已冻结），但 C2 表集合必须与 ER 一致。
    # 003 自带 BEGIN IMMEDIATE/COMMIT 外壳，executescript 可直接执行。
    con.executescript(read(V003))
except Exception as e:  # noqa: BLE001
    add(False, "C0", "P0+V003 建表脚本可执行", str(e)[:200])
    print("FATAL: 建表失败，后续检查无意义")
    print(e)
    sys.exit(1)

tables = {r[0] for r in con.execute(
    "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")}
views = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='view'")}
triggers = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='trigger'")}
indexes = {r[0] for r in con.execute(
    "SELECT name FROM sqlite_master WHERE type='index' AND name NOT LIKE 'sqlite_%'")}

add(len(tables) > 0, "C0", "P0 建表脚本可执行", "%d 表 / %d 视图 / %d 触发器 / %d 索引"
    % (len(tables), len(views), len(triggers), len(indexes)))

# ---------- 2. 外键目标表全部存在 ----------
fk_bad = []
for t in tables:
    for row in con.execute('PRAGMA foreign_key_list("%s")' % t):
        target = row[2]
        if target not in tables:
            fk_bad.append("%s -> %s" % (t, target))
add(not fk_bad, "C1", "所有外键目标表存在", "; ".join(fk_bad) or "无悬挂外键")

# ---------- 3. ER 实体集合 == SQL 表集合 ----------
er_entities = set(re.findall(r"^\s{2}([a-z_][a-z0-9_]*)\s*\{", er_text, re.M))
missing_in_er = sorted(tables - er_entities)
extra_in_er = sorted(er_entities - tables)
add(not missing_in_er, "C2a", "SQL 每张表在 ER 中都有实体块", diff_detail(missing_in_er, "56 表全覆盖"))
add(not extra_in_er, "C2b", "ER 里没有 SQL 不存在的实体", diff_detail(extra_in_er, "无多余实体"))

# ---------- 4. ER 关系线两端实体都存在 ----------
rel_targets = set()
for m in re.finditer(r"^\s{2}([a-z_][a-z0-9_]*)\s+[^\s]*--[^\s]*\s+([a-z_][a-z0-9_]*)\s*:",
                     er_text, re.M):
    rel_targets.update(m.groups())
rel_bad = sorted(rel_targets - er_entities)
add(not rel_bad, "C3", "ER 关系线两端实体均存在", diff_detail(rel_bad, "%d 个关系端点全部有效" % len(rel_targets)))

# ---------- 5. 归属空间列齐全（R1） ----------
ownable = ["lessons", "teaching_materials", "open_lessons", "admin_tasks"]
scope_bad = []
for t in ownable:
    cols = {r[1] for r in con.execute('PRAGMA table_info("%s")' % t)}
    for need in ("scope_type", "scope_id", "created_by"):
        if need not in cols:
            scope_bad.append("%s.%s" % (t, need))
add(not scope_bad, "C4", "R1 归属空间三列在所有 ownable 表存在", diff_detail(scope_bad, "4 表 × 3 列齐备"))

# ---------- 6. 归属空间触发器覆盖（防脏 scope） ----------
scope_trg = {t for t in triggers if t.endswith("_scope_ins")}
expect_trg = {"trg_lessons_scope_ins", "trg_ol_scope_ins", "trg_at_scope_ins", "trg_mat_scope_ins"}
add(expect_trg <= scope_trg, "C4b", "归属空间校验触发器齐备",
    diff_detail(sorted(expect_trg - scope_trg), "4 个齐备"))

# ---------- 7. 归档机制（R4） ----------
arch_bad = []
for t in ("admin_tasks", "open_lessons"):
    cols = {r[1] for r in con.execute('PRAGMA table_info("%s")' % t)}
    for need in ("archived_at", "archive_batch_id"):
        if need not in cols:
            arch_bad.append("%s.%s" % (t, need))
add("archive_batches" in tables, "C5a", "R4 归档批次表存在", "archive_batches")
add(not arch_bad, "C5b", "R4 可归档表含归档列", diff_detail(arch_bad, "两表齐备"))
add("trg_at_archived_readonly" in triggers and "trg_ol_archived_readonly" in triggers,
    "C5c", "R4 归档只读触发器存在", "admin_tasks + open_lessons")
add("v_admin_tasks_active" in views and "v_admin_tasks_archived" in views,
    "C5d", "R4 活跃/归档视图分流", "两视图齐备")

# 归档状态不得与业务状态重复表达
at_sql = re.search(r"CREATE TABLE admin_tasks \((.*?)\n\) STRICT;", sql_text, re.S).group(1)
add("'archived'" not in at_sql, "C5e", "R4 admin_tasks.status 不含 'archived'（归档走 archived_at）",
    "status 仅业务态")

# ---------- 8. R2：任教与管理关系分表 ----------
add("teaching_assignments" in tables and "class_management_roles" in tables,
    "C6a", "R2 任教与管理关系已分表", "teaching_assignments / class_management_roles")
add("teacher_assignments" not in tables, "C6b", "R2 旧的混合表 teacher_assignments 已不存在", "已移除")
add("teacher_employments" in tables, "C6c", "R2 任职历史表存在（不再用 teachers.school_id）", "teacher_employments")
tcols = {r[1] for r in con.execute('PRAGMA table_info("teachers")')}
add("school_id" not in tcols, "C6d", "R2 teachers 不再存永久 school_id", "已移除")

# ---------- 9. 关键唯一约束（用真实索引列表验证） ----------
expect_idx = ["uq_sch_open", "uq_tas_active", "uq_cmr_homeroom", "uq_att_sha",
              "uq_classes_year_name", "uq_year_current", "uq_semester_current"]
idx_bad = [k for k in expect_idx if k not in indexes]
add(not idx_bad, "C7", "关键唯一索引存在", diff_detail(idx_bad, "%d 个齐备" % len(expect_idx)))

# ---------- 10. 学生历史只增（防覆盖）触发器 ----------
add("trg_sch_no_delete" in triggers, "C8", "学生历史 append-only 触发器存在", "trg_sch_no_delete")

# ---------- 11. P0 / P1 表分层（R6） ----------
p1_tables = sorted(set(re.findall(r"^-- CREATE TABLE ([a-z_][a-z0-9_]*)", read(PREVIEW), re.M)))
overlap = sorted(set(p1_tables) & tables)
add(not overlap, "C9a", "R6 P1 预览表未被建进 P0", diff_detail(overlap, "0 重叠（P1 共 %d 表）" % len(p1_tables)))
p1_must_absent = ["exams", "exam_scores", "assignments", "assignment_records",
                  "teacher_logs", "student_observations", "attendances", "contacts", "knowledge_points"]
leaked = [t for t in p1_must_absent if t in tables]
add(not leaked, "C9b", "R6 P1 业务表未提前固化进 P0", diff_detail(leaked, "8 张 P1 表均在 P0 之外"))

# ---------- 12. 接口契约与模型同步 ----------
must_cmds = [
    "teaching_assign_create", "class_role_assign_create",      # R2
    "case_export_preview", "case_export_run", "case_import_preview", "case_import_commit",  # R3
    "admin_archive_run", "admin_task_restore",                  # R4
    "backup_local_run", "backup_export_external", "backup_restore_plan", "backup_restore_run",  # R5
    "teacher_employment_add",                                   # R2
]
cmd_missing = [c for c in must_cmds if c not in api_text]
add(not cmd_missing, "C10a", "接口契约含六项修订的新命令", diff_detail(cmd_missing, "%d 个齐备" % len(must_cmds)))
add("assignment_upsert" not in api_text, "C10b", "旧的混合命令 assignment_upsert 已移除", "已移除")
add("E_SCOPE_DENIED" in api_text and "E_ARCHIVED_READONLY" in api_text and "E_PACK_FORMAT" in api_text,
    "C10c", "新增错误码已定义", "E_SCOPE_DENIED / E_ARCHIVED_READONLY / E_PACK_FORMAT")

# ---------- 13. 任务清单覆盖六项修订 ----------
revision_tasks = {
    "R1": ["T1-11", "T2-9"],
    "R2": ["T2-2", "T2-7", "T2-8"],
    "R3": ["T3-10", "T3-11"],
    "R4": ["T3-7"],
    "R5": ["T6-3", "T6-4", "T6-5", "T6-6"],
    "R6": ["T1-5"],
}
task_missing = []
for rev, ids in revision_tasks.items():
    for tid in ids:
        if tid not in task_text:
            task_missing.append("%s/%s" % (rev, tid))
add(not task_missing, "C11", "任务清单覆盖六项修订", diff_detail(task_missing, "R1–R6 全覆盖"))
for col in ("学生", "AI", "外部"):
    add(col in task_text, "C11b-" + col, "任务表含「%s」标记列" % col, "存在")

# ---------- 14. 分享包 manifest（R3） ----------
try:
    man = json.load(open(ZSCASE, encoding="utf-8"))
    ok_json = True
except Exception as e:  # noqa: BLE001
    man, ok_json = {}, False
    add(False, "C12a", "zscase manifest 是合法 JSON", str(e)[:120])
if ok_json:
    add(True, "C12a", "zscase manifest 是合法 JSON", "format=%s v%s" % (man.get("format"), man.get("format_version")))
    add(man.get("privacy", {}).get("student_pii_included") is False,
        "C12b", "分享包声明不含学生个人信息", "student_pii_included=false")
    add("files" in man and all("sha256" in f for f in man["files"]),
        "C12c", "包内文件带 sha256 校验值", "%d 个文件" % len(man.get("files", [])))
    def all_keys(o, acc):
        if isinstance(o, dict):
            for k, v in o.items():
                acc.add(k.lower())
                all_keys(v, acc)
        elif isinstance(o, list):
            for v in o:
                all_keys(v, acc)
        return acc

    keys = all_keys(man, set())
    blacklist = {"api_key", "apikey", "secret", "password", "id_card", "id_no",
                 "student_name", "student_names", "guardian_phone", "student_no"}
    leaked_keys = sorted(keys & blacklist)
    raw = json.dumps(man, ensure_ascii=False)
    looks_like_secret = bool(re.search(r"\bsk-[A-Za-z0-9]{16,}", raw))
    add(not leaked_keys and not looks_like_secret, "C12d",
        "manifest 不含密钥/身份证/学生姓名字段",
        ("命中：" + ", ".join(leaked_keys)) if leaked_keys else
        ("发现疑似 sk- 密钥" if looks_like_secret else "%d 个键名，无一命中黑名单" % len(keys)))

# ---------- 15. 完整性 ----------
add(con.execute("PRAGMA foreign_key_check").fetchall() == [], "C13a", "外键检查为空", "clean")
add(con.execute("SELECT COUNT(*) FROM v_scope_orphans").fetchone()[0] == 0,
    "C13b", "归属空间无孤儿", "0")

# ---------- 16. 派生副本 / 交付物 / 文档引用 ----------
import hashlib

_docs = os.path.join(ROOT, "docs")
_dia = os.path.join(_docs, "diagrams")
SCHEMA = os.path.join(ROOT, "db", "v1.2.1", "schema.sql")

src_text = open(SQL, encoding="utf-8").read()
src_sha = hashlib.sha256(src_text.encode("utf-8")).hexdigest()
schema_text = open(SCHEMA, encoding="utf-8").read() if os.path.exists(SCHEMA) else ""
declared = re.search(r"权威源 SHA-256：([0-9a-f]{64})", schema_text)
add(src_text in schema_text, "C14a", "schema.sql 与 001 迁移脚本内容一致（防漂移）",
    "包含完整 001 正文" if src_text in schema_text else "内容不一致，需重新生成")
add(bool(declared) and declared.group(1) == src_sha, "C14b", "schema.sql 头部声明的哈希与实际一致",
    (declared.group(1)[:16] + "…") if declared else "缺少哈希声明")

deliverables = [
    ("修订说明", "V1.2.1-修订说明.md"),
    ("架构定稿版", "V1.2.1-底层架构定稿版.md"),
    ("ER 图", os.path.join("..", "db", "v1.2.1", "er.mmd")),
    ("schema.sql", os.path.join("..", "db", "v1.2.1", "schema.sql")),
    ("接口契约", "api-contract-v1.2.1.md"),
    ("任务拆分", "P0-P1-P2-任务拆分-v1.2.1.md"),
    ("备份恢复设计", "数据备份与跨设备恢复设计.md"),
    ("分享包设计", "公开课离线分享包设计.md"),
    ("一致性报告", "V1.2.1-跨文件一致性检查报告.md"),
    ("MVP 准入评估", "MVP-工程准入评估.md"),
]
miss_doc = [name for name, f in deliverables if not os.path.exists(os.path.normpath(os.path.join(_docs, f)))]
add(not miss_doc, "C15", "十份交付物齐备", diff_detail(miss_doc, "%d 份齐备" % len(deliverables)))

ws = con.execute("SELECT scope_type FROM v_workspaces").fetchall()
add("v_workspaces" in views and ws == [], "C16", "教师工作空间视图存在且空库可查（不建实体表）",
    "v_workspaces 可查，空库 0 行")

flows = ["flow-local-auto-backup.mmd", "flow-external-backup.mmd", "flow-new-device-restore.mmd"]
miss_flow = [f for f in flows if not os.path.exists(os.path.join(_dia, f))]
add(not miss_flow, "C17", "备份/外部备份/新机恢复三张流程图齐备", diff_detail(miss_flow, "3 张齐备"))

stale = []
for _root, _dirs, _files in os.walk(ROOT):
    if any(x in _root for x in ("node_modules", "toolchain", "target", ".git")):
        continue
    for fn in _files:
        if not fn.endswith((".md", ".py", ".mmd", ".json")):
            continue
        fp = os.path.join(_root, fn)
        if os.path.abspath(fp) == os.path.abspath(__file__):
            continue          # 脚本自身的黑名单字面量不算"引用"
        try:
            txt = open(fp, encoding="utf-8").read()
        except Exception:
            continue
        for bad in ("备份与恢复专项说明", "修改记录与遗留问题", "设计方案-V1.2.1", "backup-restore-flow"):
            if bad in txt and "V1.2.1-修订说明.md" not in fn:
                stale.append("%s->%s" % (fn, bad))
add(not stale, "C18", "无指向已改名/已删除文档的过期引用", diff_detail(stale, "0 处过期引用"))

# ---------- 输出 ----------
passed = sum(1 for ok, *_ in findings if ok)
w = max(len(t) for _, _, t, _ in findings)
print("=" * 100)
print("知师 V1.2.1 工程一致性检查  |  %d 项，通过 %d" % (len(findings), passed))
print("=" * 100)
for ok, code, title, detail in findings:
    print("%-4s %-6s %-*s | %s" % ("PASS" if ok else "FAIL", code, w, title, detail))
print("=" * 100)
print("RESULT=%s  %d/%d" % ("PASS" if passed == len(findings) else "FAIL", passed, len(findings)))
sys.exit(0 if passed == len(findings) else 1)
