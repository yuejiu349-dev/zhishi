use crate::db::{DbError, DbResult};
use crate::services::contracts::{AiProviderDto, DataGrantDto};
use rusqlite::{params, Connection, Row, Transaction};

/// AI 基础设施数据层（表来自 001：ai_providers / data_grants / ai_requests）。
/// 密钥本体永不进库：ai_providers.key_ref 只存 'dpapi:ai.<provider_id>' 引用，
/// 密钥文件由 KeyStore 单独保管。

fn provider_row(row: &Row<'_>) -> rusqlite::Result<(AiProviderDto, Option<String>)> {
    let key_ref: Option<String> = row.get(6)?;
    Ok((
        AiProviderDto {
            id: row.get(0)?,
            name: row.get(1)?,
            kind: row.get(2)?,
            base_url: row.get(3)?,
            default_model: row.get(4)?,
            params_json: row.get(5)?,
            has_key: key_ref.is_some(),
            is_default: row.get::<_, i64>(7)? == 1,
            status: row.get(8)?,
            last_tested_at: row.get(9)?,
            created_at: row.get(10)?,
            updated_at: row.get(11)?,
        },
        key_ref,
    ))
}

const PROVIDER_COLUMNS: &str = "id,name,kind,base_url,default_model,params_json,key_ref,
    is_default,status,last_tested_at,created_at,updated_at";

pub fn list_providers(connection: &Connection) -> DbResult<Vec<(AiProviderDto, Option<String>)>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {PROVIDER_COLUMNS} FROM ai_providers ORDER BY is_default DESC, created_at, id"
    ))?;
    let rows = statement.query_map([], provider_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn provider_by_id(
    connection: &Connection,
    id: &str,
) -> DbResult<(AiProviderDto, Option<String>)> {
    connection
        .query_row(
            &format!("SELECT {PROVIDER_COLUMNS} FROM ai_providers WHERE id=?1"),
            params![id],
            provider_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("AI 服务商不存在".into())
            }
            other => other.into(),
        })
}

pub fn default_provider(connection: &Connection) -> DbResult<(AiProviderDto, Option<String>)> {
    connection
        .query_row(
            &format!(
                "SELECT {PROVIDER_COLUMNS} FROM ai_providers
                  WHERE is_default=1 ORDER BY created_at LIMIT 1"
            ),
            [],
            provider_row,
        )
        .or_else(|_| {
            connection.query_row(
                &format!(
                    "SELECT {PROVIDER_COLUMNS} FROM ai_providers ORDER BY created_at LIMIT 1"
                ),
                [],
                provider_row,
            )
        })
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("尚未配置任何 AI 服务商".into())
            }
            other => other.into(),
        })
}

fn grant_row(row: &Row<'_>) -> rusqlite::Result<DataGrantDto> {
    Ok(DataGrantDto {
        id: row.get(0)?,
        teacher_id: row.get(1)?,
        purpose: row.get(2)?,
        level: row.get(3)?,
        scope_json: row.get(4)?,
        payload_hash: row.get(5)?,
        include_names: row.get::<_, i64>(6)? == 1,
        created_at: row.get(7)?,
        expires_at: row.get(8)?,
        used_at: row.get(9)?,
        revoked_at: row.get(10)?,
    })
}

const GRANT_COLUMNS: &str = "id,teacher_id,purpose,level,scope_json,payload_hash,include_names,
    created_at,expires_at,used_at,revoked_at";

pub fn grant_by_id(
    connection: &Connection,
    teacher_id: &str,
    id: &str,
) -> DbResult<DataGrantDto> {
    connection
        .query_row(
            &format!(
                "SELECT {GRANT_COLUMNS} FROM data_grants WHERE id=?1 AND teacher_id=?2"
            ),
            params![id, teacher_id],
            grant_row,
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound("数据授权不存在".into())
            }
            other => other.into(),
        })
}

pub fn insert_ai_request(
    tx: &Transaction<'_>,
    id: &str,
    teacher_id: &str,
    provider_id: Option<&str>,
    model: &str,
    purpose: &str,
    grant_id: Option<&str>,
    prompt_hash: &str,
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    status: &str,
    error_code: Option<&str>,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "INSERT INTO ai_requests
           (id,teacher_id,provider_id,model,purpose,grant_id,prompt_hash,tokens_in,tokens_out,
            status,error_code,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![
            id, teacher_id, provider_id, model, purpose, grant_id, prompt_hash, tokens_in,
            tokens_out, status, error_code, now,
        ],
    )?;
    Ok(())
}

// ---------- 写操作 ----------

use crate::services::contracts::AiProviderSaveRequest;
use crate::services::random_id;

#[allow(clippy::too_many_arguments)]
pub fn save_provider(
    tx: &Transaction<'_>,
    id: &str,
    request: &AiProviderSaveRequest,
    kind: &str,
    key_ref: Option<&str>,
    set_key_ref: bool,
    now: &str,
) -> DbResult<(AiProviderDto, Option<String>)> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM ai_providers WHERE id=?1)",
        params![id],
        |row| row.get(0),
    )?;
    if request.is_default == Some(true) {
        tx.execute("UPDATE ai_providers SET is_default=0", [])?;
    }
    if exists {
        tx.execute(
            "UPDATE ai_providers
                SET name=?2, kind=?3, base_url=?4, default_model=?5, params_json=?6,
                    key_ref=CASE WHEN ?7 THEN ?8 ELSE key_ref END,
                    is_default=CASE WHEN ?9 IS NULL THEN is_default ELSE ?9 END,
                    updated_at=?10
              WHERE id=?1",
            params![
                id,
                request.name.trim(),
                kind,
                request.base_url.trim(),
                request.default_model.trim(),
                request.params_json,
                set_key_ref,
                key_ref,
                request.is_default.map(|value| value as i64),
                now,
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO ai_providers
               (id,name,kind,base_url,default_model,params_json,key_ref,is_default,status,
                last_tested_at,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'unconfigured',NULL,?9,?9)",
            params![
                id,
                request.name.trim(),
                kind,
                request.base_url.trim(),
                request.default_model.trim(),
                request.params_json,
                key_ref,
                request.is_default.unwrap_or(false) as i64,
                now,
            ],
        )?;
    }
    provider_by_id(tx, id)
}

pub fn delete_provider(tx: &Transaction<'_>, id: &str) -> DbResult<()> {
    let changed = tx.execute("DELETE FROM ai_providers WHERE id=?1", params![id])?;
    if changed != 1 {
        return Err(DbError::NotFound("AI 服务商不存在".into()));
    }
    Ok(())
}

pub fn update_provider_test_result(
    tx: &Transaction<'_>,
    id: &str,
    ok: bool,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "UPDATE ai_providers SET status=?2, last_tested_at=?3, updated_at=?3 WHERE id=?1",
        params![id, if ok { "ok" } else { "error" }, now],
    )?;
    Ok(())
}

pub fn create_grant(
    tx: &Transaction<'_>,
    teacher_id: &str,
    purpose: &str,
    level: &str,
    scope_json: &str,
    payload_hash: Option<&str>,
    include_names: bool,
    expires_at: &str,
    now: &str,
) -> DbResult<DataGrantDto> {
    let id = random_id("grant");
    tx.execute(
        "INSERT INTO data_grants
           (id,teacher_id,purpose,level,scope_json,payload_hash,include_names,created_at,
            expires_at,used_at,revoked_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL,NULL)",
        params![
            id, teacher_id, purpose, level, scope_json, payload_hash,
            include_names as i64, now, expires_at,
        ],
    )?;
    grant_by_id(tx, teacher_id, &id)
}

pub fn revoke_grant(tx: &Transaction<'_>, teacher_id: &str, id: &str, now: &str) -> DbResult<()> {
    let changed = tx.execute(
        "UPDATE data_grants SET revoked_at=?2 WHERE id=?1 AND teacher_id=?3 AND revoked_at IS NULL",
        params![id, now, teacher_id],
    )?;
    if changed != 1 {
        return Err(DbError::NotFound("数据授权不存在或已撤销".into()));
    }
    Ok(())
}

pub fn mark_grant_used(tx: &Transaction<'_>, id: &str, now: &str) -> DbResult<()> {
    tx.execute(
        "UPDATE data_grants SET used_at=?2 WHERE id=?1 AND used_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}
