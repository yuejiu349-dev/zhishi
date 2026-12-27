use crate::db::{DbError, DbResult};
use rusqlite::{params, Transaction};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoryKind {
    TeachingAssignment,
    ClassManagementRole,
}

impl HistoryKind {
    fn target_table(self) -> &'static str {
        match self {
            Self::TeachingAssignment => "teaching_assignments",
            Self::ClassManagementRole => "class_management_roles",
        }
    }
}

pub fn end(
    tx: &Transaction<'_>,
    kind: HistoryKind,
    id: &str,
    end_date: &str,
    now: &str,
) -> DbResult<()> {
    let changed = match kind {
        HistoryKind::TeachingAssignment => tx.execute(
            "UPDATE teaching_assignments
                SET status='ended', end_date=?2, updated_at=?3
              WHERE id=?1 AND status<>'ended' AND voided_at IS NULL",
            params![id, end_date, now],
        )?,
        HistoryKind::ClassManagementRole => tx.execute(
            "UPDATE class_management_roles
                SET status='ended', end_date=?2, updated_at=?3
              WHERE id=?1 AND status<>'ended' AND voided_at IS NULL",
            params![id, end_date, now],
        )?,
    };
    require_one(changed, kind.target_table(), id)
}

pub fn void(
    tx: &Transaction<'_>,
    kind: HistoryKind,
    id: &str,
    reason: &str,
    now: &str,
) -> DbResult<()> {
    if reason.trim().chars().count() < 4 {
        return Err(DbError::InvalidInput("作废原因至少 4 字".into()));
    }
    let changed = match kind {
        HistoryKind::TeachingAssignment => tx.execute(
            "UPDATE teaching_assignments
                SET voided_at=?2, void_reason=?3, updated_at=?2
              WHERE id=?1 AND voided_at IS NULL",
            params![id, now, reason],
        )?,
        HistoryKind::ClassManagementRole => tx.execute(
            "UPDATE class_management_roles
                SET voided_at=?2, void_reason=?3, updated_at=?2
              WHERE id=?1 AND voided_at IS NULL",
            params![id, now, reason],
        )?,
    };
    require_one(changed, kind.target_table(), id)
}

/// 登记限时、限表、带原因的维护窗口；窗口本身就是审计记录。
pub fn open_maintenance_window(
    tx: &Transaction<'_>,
    kind: HistoryKind,
    id: &str,
    reason: &str,
    requested_by: Option<&str>,
    opened_at: &str,
    expires_at: &str,
) -> DbResult<()> {
    if reason.trim().chars().count() < 8 {
        return Err(DbError::InvalidInput("维护窗口原因至少 8 字".into()));
    }
    let valid_time: bool = tx.query_row(
        "SELECT datetime(?1) IS NOT NULL AND datetime(?2) > datetime(?1)",
        params![opened_at, expires_at],
        |row| row.get(0),
    )?;
    if !valid_time {
        return Err(DbError::InvalidInput(
            "维护窗口时间必须是有效 ISO 时间，且 expires_at 晚于 opened_at".into(),
        ));
    }
    tx.execute(
        "INSERT INTO maintenance_windows
           (id, target_table, reason, requested_by, opened_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            kind.target_table(),
            reason,
            requested_by,
            opened_at,
            expires_at
        ],
    )?;
    Ok(())
}

/// 物理清理由库触发器最终把关；这里额外限定窗口 id、目标表和未过期状态。
pub fn purge(tx: &Transaction<'_>, kind: HistoryKind, window_id: &str, id: &str) -> DbResult<()> {
    let allowed: bool = tx.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM maintenance_windows
            WHERE id=?1 AND target_table=?2 AND datetime(expires_at)>datetime('now'))",
        params![window_id, kind.target_table()],
        |row| row.get(0),
    )?;
    if !allowed {
        return Err(DbError::InvalidInput(
            "维护窗口不存在、已过期或不作用于目标表".into(),
        ));
    }
    let changed = match kind {
        HistoryKind::TeachingAssignment => {
            tx.execute("DELETE FROM teaching_assignments WHERE id=?1", params![id])?
        }
        HistoryKind::ClassManagementRole => tx.execute(
            "DELETE FROM class_management_roles WHERE id=?1",
            params![id],
        )?,
    };
    require_one(changed, kind.target_table(), id)
}

fn require_one(changed: usize, table: &str, id: &str) -> DbResult<()> {
    if changed == 1 {
        Ok(())
    } else {
        Err(DbError::NotFound(format!("{table}.{id}")))
    }
}
