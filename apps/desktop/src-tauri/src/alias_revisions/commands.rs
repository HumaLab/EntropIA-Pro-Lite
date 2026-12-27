use super::{publish, refresh, Stream};
use crate::db::state::AppDbState;
use crate::llm::{
    alias_inference::{self, Output},
    generation::{render_prompt_from_settings, GenerationFlow},
    LlmTriple,
};
use crate::nlp::{ner, text_provider};
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{Emitter, State};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Entities,
    Triples,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Scope {
    item_id: String,
    asset_id: Option<String>,
    change_id: i64,
    stream: Kind,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    provider: String,
    endpoint: String,
    model: String,
    endpoint_id: String,
}

// The preview, the last check before issuing the request and the commit each
// read a single snapshot. A completion from another job wins even if the text
// has not changed. Revision zero is legacy evidence, not a pending change.
fn snapshot(
    tx: &Transaction<'_>,
    scope: &Scope,
) -> Option<(Preview, alias_inference::Preview, String)> {
    let item = &scope.item_id;
    let asset = scope.asset_id.as_deref();
    let (stream, flow) = match scope.stream {
        Kind::Entities => ("entities", GenerationFlow::Ner),
        Kind::Triples => ("triples", GenerationFlow::Triplets),
    };
    let pending: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM alias_revision_scopes s
           JOIN alias_revision_changes c ON c.change_id=s.change_id AND c.item_id=s.item_id
           WHERE s.item_id=?1 AND s.asset_id IS ?2 AND s.change_id=?3)
         AND NOT EXISTS(SELECT 1 FROM alias_revision_completions
           WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3 AND stream=?4)",
            params![item, asset, scope.change_id, stream],
            |r| r.get(0),
        )
        .ok()?;
    if !pending {
        return None;
    }
    let selected = match scope.stream {
        Kind::Entities => refresh::selected_scope(tx, item, asset).ok()?,
        Kind::Triples => tx
            .query_row(
                "WITH runs AS (
               SELECT asset_id FROM alias_automatic_evidence WHERE item_id=?1 AND stream='triples'
               UNION ALL
               SELECT asset_id FROM alias_revision_completions WHERE item_id=?1 AND stream='triples'
             ) SELECT (count(*)>0 AND count(asset_id)=0) = (?2 IS NULL) FROM runs",
                params![item, asset],
                |r| r.get(0),
            )
            .ok()?,
    };
    if !selected {
        return None;
    }
    let text = match asset {
        Some(id) => text_provider::get_asset_text(tx, id),
        None => text_provider::get_item_text(tx, item),
    }
    .ok()?;
    let route = alias_inference::preview(tx, flow).ok()?;
    // Bind the opaque id to the full route, scope and exact input. Reordering
    // pages or editing a prompt need not advance the source revision.
    let prompt = render_prompt_from_settings(tx, flow, &text);
    let binding = serde_json::to_vec(&(
        scope,
        &route.provider,
        &route.endpoint_id,
        &route.model,
        &text,
        prompt,
    ))
    .ok()?;
    let preview = Preview {
        provider: route.provider.clone(),
        endpoint: route.endpoint.clone(),
        model: route.model.clone(),
        endpoint_id: hex::encode(Sha256::digest(binding)),
    };
    Some((preview, route, text))
}

const UNAVAILABLE: &str = "alias_unavailable";

fn preview(db: &mut Connection, scope: &Scope) -> Result<Preview, &'static str> {
    let tx = db.transaction().map_err(|_| UNAVAILABLE)?;
    snapshot(&tx, scope)
        .map(|(preview, _, _)| preview)
        .ok_or(UNAVAILABLE)
}

fn prepare(
    db: &mut Connection,
    scope: &Scope,
    confirmed: &Preview,
) -> Option<impl std::future::Future<Output = Result<Output, String>> + Send + 'static> {
    let tx = db.transaction().ok()?;
    let (current, route, text) = snapshot(&tx, scope)?;
    if current != *confirmed {
        return None;
    }
    alias_inference::infer(&tx, &route, text).ok()
}

pub(crate) fn replace_triples(
    tx: &Connection,
    item_id: &str,
    asset_id: Option<&str>,
    text: &str,
    triples: &[LlmTriple],
) -> rusqlite::Result<()> {
    // Only replace automatic rows in the requested scope, inside the caller’s transaction.
    if tx.is_autocommit() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(
        "DELETE FROM triples WHERE item_id=?1 AND asset_id IS ?2
         AND NOT EXISTS(SELECT 1 FROM alias_manual_triples WHERE triple_id=triples.id)",
        params![item_id, asset_id],
    )?;
    let mut insert = tx.prepare(
        "INSERT INTO triples(id,item_id,asset_id,subject,predicate,object,created_at,
                             evidence_text,evidence_start,evidence_end)
         SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10 WHERE NOT EXISTS(
           SELECT 1 FROM triples WHERE item_id=?2 AND asset_id IS ?3
             AND subject=?4 AND predicate=?5 AND object=?6)",
    )?;
    for triple in triples {
        let span =
            asset_id.and_then(|_| crate::llm::evidence_span(text, triple.evidence.as_deref()?));
        insert.execute(params![
            uuid::Uuid::new_v4().to_string(),
            item_id,
            asset_id,
            triple.subject,
            triple.predicate,
            triple.object,
            crate::processing::repository::now_ms(),
            triple.evidence,
            span.map(|s| s.0 as i64),
            span.map(|s| s.1 as i64),
        ])?;
    }
    Ok(())
}

fn finish(db: &mut Connection, scope: &Scope, confirmed: &Preview, output: Output) -> bool {
    let stream = match (&scope.stream, &output) {
        (Kind::Entities, Output::Entities(_)) => Stream::ConfirmedEntities,
        (Kind::Triples, Output::Triples(_)) => Stream::Triples,
        _ => return false,
    };
    let asset = scope.asset_id.as_deref();
    publish(db, &scope.item_id, asset, scope.change_id, stream, |tx| {
        let (_, _, text) = snapshot(tx, scope)
            .filter(|(current, _, _)| current == confirmed)
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        match output {
            Output::Entities(rows) => {
                let stored = ner::surviving_mentions(tx, &scope.item_id, asset, rows)?
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                ner::write_local_entities(tx, &scope.item_id, asset, &stored)
            }
            Output::Triples(rows) => replace_triples(tx, &scope.item_id, asset, &text, &rows),
        }
    })
    .unwrap_or(false)
}

#[tauri::command]
pub(crate) async fn alias_revision_preview(
    state: State<'_, AppDbState>,
    scope: Scope,
) -> Result<Preview, &'static str> {
    let mut db = state.ui_conn.lock().map_err(|_| UNAVAILABLE)?;
    preview(&mut db, &scope)
}

#[tauri::command]
pub(crate) async fn alias_revision_confirm(
    app: tauri::AppHandle,
    state: State<'_, AppDbState>,
    scope: Scope,
    confirmed: Preview,
) -> Result<bool, &'static str> {
    let request = {
        let mut db = state.ui_conn.lock().map_err(|_| UNAVAILABLE)?;
        prepare(&mut db, &scope, &confirmed)
    };
    let Some(request) = request else {
        return Ok(false);
    };
    let output = request.await.map_err(|_| UNAVAILABLE)?;
    let published = {
        let mut db = state.ui_conn.lock().map_err(|_| UNAVAILABLE)?;
        finish(&mut db, &scope, &confirmed, output)
    };
    if published {
        let _ = app.emit("alias-revisions-changed", ());
    }
    Ok(published)
}

#[cfg(test)]
mod tests;
