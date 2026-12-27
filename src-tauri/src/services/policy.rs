use crate::services::error::{CoreError, Result};
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    IdentityRead,
    IdentityWrite,
    BusinessRead,
    BusinessWrite,
    AttachmentRead,
    AttachmentWrite,
    BackupRead,
    BackupWrite,
    Restore,
}

/// 命令层只能执行显式授权的动作。默认实现不隐式放行任何请求。
pub trait AccessPolicy: Send + Sync {
    fn ensure(&self, action: Action) -> Result<()>;
}

/// 本机单教师会话。建档提交后立即提升权限，无需重启；锁中毒时默认拒绝。
/// `locked` 为手动锁定位：置位后除身份/备份/恢复外的业务命令一律拒绝（后端强约束，不依赖前端）。
pub struct LocalSessionPolicy {
    teacher_id: RwLock<Option<String>>,
    locked: std::sync::atomic::AtomicBool,
}

impl LocalSessionPolicy {
    pub fn new(teacher_id: Option<String>) -> Self {
        Self {
            teacher_id: RwLock::new(teacher_id.filter(|id| !id.trim().is_empty())),
            locked: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn activate(&self, teacher_id: impl Into<String>) -> Result<()> {
        let teacher_id = teacher_id.into();
        if teacher_id.trim().is_empty() {
            return Err(CoreError::forbidden("本地教师身份尚未初始化"));
        }
        let mut slot = self
            .teacher_id
            .write()
            .map_err(|_| CoreError::forbidden("本地访问策略不可用，请重启应用"))?;
        *slot = Some(teacher_id);
        Ok(())
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_locked(&self) -> bool {
        self.locked.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn initialized(&self) -> Result<bool> {
        let slot = self
            .teacher_id
            .read()
            .map_err(|_| CoreError::forbidden("本地访问策略不可用，请重启应用"))?;
        Ok(slot.as_ref().is_some_and(|id| !id.trim().is_empty()))
    }
}

impl AccessPolicy for LocalSessionPolicy {
    fn ensure(&self, action: Action) -> Result<()> {
        match action {
            Action::IdentityRead | Action::IdentityWrite | Action::BackupRead | Action::Restore => {
                Ok(())
            }
            _ if self.is_locked() => Err(CoreError::forbidden("工作空间已锁定，请先验证身份")),
            _ if self.initialized()? => Ok(()),
            _ => Err(CoreError::forbidden("教师身份尚未初始化，请先完成教师建档")),
        }
    }
}

/// MVP 0.1 的单教师本机会话。只有数据中心完成本地身份初始化后才可构造。
pub struct LocalOwnerPolicy {
    teacher_id: String,
}

impl LocalOwnerPolicy {
    pub fn new(teacher_id: impl Into<String>) -> Result<Self> {
        let teacher_id = teacher_id.into();
        if teacher_id.trim().is_empty() {
            return Err(CoreError::forbidden("本地教师身份尚未初始化"));
        }
        Ok(Self { teacher_id })
    }

    pub fn teacher_id(&self) -> &str {
        &self.teacher_id
    }
}

impl AccessPolicy for LocalOwnerPolicy {
    fn ensure(&self, _action: Action) -> Result<()> {
        if self.teacher_id.trim().is_empty() {
            Err(CoreError::forbidden("本地教师身份尚未初始化"))
        } else {
            Ok(())
        }
    }
}

/// 空机或刚恢复时只允许查看备份和执行恢复；其余写操作等待教师建档。
pub struct BootstrapPolicy;

impl AccessPolicy for BootstrapPolicy {
    fn ensure(&self, action: Action) -> Result<()> {
        match action {
            Action::IdentityRead | Action::IdentityWrite | Action::BackupRead | Action::Restore => {
                Ok(())
            }
            _ => Err(CoreError::forbidden("教师身份尚未初始化，请先完成教师建档")),
        }
    }
}

#[cfg(test)]
pub(crate) struct DenyAllPolicy;

#[cfg(test)]
impl AccessPolicy for DenyAllPolicy {
    fn ensure(&self, _action: Action) -> Result<()> {
        Err(CoreError::forbidden("测试策略拒绝访问"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_owner_is_denied() {
        assert!(LocalOwnerPolicy::new("").is_err());
    }

    #[test]
    fn deny_policy_blocks_every_action() {
        assert_eq!(
            DenyAllPolicy.ensure(Action::Restore).unwrap_err().code,
            crate::services::error::ErrorCode::Forbidden
        );
    }
}
