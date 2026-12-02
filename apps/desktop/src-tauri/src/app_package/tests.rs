//! The contract's own examples (`spec/examples`, copied as fixtures): every
//! valid package passes and every invalid one fails with the code and scope
//! `expected.json` gives it.

use std::path::PathBuf;

use serde_json::Value;

use super::digest::{ack, item_digest};
use super::*;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/app-package")
}

fn expected() -> serde_json::Map<String, Value> {
    let text = std::fs::read_to_string(fixtures().join("expected.json")).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    value["files"].as_object().unwrap().clone()
}

/// The limits an example is checked with: its `validator_flags`, if any.
fn limits_for(entry: &Value) -> Limits {
    let mut limits = Limits::default();
    for flag in entry["validator_flags"].as_array().into_iter().flatten() {
        let (name, value) = flag.as_str().unwrap().split_once('=').unwrap();
        let value: u64 = value.parse().unwrap();
        match name {
            "--max-file-bytes" => limits.max_file_bytes = value,
            "--max-manifest-bytes" => limits.max_manifest_bytes = value,
            "--max-tag-file-bytes" => limits.max_tag_file_bytes = value,
            "--max-entries" => limits.max_entries = value,
            "--max-total-bytes" => limits.max_total_bytes = value,
            other => panic!("unknown validator flag {other}"),
        }
    }
    limits
}

fn describe(report: &Report) -> String {
    format!(
        "package {:?}; items {:?}",
        report.package_errors,
        report
            .items
            .iter()
            .map(|item| (&item.id, item.status, &item.errors))
            .collect::<Vec<_>>()
    )
}

#[test]
fn every_invalid_example_fails_with_its_code_and_scope() {
    let mut checked = 0;
    for (name, entry) in expected() {
        if entry["result"] != "rejected" {
            continue;
        }
        let report = validate(&fixtures().join(&name), &limits_for(&entry));
        let code = entry["code"].as_str().unwrap();
        match entry["scope"].as_str().unwrap() {
            "package" => {
                assert_eq!(
                    report.package_errors.first().map(|issue| issue.code),
                    Some(code),
                    "{name}: {}",
                    describe(&report)
                );
            }
            "item" => {
                assert!(
                    report.package_errors.is_empty(),
                    "{name}: an item error must not reject the package: {}",
                    describe(&report)
                );
                let rejected: Vec<&ItemReport> = report
                    .items
                    .iter()
                    .filter(|item| item.status == ItemStatus::Rejected)
                    .collect();
                assert!(!rejected.is_empty(), "{name}: no item rejected");
                for item in &rejected {
                    assert_eq!(item.code(), Some(code), "{name}: {}", describe(&report));
                }
                if let Some(id) = entry["item"].as_str() {
                    assert!(
                        rejected.iter().any(|item| item.id == id),
                        "{name}: {id} not rejected"
                    );
                }
            }
            other => panic!("{name}: unknown scope {other}"),
        }
        checked += 1;
    }
    assert_eq!(checked, 40);
}

#[test]
fn every_valid_example_passes_with_its_digests_and_ack() {
    let mut checked = 0;
    for (name, entry) in expected() {
        if entry["result"] != "valid" {
            continue;
        }
        let report = validate(&fixtures().join(&name), &Limits::default());
        assert!(
            report.package_errors.is_empty(),
            "{name}: {}",
            describe(&report)
        );
        assert!(
            report
                .items
                .iter()
                .all(|item| item.status != ItemStatus::Rejected),
            "{name}: {}",
            describe(&report)
        );
        let skipped: Vec<(String, String)> = report
            .items
            .iter()
            .filter(|item| item.status == ItemStatus::Skipped)
            .map(|item| (item.id.clone(), item.consent.clone().unwrap()))
            .collect();
        let expected_skipped: Vec<(String, String)> = entry["skipped"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                (
                    s["id"].as_str().unwrap().into(),
                    s["consent"].as_str().unwrap().into(),
                )
            })
            .collect();
        assert_eq!(skipped, expected_skipped, "{name}");

        let manifest = report.manifest.as_ref().unwrap();
        let items = manifest["items"].as_array().unwrap();
        for item in items {
            let id = item["id"].as_str().unwrap();
            assert_eq!(
                item_digest(item),
                entry["digests"][id],
                "{name}: digest of {id}"
            );
        }
        let imported = report
            .items
            .iter()
            .filter(|item| item.status == ItemStatus::Ok)
            .map(|item| {
                (
                    item.id.as_str(),
                    items[item.index]["revision"].as_i64().unwrap(),
                )
            });
        assert_eq!(ack(imported), entry["ack"], "{name}: ack");
        checked += 1;
    }
    assert_eq!(checked, 5);
}

#[test]
fn the_fingerprint_is_the_first_eight_hex_of_the_bag_manifest() {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let path = fixtures().join("valid/photo.entropia.zip");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name("manifest-sha256.txt")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let expected = hex::encode(Sha256::digest(&bytes))[..8].to_string();
    let report = validate(&path, &Limits::default());
    assert_eq!(report.fingerprint.as_deref(), Some(expected.as_str()));
}
