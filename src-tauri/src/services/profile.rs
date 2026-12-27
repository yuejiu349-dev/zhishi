//! 个人中心：资料、档案、切换、删除、本地密码、手动锁定。
//! 纯业务规则层：校验、哈希、事务编排；SQL 全部在 repositories/profile.rs。
use crate::keystore::KeyStore;
use crate::repositories::core::LocalRepository;
use crate::repositories::profile::{self, ProfilePatch};
use crate::services::contracts::*;
use crate::services::error::{CoreError, Result};
use crate::services::policy::LocalSessionPolicy;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PASSWORD_ALGO: &str = "argon2id";
const PASSWORD_MIN_CHARS: usize = 4;
const PASSWORD_MAX_BYTES: usize = 256;

/// 已连续输错次数与锁定窗口：防本机暴力试猜（本地单用户，阈值宽松，不做账号封禁）。
const MAX_FAILURES: u32 = 5;
const LOCK_WINDOW: Duration = Duration::from_secs(30);

pub struct ProfileService {
    repository: Arc<LocalRepository>,
    keystore: Arc<KeyStore>,
    policy: Arc<LocalSessionPolicy>,
    failures: std::sync::Mutex<(u32, Option<Instant>)>,
}

impl ProfileService {
    pub fn new(
        repository: Arc<LocalRepository>,
        keystore: Arc<KeyStore>,
        policy: Arc<LocalSessionPolicy>,
    ) -> Self {
        Self {
            repository,
            keystore,
            policy,
            failures: std::sync::Mutex::new((0, None)),
        }
    }

    // ---------------------------------------------------------------- 身份状态

    pub fn status(&self) -> Result<IdentityStatusDto> {
        let current = self.repository.self_teacher()?;
        let locked = self.policy.is_locked();
        Ok(IdentityStatusDto {
            needs_password: locked || current.as_ref().is_some_and(|teacher| teacher.startup_lock),
            locked,
            teacher: current,
        })
    }

    /// 启动/解锁共用的验证入口：通过则清除锁定态，失败累计并触发限速。
    pub fn unlock(&self, password: &str) -> Result<IdentityStatusDto> {
        self.ensure_not_throttled()?;
        let Some(teacher) = self.repository.self_teacher_profile()? else {
            return Err(CoreError::not_found("本机尚无教师档案"));
        };
        let Some(hash) = teacher.password_hash.as_deref() else {
            self.policy.set_locked(false);
            self.clear_failures();
            return Ok(self.status()?);
        };
        if !verify_password(hash, password) {
            self.record_failure()?;
            return Err(CoreError::new(
                crate::services::error::ErrorCode::Passphrase,
                "密码不正确",
            ));
        }
        self.policy.set_locked(false);
        self.clear_failures();
        Ok(self.status()?)
    }

    pub fn lock(&self) -> Result<IdentityStatusDto> {
        if self.repository.self_teacher()?.is_none() {
            return Err(CoreError::not_found("本机尚无教师档案，无需锁定"));
        }
        self.policy.set_locked(true);
        Ok(self.status()?)
    }

    pub fn is_locked(&self) -> bool {
        self.policy.is_locked()
    }

    // ---------------------------------------------------------------- 档案列表 / 新建

    pub fn list_teachers(&self) -> Result<Vec<TeacherListItemDto>> {
        let current = self.repository.self_teacher_id()?;
        let rows = self.repository.profiles()?;
        Ok(rows
            .into_iter()
            .map(|row| TeacherListItemDto {
                id: row.id.clone(),
                name: row.name.clone(),
                primary_subject_id: row.primary_subject_id.clone(),
                has_password: row.password_hash.is_some(),
                startup_lock: row.startup_lock,
                is_current: Some(row.id) == current,
                created_at: row.created_at,
                updated_at: row.updated_at,
            })
            .collect())
    }

    /// 新建档案。若本机还没有当前教师，顺带把它设为当前（首次创建流程）。
    pub fn create_teacher(&self, request: TeacherCreateRequest) -> Result<TeacherProfileDto> {
        let name = required_name(Some(&request.name))?;
        let subject = optional_subject(request.primary_subject_id.as_deref())?;
        let id = self.repository.create_teacher_row(&name, subject.as_deref())?;
        let has_current = self.repository.self_teacher_id()?.is_some();
        if !has_current {
            self.repository.set_current_teacher(&id)?;
            self.policy.activate(id.clone())?;
        }
        self.profile(&id)
    }

    // ---------------------------------------------------------------- 资料

    pub fn profile(&self, id: &str) -> Result<TeacherProfileDto> {
        let row = self.repository.profile_by_id(id)?;
        Ok(self.to_dto(row)?)
    }

    pub fn current_profile(&self) -> Result<Option<TeacherProfileDto>> {
        let Some(id) = self.repository.self_teacher_id()? else {
            return Ok(None);
        };
        Ok(Some(self.profile(&id)?))
    }

    /// 编辑任意档案的资料（个人中心「编辑教师资料」）。学科/年级/班级/职务都不是权限依据。
    pub fn update_profile(&self, id: &str, request: TeacherProfileUpdateRequest) -> Result<TeacherProfileDto> {
        let name = match request.name.as_deref() {
            Some(value) => Some(required_name(Some(value))?),
            None => None,
        };
        let subject = optional_subject(request.primary_subject_id.as_deref())?;
        let teaching_years = match request.teaching_years {
            Some(Some(years)) => {
                if !(0..=80).contains(&years) {
                    return Err(CoreError::validation("教龄需在 0 到 80 年之间"));
                }
                Some(Some(years))
            }
            Some(None) => Some(None),
            None => None,
        };
        for (label, value, max) in [
            ("职务", request.duty.as_deref(), 120),
            ("任教年级", request.grade_scope.as_deref(), 60),
            ("个人简介", request.bio.as_deref(), 2000),
        ] {
            if let Some(value) = value {
                let trimmed = value.trim();
                if trimmed.chars().count() > max {
                    return Err(CoreError::validation(format!("{label}不能超过 {max} 个字符")));
                }
            }
        }
        let avatar = match request.avatar_attachment_id.as_deref() {
            Some("") | None => request.avatar_attachment_id.as_deref(),
            Some(id) => {
                use crate::services::repository::Repository;
                self.repository
                    .attachment_by_id(id)
                    .map_err(|_| CoreError::validation("头像附件不存在"))?;
                Some(id)
            }
        };
        self.repository.update_teacher_row(
            id,
            &ProfilePatch {
                name,
                title: request.title.as_deref(),
                primary_subject_id: subject.as_deref(),
                avatar_attachment_id: avatar,
                teaching_years,
                grade_scope: request.grade_scope.as_deref(),
                duty: request.duty.as_deref(),
                bio: request.bio.as_deref(),
            },
        )?;
        let updated = self.profile(id)?;
        if Some(id) == self.repository.self_teacher_id()?.as_deref() {
            self.policy.activate(id.to_owned())?;
        }
        Ok(updated)
    }

    /// 兼容旧接口：教师与班级页只改姓名/职称，走同一条路径。
    pub fn update_self_basic(&self, name: Option<&str>, title: Option<&str>) -> Result<TeacherDto> {
        let id = self
            .repository
            .self_teacher_id()?
            .ok_or_else(|| CoreError::not_found("本机尚无教师档案"))?;
        if let Some(name) = name {
            required_name(Some(name))?;
        }
        self.repository.update_teacher_row(
            &id,
            &ProfilePatch {
                name,
                title,
                ..Default::default()
            },
        )?;
        self.to_teacher_dto(&id)
    }

    // ---------------------------------------------------------------- 切换

    pub fn switch_teacher(&self, request: TeacherSwitchRequest) -> Result<IdentityStatusDto> {
        let target = self.repository.profile_by_id(&request.teacher_id)?;
        if Some(&request.teacher_id) == self.repository.self_teacher_id()?.as_ref()
            && !self.policy.is_locked()
        {
            return Ok(self.status()?);
        }
        if let Some(hash) = target.password_hash.as_deref() {
            let password = request
                .password
                .as_deref()
                .ok_or_else(|| CoreError::new(crate::services::error::ErrorCode::Passphrase, "该教师已设置密码，请先验证"))?;
            self.ensure_not_throttled()?;
            if !verify_password(hash, password) {
                self.record_failure()?;
                return Err(CoreError::new(
                    crate::services::error::ErrorCode::Passphrase,
                    "密码不正确",
                ));
            }
            self.clear_failures();
        }
        self.repository.set_current_teacher(&target.id)?;
        self.policy.activate(target.id.clone())?;
        self.policy.set_locked(false);
        Ok(self.status()?)
    }

    // ---------------------------------------------------------------- 删除

    pub fn scope_preview(&self, id: &str) -> Result<TeacherScopeDto> {
        let row = self.repository.profile_by_id(id)?;
        let counts = self.repository.teacher_scope_counts(id)?;
        let current = self.repository.self_teacher_id()?;
        Ok(TeacherScopeDto {
            teacher: self.to_dto(row)?,
            is_current: Some(id) == current.as_deref(),
            counts: TeacherScopeCountsDto::from(counts),
        })
    }

    /// mode=keep：软删档案，业务数据保留并仍挂原归属（可恢复：把 deleted_at 置空即可）。
    /// mode=purge：彻底删除该教师全部数据，不可恢复；必须 confirm=true。
    pub fn delete_teacher(&self, request: TeacherDeleteRequest) -> Result<TeacherDeleteResultDto> {
        let row = self.repository.profile_by_id(&request.teacher_id)?;
        let counts = self.repository.teacher_scope_counts(&request.teacher_id)?;
        let purge = matches!(request.mode.as_deref(), Some("purge"));
        if purge && !request.confirm.unwrap_or(false) {
            return Err(CoreError::validation("彻底删除必须单独确认"));
        }
        if purge {
            // 先把该教师的 AI 密钥从 keystore 移除（DB 行随后在事务里删除）。
            for provider in self.repository.ai_provider_ids_of(&request.teacher_id)? {
                let _ = self.keystore.remove_ai_key(&provider);
            }
            self.repository.purge_teacher(&request.teacher_id)?;
        } else {
            self.repository.soft_delete_teacher(&request.teacher_id)?;
        }
        let was_current = Some(&request.teacher_id) == self.repository.self_teacher_id()?.as_ref();
        let mut switched_to: Option<String> = None;
        if was_current {
            // 被删的是当前教师：切到剩余档案里最早的一个；一个不剩则清空指针。
            let remaining = self.repository.profiles()?;
            let next = remaining.first().map(|row| row.id.clone());
            match &next {
                Some(id) => {
                    self.repository.set_current_teacher(id)?;
                    self.policy.activate(id.clone())?;
                    switched_to = Some(id.clone());
                }
                None => {
                    self.repository.clear_current_teacher()?;
                }
            }
        }
        Ok(TeacherDeleteResultDto {
            deleted_teacher_id: row.id,
            deleted_name: row.name,
            mode: if purge { "purge".into() } else { "keep".into() },
            affected: TeacherScopeCountsDto::from(counts),
            switched_to,
        })
    }

    // ---------------------------------------------------------------- 密码

    pub fn set_password(&self, id: &str, request: PasswordSetRequest) -> Result<TeacherProfileDto> {
        let row = self.repository.profile_by_id(id)?;
        let password = validate_new_password(Some(&request.new_password))?;
        if let Some(existing) = row.password_hash.as_deref() {
            // 已有密码：必须提供旧密码（走 change 语义）
            let old = request
                .current_password
                .as_deref()
                .ok_or_else(|| CoreError::new(crate::services::error::ErrorCode::Passphrase, "该教师已有密码，请提供当前密码"))?;
            if !verify_password(existing, old) {
                return Err(CoreError::new(
                    crate::services::error::ErrorCode::Passphrase,
                    "当前密码不正确",
                ));
            }
        }
        let hash = hash_password(&password)?;
        self.repository.set_teacher_password(id, Some(&hash), Some(PASSWORD_ALGO))?;
        self.profile(id)
    }

    pub fn change_password(&self, id: &str, request: PasswordChangeRequest) -> Result<TeacherProfileDto> {
        let row = self.repository.profile_by_id(id)?;
        let existing = row.password_hash.as_deref().ok_or_else(|| {
            CoreError::validation("该教师尚未设置密码，请使用“设置密码”")
        })?;
        if !verify_password(existing, &request.current_password) {
            return Err(CoreError::new(
                crate::services::error::ErrorCode::Passphrase,
                "当前密码不正确",
            ));
        }
        let hash = hash_password(&validate_new_password(Some(&request.new_password))?)?;
        self.repository.set_teacher_password(id, Some(&hash), Some(PASSWORD_ALGO))?;
        self.profile(id)
    }

    pub fn clear_password(&self, id: &str, request: PasswordClearRequest) -> Result<TeacherProfileDto> {
        let row = self.repository.profile_by_id(id)?;
        let existing = row.password_hash.as_deref().ok_or_else(|| CoreError::validation("该教师没有设置密码"))?;
        if !verify_password(existing, &request.current_password) {
            return Err(CoreError::new(
                crate::services::error::ErrorCode::Passphrase,
                "当前密码不正确",
            ));
        }
        self.repository.set_teacher_password(id, None, None)?;
        self.repository.set_teacher_startup_lock(id, false)?;
        self.profile(id)
    }

    pub fn set_startup_lock(&self, id: &str, enabled: bool) -> Result<TeacherProfileDto> {
        let row = self.repository.profile_by_id(id)?;
        if enabled && row.password_hash.is_none() {
            return Err(CoreError::validation("请先设置密码，再启用启动密码"));
        }
        self.repository.set_teacher_startup_lock(id, enabled)?;
        self.profile(id)
    }

    // ---------------------------------------------------------------- 内部

    fn ensure_not_throttled(&self) -> Result<()> {
        let mut guard = self.failures.lock().map_err(|_| CoreError::internal("密码限速器不可用"))?;
        if let Some(first) = guard.1 {
            if first.elapsed() > LOCK_WINDOW {
                *guard = (0, None);
            }
        }
        if guard.0 >= MAX_FAILURES {
            let wait = LOCK_WINDOW.saturating_sub(guard.1.map(|t| t.elapsed()).unwrap_or_default());
            return Err(CoreError::new(
                crate::services::error::ErrorCode::Passphrase,
                format!("尝试次数过多，请 {} 秒后再试", wait.as_secs().max(1)),
            ));
        }
        Ok(())
    }

    fn record_failure(&self) -> Result<()> {
        let mut guard = self.failures.lock().map_err(|_| CoreError::internal("密码限速器不可用"))?;
        if guard.1.is_none() {
            guard.1 = Some(Instant::now());
        }
        guard.0 += 1;
        Ok(())
    }

    fn clear_failures(&self) {
        if let Ok(mut guard) = self.failures.lock() {
            *guard = (0, None);
        }
    }

    fn to_dto(&self, row: profile::TeacherProfile) -> Result<TeacherProfileDto> {
        let subject_name = match row.primary_subject_id.as_deref() {
            Some(id) => self.repository.subject_name(id)?,
            None => None,
        };
        let teaching_classes = self.repository.teaching_class_names(&row.id)?;
        Ok(TeacherProfileDto {
            id: row.id,
            name: row.name,
            title: row.title,
            primary_subject_id: row.primary_subject_id,
            primary_subject_name: subject_name,
            avatar_attachment_id: row.avatar_attachment_id,
            teaching_years: row.teaching_years,
            grade_scope: row.grade_scope,
            duty: row.duty,
            bio: row.bio,
            has_password: row.password_hash.is_some(),
            password_updated_at: row.password_updated_at,
            startup_lock: row.startup_lock,
            teaching_classes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn to_teacher_dto(&self, id: &str) -> Result<TeacherDto> {
        let row = self.repository.profile_by_id(id)?;
        Ok(TeacherDto {
            id: row.id,
            name: row.name,
            title: row.title,
            primary_subject_id: row.primary_subject_id,
            updated_at: row.updated_at,
            startup_lock: row.startup_lock,
        })
    }
}

fn required_name(name: Option<&str>) -> Result<&str> {
    let name = name.map(str::trim).filter(|value| !value.is_empty()).ok_or_else(|| CoreError::validation("教师姓名不能为空"))?;
    if name.chars().count() > 40 {
        return Err(CoreError::validation("教师姓名不能超过 40 个字符"));
    }
    Ok(name)
}

fn optional_subject(subject: Option<&str>) -> Result<Option<String>> {
    match subject.map(str::trim) {
        None | Some("") => Ok(None),
        Some(id) => Ok(Some(id.to_owned())),
    }
}

fn validate_new_password(password: Option<&str>) -> Result<String> {
    let password = password.unwrap_or("");
    let count = password.chars().count();
    if count < PASSWORD_MIN_CHARS {
        return Err(CoreError::validation(format!("密码至少 {PASSWORD_MIN_CHARS} 个字符")));
    }
    if password.len() > PASSWORD_MAX_BYTES {
        return Err(CoreError::validation("密码过长"));
    }
    Ok(password.to_owned())
}

fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut rand_core::OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| CoreError::internal("密码哈希失败"))
}

fn verify_password(hash: &str, password: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}
