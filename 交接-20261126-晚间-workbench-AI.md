# 知师 ZHISHI · 交接（2026-11-26 晚间：workbench + AI 命令层 + V003 迁移收尾）

> 本文件是 `迁移交接.md` 的**晚间增量补充**，给下一个智能体「拿上手就开干」。先读本文件，再读 `迁移交接.md` 与 `docs/` 冻结设计。
> 打包日期：2026-11-26 20:26；基线：V1.2.2 / schema v3。

---

## 0. 一句话现状

后端已全绿：**cargo test 44/44、run_checks 77/77、test_migrations 37/37、npm build 通过**。
V003（workbench/schedule/workflow 表结构）已落地并通过全部断言；AI 命令层 6 条已注册且通过契约测试；前端七页改造**尚未开始**，是下一个智能体的主战场。

---

## 1. 环境事实（先记住）

- 项目根：`C:\Users\Administrator\WorkBuddy\2026-11-25-15-18-01\zhishi`（本会话工作目录 `E:\工作\dsh` 是 harness CWD，**不是**项目根，不要搞混）。
- DSH 实现 checkout：`D:\Users\Administrator\AppData\Local\Programs\DeepSeek Harness\resources\app\dsh`（只用于改 DSH 自身）。
- Web GUI：`http://127.0.0.1:62983`。
- 测试前必做：`Get-Process zhishi | Stop-Process -Force`。
- PATH 前置：`C:\Users\Administrator\.cargo\bin`、`<项目根>\toolchain\perl\perl\bin`、`C:\Program Files\nodejs`。
- Rust 测试必须 `--test-threads=1`；Python 一致性检查必须 `$env:PYTHONUTF8='1'`。
- **中文写 .rs 文件绝不用 PowerShell 字符串操作**（会变 GBK 产生 mojibake），一律用 write/edit 工具。
- vite dev 与 release build 严禁并发（`ossl_static.pdb` EBUSY）。

## 2. 本会话完成（已验证，不要重做）

### 2.1 V003 迁移与 runner 修复【关键】
- `src-tauri/src/db/migrations.rs`：`runner_sql` 的 BEGIN 谓词从 `== "BEGIN"` 改为 `starts_with("BEGIN")`，修复 V003 `BEGIN IMMEDIATE;` 造成的嵌套事务（当时 8 个测试失败，改后全绿）。注释已改为「只有位于首条 DDL 之前的 BEGIN 才是迁移事务；触发器体内的 BEGIN 必须原样保留」。
- `db/v1.2.1/003_workbench_schedule_workflow.sql`（124 行，权威）：4 新表 + 3 ALTER 列 + 9 索引；`INSERT INTO schema_migrations VALUES (3,...)` 在文件内。
- `src-tauri/src/db/tests.rs`：V003 断言全部同步（schema_version=3、56 表、backups.get()==1、supported: 3）。
- `src-tauri/tests/local-core.rs` + `t10-security.rs`：`BackupService::new(..., 3, "...")`（schema 版本从 2 升 3，否则 VersionGate 拒绝）。

### 2.2 AI 命令层（后端完成，前端待做）
- `src-tauri/src/commands/ai.rs`（新）：6 条 `ai_provider_list/upsert`、`ai_key_set/remove`、`ai_provider_test`、`ai_chat`，全部 `run_command` + `policy.ensure`，**命令层零 SQL**（单测 include_str 扫描验证）。
- `src-tauri/src/services/ai.rs`：`map_repo` 自由函数；`chat(&self, request: DeepSeekCompatRequest)` 单参数；DEFAULT_DEEPSEEK_BASE、HTTP_TIMEOUT=60s；reqwest 0.12 blocking + rustls-tls。
- `src-tauri/src/repositories/core.rs`：GBK mojibake 已无损恢复（0 个 U+FFFD，cargo check 通过）；`with_read/with_write` 为 pub(crate) 访问器。
- `src-tauri/src/commands/mod.rs`：`COMMAND_NAMES` 79 条、字母序（`admin_*` < `ai_*` < `app_info`），与 `register_core_commands!` 宏一一对应；`tests/core-contracts.rs` 的 `EXPECTED_COMMANDS` 已同步为同序全量。

### 2.3 派生副本与检查（全部同步）
- `db/v1.2.1/er.mmd`：56 实体；V003 四实体区块（schedule_occurrences/schedule_adjustments/quick_notes/lesson_workflows）+ 关系线；textbooks.is_archived、lessons.is_template、admin_tasks.source_ref 均已标注 V003。
- `db/v1.2.1/schema.sql`：1303 行 = 001 完整正文（头部 SHA 不变）+ V003 附录（带分隔注释）。
- `tools/check_consistency.py`：临时库执行 001 + 003（C0 动态计数 56 表/65 索引）；C2a 文案「56 表全覆盖」。
- `db/v1.2.1/test_migrations.py`：扩展 V003 段（新库直装 003、旧库 001→002→003 升级链、唯一槽排除 cancelled、调课登记外键），37/37 PASS。

### 2.4 本轮验证结论（真实执行输出）
```text
cargo test -- --test-threads=1     → 44/44 PASS（34 单元 + 10 集成），EXIT 0
python tools/run_checks.py          → RESULT=PASS 77/77（39 一致性 + 38 不变式），EXIT 0
python db/v1.2.1/test_migrations.py → RESULT=PASS 37/37，EXIT 0
npm run build                        → 1605 modules，EXIT 0
```

## 3. 交付物（已生成）

- 源码包：`C:\Users\Administrator\Desktop\ZHISHI-source-20261126-2020.zip`（684 KB；排除 node_modules/dist/target/toolchain/ciphertest/tauri-demo/t0-backup-verify/.git；旧包已改名 `*-OBSOLETE.zip`）。
- 安装包：`<项目根>\src-tauri\target\release\bundle\nsis\知师 ZHISHI_0.1.0_x64-setup.exe`（5.87 MB，2026-11-26 20:25 重建，含全部改动）。

## 4. 下一个智能体的任务（按优先级，前端是主战场）

### P0 前端七页改造（全部走受控命令，禁止 SQL）
1. **今日工作台首页**：`src/App.tsx` 默认页接 `today_overview`、`workflow_list`、`quick_note_list`、`schedule_list`。
2. **课程表页**：接 `schedule_upsert/list/adjust`（调课/代课/停课/补课/连堂/换教室走 `schedule_adjust`，不破坏原安排）；一课多资料/一案多课。
3. **教材与教案库**：教材→章节→课时→教案层级；`lessons.is_template` 母案；多班复用 = `schedule_occurrences.lesson_id` 多行引用同一教案（**不要复制教案**）；`lesson_workflows` 班级级快照 append-only，历史不被覆盖。
4. **单节课工作流**：课前/课中/课后三阶段（`workflow_save/list/previous`），不强制填满。
5. **教学连续性**：下节课默认显示上次遗留（`workflow_previous` 返回 `Option<(Option<String>,Option<String>)>`）；建议须有依据、可纠正。
6. **AI 设置页**：接 6 条 ai_* 命令；密钥走 DPAPI（`dpapi:ai.<id>` key_ref），DTO 只暴露 `has_key`；无 key/断网显示 `E_AI_UNAVAILABLE`；**AI 输出需教师确认才落库**。
7. **附件页文件选择**：接入 `tauri-plugin-dialog`（crate + npm 包 + capabilities 权限 + `src-tauri/src/lib.rs` 注册插件），原生文件对话框；取消不清空、错误中文提示；解除关联真调 `attachment_unlink`。

前端配套：`src/lib/commands.ts` 与 `src/types/contracts.ts` 加 ai_* + workbench 命令封装；`src/features/workspace/workspace-pages.tsx` 注册新页。

### P1 后端补全
- `tests/t12-workbench.rs` 集成测试（排课→唯一槽冲突→调课/停课/补课→工作流三阶段版本→previous_workflow→随手记 inbox→归类→重启持久化；v2→v3 升级与新库路径）。
- 教材/章节/课时 CRUD 命令；排课关联建议（必须有依据，可纠正）；`data_grants` 学生信息逐次授权接口（表已存在，本轮仅预留）。

## 5. 红线（违反即返工）

- 命令层无 SQL（单测扫描）；服务层只调 Repository 公开方法；`with_read/with_write` 仅供 AI 适配层等受限服务，**不得用于写业务数据**。
- 迁移不可擅改 001/002；结构变更一律新增 V004 并同步「迁移文件 + 派生副本(schema.sql/er.mmd) + check_consistency + 测试」四处。
- 命令注册双源强约束：`COMMAND_NAMES` == `EXPECTED_COMMANDS` 同序；字母序 `admin_*` < `ai_*` < `app_info`。
- AI：密钥只在 DPAPI/KeyStore 与 Rust 内；`ai_requests` 只存 `prompt_hash`；学生信息发送需 `data_grants` 授权；输出需确认才落库。
- 前端禁止 SQL/绝对路径直连；一切走 envelope `{ok,data}|{ok:false,error}`，错误码 `E_*`。
- 测试必须真实执行并报告输出；不得把「静态存在」当「功能完成」。

## 6. 新环境复验命令（解压源码后）

```bash
npm ci
npm run build
$env:PYTHONUTF8='1'; python tools/run_checks.py
cargo test --manifest-path src-tauri/Cargo.toml -- --test-threads=1
python db/v1.2.1/test_migrations.py
```

## 7. 可直接粘贴给下一个会话的开场

```text
继续开发知师 ZHISHI。先读根目录《迁移交接-20261126-晚间-workbench-AI.md》和《迁移交接.md》及 docs/ 冻结设计。当前基线：Rust 44/44、run_checks 77/77、test_migrations 37/37、npm build 通过，schema v3，命令 79 条。这些已真实验证，不要重做、不要重搭、不要模拟数据。任务：前端七页改造（今日工作台/课程表/教材教案库/单节课工作流/教学连续性/AI设置/附件原生对话框），后端补 t12-workbench 集成测试与教材章节课时 CRUD。严格按红线：命令层零 SQL、迁移走 V004、命令注册双源同序、AI 密钥仅 DPAPI、输出需确认落库。全部走受控命令。完成时报告实际改动文件、真实命令输出与未验证事项。
```