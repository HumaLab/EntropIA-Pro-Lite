use super::*;

#[tauri::command]
pub async fn extraction_record_edit(
    record_id: String,
    expected: Value,
    record: Value,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    change_record(&mut open(&db)?, &record_id, &expected, Some(record))
}

#[tauri::command]
pub async fn extraction_record_restore(
    record_id: String,
    expected: Value,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    change_record(&mut open(&db)?, &record_id, &expected, None)
}

// Examples require populated groups. A correction may leave them empty:
// enforce the same shape, but report missing content through _issues instead.
fn allow_missing_content(fields: &mut [SchemaField]) {
    for field in fields {
        field.required = false;
        allow_missing_content(&mut field.children);
    }
}

// IPC uses text leaves. Project numeric JSON before JS can round it, both when
// reading the record and when comparing it under the write lock. The stored
// JSON itself remains untouched until save and is retained verbatim for restore.
pub(super) fn desktop_record(json: &str) -> serde_json::Result<Value> {
    fn project(value: &mut Value) {
        match value {
            Value::Number(number) => {
                let text = number.to_string();
                *value = Value::String(text.strip_suffix(".0").unwrap_or(&text).to_owned());
            }
            Value::Array(items) => items.iter_mut().for_each(project),
            Value::Object(fields) => fields.values_mut().for_each(project),
            _ => {}
        }
    }
    let mut record = serde_json::from_str(json)?;
    project(&mut record);
    Ok(record)
}

fn change_record(
    conn: &mut Connection,
    id: &str,
    expected: &Value,
    edit: Option<Value>,
) -> Result<(), String> {
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let (stored, fields_json): (String, String) = tx
        .query_row(
            "SELECT r.record_json, v.fields_json
             FROM extraction_records r
             JOIN extraction_schema_versions v
               ON v.id = r.schema_version_id AND v.schema_id = r.schema_id
             WHERE r.id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Extraction record or matching schema version not found")?;
    let mut current = desktop_record(&stored).map_err(|e| e.to_string())?;
    if &current != expected {
        return Err("Extraction record has changed".into());
    }

    if let Some(record) = edit {
        let fields: Vec<SchemaField> =
            serde_json::from_str(&fields_json).map_err(|e| e.to_string())?;
        validate_fields(&fields, 0)?;
        let mut shape = fields.clone();
        allow_missing_content(&mut shape);
        let draft = record
            .as_object()
            .filter(|object| !shape.is_empty() && example_matches(object, &shape))
            .ok_or("Invalid extraction record for this schema version")?;
        let data = current.as_object_mut().ok_or("Invalid stored record")?;
        data.remove(ISSUES_KEY);
        if data != draft {
            let corrected = Value::Object(revalidated_record(&fields, draft));
            tx.execute(
                "UPDATE extraction_records
                 SET original_record_json = COALESCE(original_record_json, record_json),
                     record_json = ?1 WHERE id = ?2",
                params![corrected.to_string(), id],
            )
            .map_err(|e| e.to_string())?;
        }
    } else {
        let restored = tx
            .execute(
                "UPDATE extraction_records
                 SET record_json = original_record_json, original_record_json = NULL
                 WHERE id = ?1 AND original_record_json IS NOT NULL",
                [id],
            )
            .map_err(|e| e.to_string())?;
        if restored == 0 {
            return Err("Extraction record has no saved original".into());
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{migrated_conn, nested_schema};
    use super::*;
    use serde_json::json;

    fn fixture() -> (Connection, String, Value) {
        let conn = migrated_conn();
        let mut schema = nested_schema();
        store_schema_versioned(&conn, &schema, 1).unwrap();
        let version = latest_schema_version(&conn, &schema.id).unwrap().unwrap();
        let record = json!({"goods":[{"name":"A","lots":[]}],"people":[]});
        publish_schema_output(
            &conn,
            "a1",
            &SchemaComputeOutput {
                item_id: "i1".into(),
                schema_id: schema.id.clone(),
                schema_version_id: Some(version.id),
                provider: None,
                model_id: None,
                records: vec![record.clone()],
            },
        )
        .unwrap();
        let id = conn
            .query_row("SELECT id FROM extraction_records", [], |row| row.get(0))
            .unwrap();
        schema.fields.remove(0);
        store_schema_versioned(&conn, &schema, 2).unwrap();
        (conn, id, record)
    }

    fn snapshot(conn: &Connection) -> (Value, Option<String>, String, String) {
        conn.query_row(
            "SELECT record_json, original_record_json, run_id, schema_version_id FROM extraction_records",
            [],
            |row| {
                let json: String = row.get(0)?;
                Ok((serde_json::from_str(&json).unwrap(), row.get(1)?, row.get(2)?, row.get(3)?))
            },
        )
        .unwrap()
    }

    #[test]
    fn corrections_keep_the_first_original_and_use_the_record_version_until_restored() {
        let (mut conn, id, initial) = fixture();
        let before = snapshot(&conn);
        change_record(&mut conn, &id, &initial, Some(initial.clone())).unwrap();
        assert_eq!(snapshot(&conn), before);
        assert!(change_record(&mut conn, &id, &initial, None).is_err());
        assert_eq!(snapshot(&conn), before);

        let draft = json!({"goods":[{"name":null,"lots":[]}],"people":[]});
        change_record(&mut conn, &id, &initial, Some(draft.clone())).unwrap();
        let mut flagged = draft.clone();
        flagged[ISSUES_KEY] = json!([{"field":"goods[0].name","code":"missing_required"},
                                     {"field":"goods","code":"missing_required"}]);
        let mut edited = before.clone();
        edited.0 = flagged.clone();
        edited.1 = Some(initial.to_string());
        assert_eq!(snapshot(&conn), edited);
        assert!(change_record(&mut conn, &id, &draft, Some(initial.clone())).is_err());
        assert!(change_record(&mut conn, &id, &draft, None).is_err());
        assert_eq!(snapshot(&conn), edited);

        edited.0 = json!({"goods":[{"name":"B","lots":[]},{"name":"C","lots":[]}],"people":[]});
        change_record(&mut conn, &id, &flagged, Some(edited.0.clone())).unwrap();
        assert_eq!(snapshot(&conn), edited);
        change_record(&mut conn, &id, &edited.0, None).unwrap();
        assert_eq!(snapshot(&conn), before);
    }

    #[test]
    fn revalidation_preserves_correction_and_rejects_prevalidation_restore() {
        let (mut conn, id, initial) = fixture();
        let before = snapshot(&conn);
        let draft = json!({"goods":[{"name":null,"lots":[]}],"people":[]});
        change_record(&mut conn, &id, &initial, Some(draft.clone())).unwrap();
        let edited = snapshot(&conn);
        assert!(edited.0.get(ISSUES_KEY).is_some());

        // Version 2 dropped goods. Its checks may clear issues but not the children.
        revalidate_schema_records(&conn, "nested").unwrap();
        let mut expected = edited.clone();
        expected.0 = draft;
        assert_eq!(snapshot(&conn), expected);
        assert_eq!(
            change_record(&mut conn, &id, &edited.0, None).unwrap_err(),
            "Extraction record has changed"
        );
        assert_eq!(snapshot(&conn), expected);
        change_record(&mut conn, &id, &expected.0, None).unwrap();
        assert_eq!(snapshot(&conn), before);
    }

    #[test]
    fn numeric_leaves_survive_desktop_round_trip_without_false_conflicts() {
        let (mut conn, id, _) = fixture();
        let stored = json!({"goods":[{"name":"A","lots":[{"qty":12.0,"unit":"Kg"}]}],"people":[]});
        conn.execute(
            "UPDATE extraction_records SET record_json = ?1",
            [stored.to_string()],
        )
        .unwrap();
        let read = |conn: &Connection| {
            page_records(conn, "nested", None, None, &RecordsFilter::default())
                .unwrap()
                .records
                .remove(0)
                .record
        };
        let expected = read(&conn);
        assert_eq!(expected["goods"][0]["lots"][0]["qty"], "12");
        let mut correction = expected.clone();
        correction["goods"][0]["name"] = json!("B");
        change_record(&mut conn, &id, &expected, Some(correction.clone())).unwrap();
        assert_eq!(read(&conn), correction);
        assert!(change_record(&mut conn, &id, &expected, None).is_err());
        change_record(&mut conn, &id, &correction, None).unwrap();
        assert_eq!(snapshot(&conn).0, stored);
    }

    #[test]
    fn malformed_edits_and_unknown_provenance_never_replace_the_record() {
        let (mut conn, id, initial) = fixture();
        let before = snapshot(&conn);
        for invalid in [
            json!({"goods":[]}),
            json!({"goods":[],"people":[],"_issues":[]}),
            json!({"goods":{},"people":[]}),
            json!({"goods":[null],"people":[]}),
            json!({"goods":[{"name":"B","lots":[],"extra":"X"}],"people":[]}),
            json!({"goods":[{"name":42,"lots":[]}],"people":[]}),
            json!({"goods":[],"people":[{"name":"P","info":{"tags":["x",false]}}]}),
        ] {
            assert!(change_record(&mut conn, &id, &initial, Some(invalid)).is_err());
            assert_eq!(snapshot(&conn), before);
        }
        let draft = json!({"goods":[],"people":[]});
        assert!(change_record(&mut conn, "absent", &initial, Some(draft.clone())).is_err());
        assert_eq!(snapshot(&conn), before);
        let mut other = nested_schema();
        other.id = "other".into();
        store_schema_versioned(&conn, &other, 3).unwrap();
        let foreign = latest_schema_version(&conn, "other").unwrap().unwrap();
        for version in [Some(foreign.id), None] {
            conn.execute(
                "UPDATE extraction_records SET schema_version_id = ?1",
                [version],
            )
            .unwrap();
            let changes = conn.total_changes();
            assert!(change_record(&mut conn, &id, &initial, Some(draft.clone())).is_err());
            assert!(change_record(&mut conn, &id, &initial, None).is_err());
            assert_eq!(conn.total_changes(), changes);
        }
    }
}
