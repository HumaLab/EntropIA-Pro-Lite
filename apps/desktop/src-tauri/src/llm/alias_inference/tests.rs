use super::*;
use crate::settings::set_setting;
use GenerationFlow::{Ner, Triplets};

fn custom_db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .unwrap();
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/private",
    )
    .unwrap();
    set_setting(&db, "openrouter_model_custom_server", "custom-model").unwrap();
    db
}

#[test]
fn preview_binds_the_full_route_but_discloses_only_the_origin() {
    let db = custom_db();
    let original = preview(&db, Ner).unwrap();
    assert_eq!(original.endpoint, "https://example.test");
    assert_eq!(original.provider, "custom");
    assert_eq!(original.model, "custom-model");
    assert!(!format!("{original:?}").contains("private"));
    assert_ne!(original, preview(&db, Triplets).unwrap());
    // Preparing the future is synchronous. Never poll it in these tests.
    assert!(infer(&db, &original, "Ana".into()).is_ok());
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/other",
    )
    .unwrap();
    assert_ne!(original, preview(&db, Ner).unwrap());
    assert!(matches!(infer(&db, &original, "Ana".into()), Err(e) if e == "alias_route_changed"));
    set_setting(
        &db,
        "openai_compatible_base_url",
        "https://example.test/private",
    )
    .unwrap();
    set_setting(&db, "openrouter_ner_model_custom_server", "changed").unwrap();
    assert_ne!(original, preview(&db, Ner).unwrap());
    assert!(matches!(infer(&db, &original, "Ana".into()), Err(e) if e == "alias_route_changed"));
    set_setting(&db, "ner_provider", "local").unwrap();
    assert!(infer(&db, &original, "Ana".into()).is_err());
}

#[test]
fn unsafe_routes_are_rejected_without_echoing_the_url() {
    let db = custom_db();
    for url in [
        "https://user:private@example.test",
        "https://example.test/?key=private",
        "bad private",
    ] {
        set_setting(&db, "openai_compatible_base_url", url).unwrap();
        assert!(!preview(&db, Ner).unwrap_err().contains("private"));
    }
}

#[test]
fn no_partial_or_salvaged_replacements() {
    for (flow, member) in [
        (Ner, r#"{"value":"Ana","type":"PER"}"#),
        (
            Triplets,
            r#"{"subject":"Ana","predicate":"visita","object":"Lima"}"#,
        ),
    ] {
        for raw in [
            format!("[{member},{{}}]"),
            format!("[{member}"),
            "[] extra".into(),
            "[[]".into(),
        ] {
            assert!(parse(flow, "Ana visita Lima", &raw, "m").is_err(), "{raw}");
        }
        for count in [0, 1] {
            let raw = if count == 0 {
                "[]".into()
            } else {
                format!("[{member}]")
            };
            match parse(flow, "Ana visita Lima", &raw, "m").unwrap() {
                Output::Entities(rows) => {
                    assert_eq!(flow, Ner);
                    assert_eq!(rows.len(), count);
                    if count == 1 {
                        assert_eq!(rows[0].model_name.as_deref(), Some("m"));
                        assert_eq!((rows[0].start_offset, rows[0].end_offset), (0, 3));
                    }
                }
                Output::Triples(rows) => {
                    assert_eq!(flow, Triplets);
                    assert_eq!(rows.len(), count);
                }
            }
        }
    }
}

#[test]
fn rejects_positional_arrays_as_replacement_members() {
    for (flow, raw) in [
        (Ner, r#"[["Ana","PER",null,null,null]]"#),
        (Triplets, r#"[["Ana","visita","Lima",null]]"#),
    ] {
        assert!(matches!(
            parse(flow, "Ana visita Lima", raw, "m"),
            Err(e) if e == INVALID_RESPONSE
        ));
    }
}

#[test]
fn invalid_members_are_not_empty_successes() {
    for raw in [
        r#"[{"value":"Ana","type":"unknown"}]"#,
        r#"[{"value":"Ana","type":"PER","confidence":2}]"#,
        r#"[{"value":"Ana","type":"PER","start_offset":1,"end_offset":6}]"#,
        r#"[{"value":"Otra","type":"PER"}]"#,
    ] {
        assert!(parse(Ner, "Ana", raw, "m").is_err(), "{raw}");
    }
    assert!(parse(
        Triplets,
        "Ana",
        r#"[{"subject":"Ana","predicate":" ","object":"Lima"}]"#,
        "m"
    )
    .is_err());
}
