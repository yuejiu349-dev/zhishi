use crate::db::DbResult;
use crate::services::contracts::AiProviderDto;
use rusqlite::{params, Connection, OptionalExtension};

/// AI Provider 仓库操作。密钥本体永不出 KeyStore/本模块。
pub fn list_providers(connection: &Connection) -> DbResult<Vec<AiProviderDto>> {
    let mut statement = connection.prepare(
        "SELECT id,name,kind,base_url,default_model,params_json,key_ref,is_default,status,last_tested_at,updated_at
           FROM ai_providers ORDER BY is_default DESC, created_at",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(AiProviderDto {
            id: row.get(0)?,
            name: row.get(1)?,
            kind: row.get(2)?,
            base_url: row.get(3)?,
            default_model: row.get(4)?,
            params_json: row.get(5)?,
            has_key: row.get::<_, Option<String>>(6)?.is_some(),
            is_default: row.get::<_, i64>(7)? == 1,
            status: row.get(8)?,
            last_tested_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn update_provider(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    name: &str,
    kind: &str,
    base_url: &str,
    default_model: &str,
    params_json: Option<&str>,
    is_default: bool,
    now: &str,
) -> DbResult<usize> {
    let changed = tx.execute(
        "UPDATE ai_providers SET name=?2, kind=?3, base_url=?4, default_model=?5,
                params_json=?6, is_default=?7, updated_at=?8
          WHERE id=?1",
        params![id, name, kind, base_url, default_model, params_json, is_default as i64, now],
    )?;
    Ok(changed)
}

pub fn clear_default(tx: &rusqlite::Transaction<'_>, except_id: &str) -> DbResult<usize> {
    tx.execute("UPDATE ai_providers SET is_default=0 WHERE id<>?1", params![except_id])
        .map_err(Into::into)
}

pub fn insert_provider(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    name: &str,
    kind: &str,
    base_url: &str,
    default_model: &str,
    params_json: Option<&str>,
    is_default: bool,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "INSERT INTO ai_providers
           (id,name,kind,base_url,default_model,params_json,key_ref,is_default,status,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,NULL,?7,'unconfigured',?8,?8)",
        params![id, name, kind, base_url, default_model, params_json, is_default as i64, now],
    )?;
    Ok(())
}

pub fn delete_provider(tx: &rusqlite::Transaction<'_>, id: &str) -> DbResult<usize> {
    tx.execute("DELETE FROM ai_providers WHERE id=?1", params![id])
        .map_err(Into::into)
}

pub fn set_key_ref(
    tx: &rusqlite::Transaction<'_>,
    provider_id: &str,
    key_ref: Option<&str>,
    status: &str,
    now: &str,
) -> DbResult<usize> {
    let changed = tx.execute(
        "UPDATE ai_providers SET key_ref=?2, status=?3, updated_at=?4 WHERE id=?1",
        params![provider_id, key_ref, status, now],
    )?;
    Ok(changed)
}

pub fn get_provider_endpoint(
    connection: &Connection,
    provider_id: &str,
) -> DbResult<Option<(String, String, String, Option<String>)>> {
    connection
        .query_row(
            "SELECT base_url, default_model, kind, key_ref FROM ai_providers WHERE id=?1",
            params![provider_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(Into::into)
}

pub fn record_request(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    teacher_id: &str,
    provider_id: &str,
    model: &str,
    purpose: &str,
    prompt_hash: &str,
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    status: &str,
    now: &str,
) -> DbResult<()> {
    tx.execute(
        "INSERT INTO ai_requests
           (id,teacher_id,provider_id,model,purpose,grant_id,prompt_hash,tokens_in,tokens_out,status,error_code,created_at)
         VALUES (?1,?2,?3,?4,?5,NULL,?6,?7,?8,?9,NULL,?10)",
        params![id, teacher_id, provider_id, model, purpose, prompt_hash, tokens_in, tokens_out, status, now],
    )?;
    Ok(())
}
