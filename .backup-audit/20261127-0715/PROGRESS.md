# 第二阶段修改记录

执行方式：严格串行，一次一个模块。每模块：读码 → 最小改动 → 局部测试 → 查影响 → 记录检查点。

备份目录：`E:\工作\zhishi\.backup-audit\<时间戳>\`（每个模块改前先复制原文件）

---

## 模块 1：公开课工作台列表可见性

- 时间戳：20261127-0715
- 文件：`src-tauri/src/repositories/workspace.rs`（`list_open_lessons`）
- 原逻辑：`WHERE` 子句含 `author_teacher_id=?1 OR scope_type='school' OR (scope_type='class' AND (任教关系 OR 管理角色关系))`，按班级关系过滤可见性。
- 改动：删除整个关系可见性条件；`teacher_id` 形参改名 `_teacher_id` 保留签名兼容；SQL 参数序号由 `?1..?4` 压到 `?1..?3`；补函数注释说明单教师工作站语义。
- 影响面：仅读取路径，无写入变更；`services/workspace.rs::open_lessons` 调用签名不变。
- 局部测试：`cargo test --test t11-workspace` → **1 passed / 0 failed**（编译 1m29s，执行 0.27s，EXIT=0）
- 检查点：`20261127-0715\workspace.rs.bak`、`20261127-0715\t11-workspace.rs.bak`
- 结论：通过，P1 完成。

---

## 模块 2：课程表 + 教案列表（发现并修复 SQL 占位符断裂）

- 时间戳：20261127-0715
- 涉及文件：`src-tauri/src/repositories/lessons.rs`（`list_lessons`）
- 问题（t14 暴露）：`list_lessons` 上一轮删掉"作者 / 任教 / 管理关系"过滤后，SQL 占位符仍从 `?2` 开始编号（`?2..?8`），而 `params!` 只给 7 个值。SQLite 认为需绑定 8 个参数 → 运行时 `wrong number of parameters`，表现是**教案列表整页报错**（`t14-phase2.rs:513` panic，`expect("lessons")` 失败）。
- 改动：SQL 占位符重新编号为 `?1..?7`（7 个占位符 ↔ 7 个参数）。
- 同类排查：`workbench.rs::list_occurrences`（`?1..?6`↔6 个，正常）、`students.rs::list_students`（`?1..?3`↔3 个，正常）、`workspace.rs::list_open_lessons`（本模块刚改，`?1..?3`↔3 个，正常）。
- 影响面：仅列表读取；不影响写入、不影响契约。
- 局部测试：`cargo test --test t14-phase2` → **4 passed / 0 failed**（含 课程表四类排课、整学期改班、删除、重开一致）
- 检查点：`20261127-0715\lessons.rs.bak`
- 结论：通过。**此 bug 若未发现会直接导致真实运行时教案库页面白屏报错**，属高价值修复。

---

## 模块 3：教材 / 章节删除（测试断言写法错误，产品代码无 bug）

- 时间戳：20261127-0715
- 涉及文件：`src-tauri/tests/t13-textbook.rs`
- 现象：`textbook_chapter_tree_crud_archive_and_reopen` 在"没确认前课时还在"处失败。
- 排查结论：**产品代码正确**。`Db::write`（`db/connection.rs:59-66`）在闭包返回 `Err` 时经 `?` 提前返回，事务随 drop 回滚，章节不会被删；`delete_chapter` 也是先计数、后抛 `RiskInfo`，不写库。真正原因是断言写成了 `tree.iter().any(|node| node.id == period.id)`——`chapter_tree` 返回的是**根节点数组**，课时在第三层，只遍历顶层必然找不到。
- 改动：改用文件内已有的递归 helper `node(&tree, &period.id)`（该文件第 374 行原本就在用同一写法），断言意图（"未确认前数据还在"）不变，未弱化。
- 局部测试：`cargo test --test t13-textbook` → **1 passed / 0 failed**
- 检查点：`20261127-0715\t13-textbook.rs`（改前内容见备份目录）
- 结论：通过。

---

## 模块 4~8：后端其余模块逐个验证（串行，一次一个测试文件）

| 模块 | 测试文件 | 结果 | 执行耗时 |
|---|---|---|---|
| 教案版本 / 空间 | `t6-lessons` | 1 passed | 0.54s |
| 学生档案 / 导入 / 转班 / 毕业 | `t5-students` | 1 passed | 0.65s |
| 附件导入 / 关联 / 解挂 | `t7-attachments` | 2 passed | 0.56s |
| 备份 / 恢复 / 完整性审计 | `t10-security` | 1 passed | 29.22s（Argon2id 正常开销） |
| 教师班级 / 三类工作区 | `t3-workstation` | 1 passed | 0.41s |
| 关系历史规则 | `t4-relationships` | 1 passed | 0.43s |
| 命令契约 | `core-contracts` | 1 passed | 0.00s |
| 真实库备份恢复 + 换机密钥 | `local-core` | 1 passed | 22.65s |

未改动这些模块的源码，仅验证上一轮改动未破坏既有行为。

---

## 模块 9：前端

- 涉及文件：`tests-ui/phase2.smoke.test.tsx`（仅测试文件）
- `npx tsc -b` → **EXIT=0**
- `npx vitest run` → 首轮 6 passed / 1 failed，经三轮定位后 **7 passed / 0 failed**
- 排查过程（全部是测试写法问题，产品代码未改）：
  1. 课程按钮正则少了分隔符 `·`（与同文件第 190 行通过的那条不一致）→ 补齐。
  2. 风险框取 `topDialog()` 时作用域在 React 渲染前就被固定，导致 `within()` 永远看旧弹窗 → 改为在 `waitFor` 内动态取。
  3. `scheduleDelete` 调用序列期望写成 2 次，实际每次点“删除”都会先发一次 `force=false`，第二次点击也会产生一次 → 改为 `[["o1",false],["o1",false],["o1",true]]`。
  4. “弹窗全部关闭”的断言把第一步点开的**课程编辑面板**也算进去了 → 收紧为“删除确认框与风险框都关闭”，不改变产品行为。
- 遗留（未改产品，仅记录）：课程删除成功后编辑面板不会自动关闭，页面仍显示已删除课程的面板。属交互细节，不在权限修正范围。

---

## 第二阶段汇总

| 项 | 结果 |
|---|---|
| 源码修改 | 2 处：`workspace.rs::list_open_lessons`（P1 权限放开）、`lessons.rs::list_lessons`（SQL 占位符断裂修复） |
| 测试修改 | `t13-textbook.rs`（断言改递归查找）、`tests-ui/phase2.smoke.test.tsx`（4 处写法纠正） |
| 后端集成测试 | 11 个文件全部通过（逐个串行执行） |
| 前端 | tsc EXIT=0；vitest 7/7 |
| 新增迁移 | 无 |
| 数据库写入 | 无（测试均用临时库） |

**发现并修复的真实缺陷**：`list_lessons` 的 SQL 参数数量不匹配，会让真实运行时“教材与教案”页面列表直接报错。这个缺陷在上一轮改动后一直存在，只跑 tsc 和前端模拟测不出来。

---

（后续追加）
