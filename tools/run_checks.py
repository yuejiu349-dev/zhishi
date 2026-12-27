#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
知师 ZHISHI · 统一检查入口（统计口径的唯一来源）

为什么要有这个文件：
    之前主文档写"33 项"，检查报告写"39 + 24 = 63 项"，两个数字都出现过，
    原因是有人手改了文档里的数字。现在的规矩是：
      * 数字只由本脚本执行后打印
      * 文档里的声明由本脚本反查校验（不符即 FAIL）
      * 任何人不得手改文档数字来对齐脚本

运行：python tools/run_checks.py
退出码：0 全绿；1 有失败
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INVARIANTS = os.path.join(ROOT, "db", "v1.2.1", "test_invariants.py")
CONSISTENCY = os.path.join(ROOT, "tools", "check_consistency.py")
DOCS = os.path.join(ROOT, "docs")


def run(script):
    r = subprocess.run(
        [sys.executable, script],
        capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=ROOT,
    )
    return r.returncode, (r.stdout or "") + (r.stderr or "")


def parse_total(out):
    """从脚本输出里取 RESULT=PASS  N/M"""
    m = re.search(r"RESULT=(PASS|FAIL)\s+(\d+)/(\d+)", out)
    if not m:
        return None
    return m.group(1), int(m.group(2)), int(m.group(3))


def main():
    print("=" * 78)
    print(" 知师 ZHISHI · 统一检查（结构一致性 + 库不变式）")
    print("=" * 78)

    inv_rc, inv_out = run(INVARIANTS)
    cons_rc, cons_out = run(CONSISTENCY)

    inv = parse_total(inv_out)
    cons = parse_total(cons_out)

    print()
    print("【库不变式】db/v1.2.1/test_invariants.py")
    for line in inv_out.splitlines():
        if line.startswith(("PASS", "FAIL", "RESULT")):
            print("  " + line)
    print()
    print("【结构一致性】tools/check_consistency.py")
    for line in cons_out.splitlines():
        if line.startswith(("PASS", "FAIL", "RESULT")):
            print("  " + line)

    print()
    print("-" * 78)
    if not inv or not cons:
        print("至少一个脚本没有输出可解析的 RESULT，视为失败")
        print("RESULT=FAIL")
        return 1

    inv_ok, inv_pass, inv_total = inv
    cons_ok, cons_pass, cons_total = cons
    total_pass = inv_pass + cons_pass
    total = inv_total + cons_total

    print("  结构一致性：%d/%d %s" % (cons_pass, cons_total, cons_ok))
    print("  库不变式  ：%d/%d %s" % (inv_pass, inv_total, inv_ok))
    print("  合        计：%d/%d" % (total_pass, total))
    print("-" * 78)

    # ---- 文档声明必须与实际数字一致（防止手改数字）----
    claims = []  # (file, kind, declared)
    pat_cons = re.compile(r"结构一致性[^0-9]{0,4}(\d+)\s*项")
    pat_inv = re.compile(r"库不变式[^0-9]{0,4}(\d+)\s*项")
    pat_total = re.compile(r"合计[^0-9]{0,6}(\d+)\s*项")
    for fn in sorted(os.listdir(DOCS)):
        if not fn.endswith(".md"):
            continue
        txt = open(os.path.join(DOCS, fn), encoding="utf-8", errors="replace").read()
        head = "\n".join(txt.splitlines()[:8])
        if "SUPERSEDED" in head or "已被取代" in head:
            # 历史文档保留当时的数字，不参与当前口径校验（不篡改历史）
            continue
        # 代码块内是原文引用（脚本输出/命令回显），不是文档自己的声明，不参与校验
        txt_prose = re.sub(r"```.*?```", "", txt, flags=re.S)
        for kind, pat, actual in (
            ("结构一致性", pat_cons, cons_total),
            ("库不变式", pat_inv, inv_total),
            ("合计", pat_total, total),
        ):
            for m in pat.finditer(txt_prose):
                claims.append((fn, kind, int(m.group(1)), actual))

    bad = [c for c in claims if c[2] != c[3]]
    print("  文档数字声明：%d 处，不符 %d 处" % (len(claims), len(bad)))
    for fn, kind, declared, actual in bad:
        print("    FAIL %s 声明%s %d 项，实际 %d 项" % (fn, kind, declared, actual))

    all_ok = (
        inv_rc == 0 and cons_rc == 0
        and inv_ok == "PASS" and cons_ok == "PASS"
        and not bad
    )
    print()
    print("RESULT=%s" % ("PASS" if all_ok else "FAIL"))
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
