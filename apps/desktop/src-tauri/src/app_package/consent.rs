//! The interview consent an EntropIA App package carries, enforced on this
//! side: an audio whose participants did not allow cloud storage never leaves
//! the machine through sync, and one that did not allow a transcription
//! service is never sent to one. Both read the consent the import stored
//! under the item's reserved package key.

use rusqlite::{Connection, OptionalExtension};

/// The consent flag `flag` of the package item that owns `asset_id`:
/// `Some(false)` only when the package said no. Assets that did not come from
/// a package, or whose package carries no such flag, give `None`.
fn consent_flag(conn: &Connection, asset_id: &str, flag: &str) -> Result<Option<bool>, String> {
    let pointer = format!("$.{}.consent.{flag}", super::import::PACKAGE_KEY);
    let value: Option<Option<i64>> = conn
        .query_row(
            "SELECT CASE WHEN json_valid(i.metadata)
                         AND json_type(i.metadata, ?2) IN ('true', 'false')
                    THEN json_extract(i.metadata, ?2) END
             FROM assets a JOIN items i ON i.id = a.item_id
             WHERE a.id = ?1",
            rusqlite::params![asset_id, pointer],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("could not read the consent of asset {asset_id}: {error}"))?;
    Ok(value.flatten().map(|flag| flag != 0))
}

/// Whether the asset's consent forbids storing it in the cloud.
pub(crate) fn cloud_storage_refused(conn: &Connection, asset_id: &str) -> Result<bool, String> {
    Ok(consent_flag(conn, asset_id, "allow_cloud_storage")? == Some(false))
}

/// Whether the asset's consent forbids sending it to a transcription service.
pub(crate) fn transcription_service_refused(
    conn: &Connection,
    asset_id: &str,
) -> Result<bool, String> {
    Ok(consent_flag(conn, asset_id, "allow_transcription_service")? == Some(false))
}

/// The error a refused external transcription returns.
pub(crate) const TRANSCRIPTION_SERVICE_REFUSED: &str = "consent_refuses_transcription_service: the interview's consent does not allow sending this audio to a transcription service; use a local engine";
