# 知师核心模块接口草案（V1.2）

> 目的：把"前端怎么调、Rust 怎么分层、错误怎么传、事务归谁"写成可执行契约，供阶段 1 直接照此实现。
> 命名规则：命令名 `模块_动作`（`class_create`、`lesson_save_version`），参数与返回值均为 JSON。

---

## 1. 统一返回 envelope

```ts
type Ok<T> = { ok: true; data: T; meta?: { tx_id?: string; undo_op_id?: string } };
type Err = {
  ok: false;
  error: {
    code: ErrCode;
    message: string;        // 面向教师的中文文案
    detail?: unknown;       // 供日志/诊断，不直接展示
    hint?: string;          // 可执行的下一步建议
  };
};
type Res<T> = Ok<T> | Err;
```

前端 `core/api.ts` 统一解包：`ok=false` 时抛 `ApiError`，页面层只处理 `message`/`hint`。

### 错误码

| code | 含义 | 前端处理 |
|---|---|---|
| `E_VALIDATION` | 参数不合法 | 定位到字段 |
| `E_NOT_FOUND` | 记录不存在或已删除 | 刷新列表 |
| `E_CONFLICT` | 唯一约束/乐观锁冲突 | 提示刷新后重试 |
| `E_FORBIDDEN` | 权限不足 | 隐藏入口 + 提示 |
| `E_CAP_DENIED` | 扩展能力未授权 | 引导到授权页 |
| `E_DB_BUSY` | 数据库忙（罕见） | 自动重试一次 |
| `E_DB_CORRUPT` | 完整性检查失败 | 阻断操作，引导恢复 |
| `E_VERSION_GATE` | 版本不满足（恢复/包安装） | 展示原因 |
| `E_AI_UNAVAILABLE` | 网络/超时/限流 | 提示稍后重试，不影响其他功能 |
| `E_AI_GRANT` | 未授权/授权过期 | 重新走授权预览 |
| `E_IO` | 文件系统错误 | 展示路径与磁盘状态 |
| `E_INTERNAL` | 未预期错误 | 展示日志位置 |

---

## 2. Rust 层接口形状

### 2.1 事务入口（唯一）

```rust
pub struct Db { /* 写连接 Mutex + 读池 */ }

impl Db {
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T>;
    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T>;
}
```

- **只有** `Db::write` 里的闭包能拿到 `&Transaction`；repo 函数签名为 `fn insert(tx: &Transaction, ...)`。
- 嵌套写：禁止。需要在同一事务里做多件事，就把逻辑写在同一个闭包里。
- 事务提交前写入 `undo_snapshots`（需要撤销的实体）与 `audit_log`（需要审计的动作）。

### 2.2 命令层（薄）

```rust
#[tauri::command]
pub async fn class_create(
    app: AppHandle,
    db: State<'_, Db>,
    actor: State<'_, Actor>,       // 当前教师
    req: CreateClassReq,
) -> Result<Res<ClassDto>, ()> {
    let res = (|| -> Result<ClassDto> {
        policy::ensure(&actor, Action::Write, Resource::new("class", Id::new()))?;
        class_service::create(&db, &actor, req)
    })();
    Ok(envelope(res))
}
```

规范：
- 命令函数体不超过 15 行；不含业务分支。
- 所有 `Result` 统一经 `envelope()` 转为 §1 结构，**不向 JS 抛裸字符串**。
- 命令名与前端 `api.ts` 一一对应，缺一即编译期/测试失败（用一张映射表做契约测试）。

### 2.3 服务层（事务 + 规则）

```rust
pub fn create(db: &Db, actor: &Actor, req: CreateClassReq) -> Result<ClassDto> {
    validate(&req)?;                                   // 参数
    db.write(|tx| {
        let id = Id::new();
        repo::classes::insert(tx, &id, &req, &actor.teacher_id)?;
        repo::audit::write(tx, "class.create", "class", &id, "ok")?;
        Ok(id)
    })?;
    Ok(get(db, &id)?)
}
```

规则：
- 一个命令最多一个事务；
- 批量操作接受 `op_id`，同批写入 `undo_snapshots`，返回 `meta.undo_op_id`；
- 所有写操作先过 `policy::ensure`，再进事务。

### 2.4 repo 层

```rust
pub fn insert(tx: &Transaction, id: &Id, req: &CreateClassReq, owner: &TeacherId) -> Result<()> {
    tx.execute(
        "INSERT INTO classes (id, academic_year_id, name, grade, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?5)",
        params![id, req.academic_year_id, req.name, req.grade, now_iso()],
    )?;
    Ok(())
}
```

规则：SQL 只出现在 `repo/`；禁止字符串拼接（全部参数绑定）；软删除表默认过滤 `deleted_at IS NULL`。

---

## 3. 命令清单（P0 摘要）

| 命令 | 入参 | 返回 | 备注 |
|---|---|---|---|
| `app_info` | – | `{version, schema_version, data_dir, encrypted}` | 启动自检 |
| `teacher_me` / `teacher_update` | `{name?, school_name?}` | `TeacherDto` | 单教师 |
| `subject_list` | – | `SubjectDto[]` | 内置种子 |
| `year_list` / `semester_list` | 可选 year | `YearDto[]` | |
| `class_list` / `class_create` / `class_update` / `class_archive` | 见 §2.4 | `ClassDto` | `class_archive` 不删数据 |
| `student_import_preview` | `{class_id, semester_id, raw_text}` | `{parsed[], duplicates[], invalid[]}` | **粘贴/表格解析，先预览** |
| `student_import_commit` | `{class_id, semester_id, rows[], op_id}` | `{created, updated, skipped}` | 批量，可撤销 |
| `student_list` / `student_update` / `student_move` | | `StudentDto` | `move` 写历史，不改旧行 |
| `assignment_upsert` | `{teacher_id, class_id, subject_id, role, semester_id, ...}` | `AssignmentDto` | 任教关系 |
| `lesson_list` / `lesson_create` / `lesson_save_version` | `{lesson_id, content, source}` | `{version_id, version_no}` | 追加版本 |
| `lesson_version_list` / `lesson_version_get` | | `LessonVersionDto[]` | 对照查看 |
| `openlesson_create` / `_update_status` / `_materials` / `_observations` / `_reflection` | | | 生命周期 |
| `openlesson_copy` | `{source_case_id}` | `OpenLessonDto` | 生成改编副本 + `case_copies` |
| `admin_type_list` / `admin_type_upsert` | `{field_schema_json}` | | 自定义事务类型 |
| `admin_task_create` / `_update` / `_archive` | | | |
| `growth_record_events` | `{events[]}` | `{accepted}` | 前端批量上报，服务端去重 |
| `growth_profile_list` / `_confirm` / `_correct` / `_delete` / `_mute` | | | 纠错闭环 |
| `growth_adapt_apply` / `_revert` | | | 方向盘条款 |
| `ai_provider_list` / `_upsert` / `_test` | `{base_url, default_model, api_key?}` | `{status, latency_ms}` | Key 只进 DPAPI |
| `ai_prepare` | `{purpose, scope}` | `{grant_id, preview_text, level}` | 发送前预览 |
| `ai_execute` | `{grant_id, prompt}` | `{request_id}` + 事件流 | 流式见 §4 |
| `ai_cancel` | `{request_id}` | `{cancelled}` | |
| `backup_create` | `{kind, target_dir?, password?}` | `{backup_id, path, verified}` | |
| `backup_restore` | `{backup_path, password}` | `{restored, pre_restore_backup}` | 走 staging |
| `backup_list` | – | `BackupDto[]` | 含 verified 状态 |
| `pack_install` / `_disable` / `_uninstall` / `_list` | `.zspack` 路径 | `PackDto` | 验签 + 能力授权 |
| `export_all` | `{out_dir}` | `{zip_path, counts}` | 开放格式 |
| `undo_last` / `undo_op` | `{op_id}` | `{reverted}` | 快照回放 |

---

## 4. 流式输出契约（AI）

命令只负责启动，内容走事件：

```ts
await invoke('ai_execute', { grantId, prompt });           // 立即返回 request_id
listen('ai:chunk', (e) => append(e.payload.request_id, e.payload.delta));
listen('ai:done',  (e) => finalize(e.payload.request_id, e.payload.usage));
listen('ai:error', (e) => showError(e.payload.code, e.payload.message));
```

规则：
- 每个 `request_id` 独立通道；取消后服务端停止写入事件，前端丢弃缓冲；
- 生成结果**不落业务表**，只落 `lesson_versions`（`source='ai_draft'`）或编辑器草稿；
- 断流/超时给出明确错误码，不影响其他模块。

---

## 5. 前端类型示例

```ts
export type ClassDto = {
  id: string; name: string; grade: string;
  academicYearId: string; status: 'active' | 'graduated' | 'archived';
  studentCount: number;
  headTeacherName?: string;      // 由 teacher_assignments 解析得到
  updatedAt: string;
};

export type LessonVersionDto = {
  id: string; lessonId: string; versionNo: number;
  source: 'manual' | 'ai_draft' | 'ai_edited';
  content: LessonContent;        // 目标/重难点/环节/板书/作业
  createdAt: string;
};

export async function classList(): Promise<ClassDto[]> {
  return unwrap(await invoke('class_list', {}));
}
```

---

## 6. 契约测试（阶段 1 必须建立）

1. **命令映射测试**：Rust `generate_handler!` 注册表 vs `api.ts` 调用名，双向差集必须为空。
2. **错误码测试**：每个 `ErrCode` 至少一个用例触发，前端有对应文案。
3. **事务测试**：故意在事务中途返回 `Err`，库内不留半条记录。
4. **权限测试**：无 `share_grants` 时读取他人资源返回 `E_FORBIDDEN`。
5. **AI 断网测试**：断网后 `ai_execute` 返回 `E_AI_UNAVAILABLE`，其余命令全部正常。
