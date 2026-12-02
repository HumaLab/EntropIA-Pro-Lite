//! The structural rules of `package-v1.schema.json`, as plain code.
//!
//! A port of the reference validator's `SchemaChecker`: every violation is
//! kept with its JSON pointer and attributed to the package or to one item, so
//! the importer can reject just that item (`schema_violation` scope "paquete o
//! ítem, según el puntero"). Unknown fields are always allowed.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

pub const MAX_FILE_BYTES: u64 = 1_073_741_824;

pub static ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$").unwrap());
static SHA_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{64}$").unwrap());
static PATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^items/[A-Za-z0-9][A-Za-z0-9_.-]{0,99}(/[A-Za-z0-9][A-Za-z0-9_.-]{0,99})+\.(jpg|aac)$",
    )
    .unwrap()
});
static APP_VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.-]+)?$").unwrap());
static LANGUAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z]{2,3}(-[A-Za-z0-9]{2,8})?$").unwrap());
static DATE_TIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(\d{4})-(\d{2})-(\d{2})[Tt ](\d{2}):(\d{2})(?::(\d{2})(?:\.\d{1,9})?)?(?:[Zz]|[+-](\d{2}):?(\d{2}))$",
    )
    .unwrap()
});

/// A JSON integer (a whole number written without a fraction or exponent).
pub fn as_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) if !number.is_f64() => number.as_i64(),
        _ => None,
    }
}

/// An RFC 3339 date-time with a zone (`Z` or an offset).
pub fn is_date_time(value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let Some(caps) = DATE_TIME_RE.captures(text.trim()) else {
        return false;
    };
    let field = |index: usize| -> u32 {
        caps.get(index)
            .map_or(0, |found| found.as_str().parse().unwrap_or(99))
    };
    let (year, month, day) = (field(1), field(2), field(3));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
        && field(4) <= 23
        && field(5) <= 59
        && field(6) <= 59
        && field(7) <= 23
        && field(8) <= 59
}

/// `(pointer, message)` of one violation.
pub type Violation = (String, String);

#[derive(Default)]
pub struct SchemaChecker {
    pub package_errors: Vec<Violation>,
    pub item_errors: BTreeMap<usize, Vec<Violation>>,
}

impl SchemaChecker {
    fn add(&mut self, pointer: impl Into<String>, message: impl Into<String>, item: Option<usize>) {
        let violation = (pointer.into(), message.into());
        match item {
            None => self.package_errors.push(violation),
            Some(index) => self.item_errors.entry(index).or_default().push(violation),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn string(
        &mut self,
        value: &Value,
        pointer: &str,
        item: Option<usize>,
        min: usize,
        max: usize,
        pattern: Option<&Regex>,
        what: &str,
    ) {
        let Some(text) = value.as_str() else {
            self.add(pointer, format!("expected string for {what}"), item);
            return;
        };
        let length = text.chars().count();
        if !(min..=max).contains(&length) {
            self.add(pointer, format!("{what} length out of range"), item);
            return;
        }
        if pattern.is_some_and(|pattern| !pattern.is_match(text)) {
            self.add(pointer, format!("{what} does not match pattern"), item);
        }
    }

    fn integer(
        &mut self,
        value: &Value,
        pointer: &str,
        item: Option<usize>,
        min: Option<i64>,
        max: Option<i64>,
        what: &str,
    ) {
        let Some(number) = as_int(value) else {
            self.add(pointer, format!("expected integer for {what}"), item);
            return;
        };
        if min.is_some_and(|min| number < min) {
            self.add(pointer, format!("{what} below minimum"), item);
        } else if max.is_some_and(|max| number > max) {
            self.add(pointer, format!("{what} above maximum"), item);
        }
    }

    fn boolean(&mut self, value: &Value, pointer: &str, item: Option<usize>, what: &str) {
        if !value.is_boolean() {
            self.add(pointer, format!("expected boolean for {what}"), item);
        }
    }

    fn one_of(
        &mut self,
        value: &Value,
        pointer: &str,
        item: Option<usize>,
        allowed: &[&str],
        what: &str,
    ) {
        if !value.as_str().is_some_and(|text| allowed.contains(&text)) {
            self.add(pointer, format!("{what} not in {allowed:?}"), item);
        }
    }

    fn required(
        &mut self,
        object: &Map<String, Value>,
        base: &str,
        fields: &[&str],
        item: Option<usize>,
    ) {
        for field in fields {
            if !object.contains_key(*field) {
                self.add(format!("{base}/{field}"), "missing required field", item);
            }
        }
    }

    pub fn check(&mut self, manifest: &Value) {
        let Some(root) = manifest.as_object() else {
            self.add("", "manifest root must be an object", None);
            return;
        };
        self.required(root, "", &["schema_version", "app", "batch", "items"], None);
        if let Some(version) = root.get("schema_version") {
            self.integer(version, "/schema_version", None, Some(1), None, "value");
        }
        match root.get("app") {
            Some(Value::Object(app)) => match app.get("version") {
                None => self.add("/app/version", "missing required field", None),
                Some(version) => self.string(
                    version,
                    "/app/version",
                    None,
                    1,
                    50,
                    Some(&APP_VERSION_RE),
                    "app.version",
                ),
            },
            Some(_) => self.add("/app", "app must be an object", None),
            None => {}
        }
        match root.get("batch") {
            Some(Value::Object(batch)) => {
                self.required(batch, "/batch", &["id", "name", "created_at"], None);
                if let Some(id) = batch.get("id") {
                    self.string(id, "/batch/id", None, 1, 64, Some(&ID_RE), "batch.id");
                }
                if let Some(name) = batch.get("name") {
                    self.string(name, "/batch/name", None, 1, 200, None, "value");
                }
                if let Some(created) = batch.get("created_at") {
                    if !is_date_time(created) {
                        self.add(
                            "/batch/created_at",
                            "expected RFC 3339 date-time with zone",
                            None,
                        );
                    }
                }
            }
            Some(_) => self.add("/batch", "batch must be an object", None),
            None => {}
        }
        match root.get("items") {
            Some(Value::Array(items)) => {
                if !(1..=100_000).contains(&items.len()) {
                    self.add("/items", "items length out of range 1..100000", None);
                }
                for (index, item) in items.iter().enumerate() {
                    self.check_item(item, index);
                }
            }
            Some(_) => self.add("/items", "items must be an array", None),
            None => {}
        }
    }

    fn check_metadata(&mut self, metadata: &Value, base: &str, item: Option<usize>) {
        let Some(metadata) = metadata.as_object() else {
            self.add(base, "metadata must be an object", item);
            return;
        };
        match metadata.get("title") {
            None => self.add(format!("{base}/title"), "missing required field", item),
            Some(title) => {
                self.string(title, &format!("{base}/title"), item, 1, 500, None, "title")
            }
        }
        for (field, min, max) in [
            ("description", 1, 5000),
            ("date", 1, 200),
            ("creator", 1, 500),
            ("coverage", 1, 500),
            ("source", 1, 500),
            ("rights", 1, 2000),
        ] {
            if let Some(value) = metadata.get(field) {
                self.string(
                    value,
                    &format!("{base}/{field}"),
                    item,
                    min,
                    max,
                    None,
                    field,
                );
            }
        }
        if let Some(language) = metadata.get("language") {
            self.string(
                language,
                &format!("{base}/language"),
                item,
                1,
                20,
                Some(&LANGUAGE_RE),
                "language",
            );
        }
        if let Some(subject) = metadata.get("subject") {
            match subject.as_array() {
                Some(list) if (1..=100).contains(&list.len()) => {
                    for (k, entry) in list.iter().enumerate() {
                        self.string(
                            entry,
                            &format!("{base}/subject/{k}"),
                            item,
                            1,
                            200,
                            None,
                            "subject",
                        );
                    }
                }
                _ => self.add(
                    format!("{base}/subject"),
                    "subject length out of range 1..100",
                    item,
                ),
            }
        }
    }

    fn check_file(&mut self, entry: &Value, base: &str, item: Option<usize>) {
        let Some(entry) = entry.as_object() else {
            self.add(base, "file must be an object", item);
            return;
        };
        self.required(entry, base, &["path", "role", "sha256", "bytes"], item);
        let role = entry.get("role").and_then(Value::as_str);
        if let Some(value) = entry.get("role") {
            self.one_of(
                value,
                &format!("{base}/role"),
                item,
                &["audio", "edited", "original"],
                "role",
            );
        }
        if let Some(path) = entry.get("path") {
            let pointer = format!("{base}/path");
            match path.as_str() {
                Some(text) if (1..=500).contains(&text.chars().count()) => match role {
                    Some("audio") => {
                        if !text.ends_with(".aac") || !PATH_RE.is_match(text) {
                            self.add(pointer, "audio path must match items/<id>/<file>.aac", item);
                        }
                    }
                    Some("original" | "edited") => {
                        if !text.ends_with(".jpg") || !PATH_RE.is_match(text) {
                            self.add(pointer, "image path must match items/<id>/<file>.jpg", item);
                        }
                    }
                    _ => {
                        if !PATH_RE.is_match(text) {
                            self.add(pointer, "path does not match pattern", item);
                        }
                    }
                },
                _ => self.add(pointer, "path length out of range", item),
            }
        }
        if let Some(sha) = entry.get("sha256") {
            if !sha.as_str().is_some_and(|text| SHA_RE.is_match(text)) {
                self.add(
                    format!("{base}/sha256"),
                    "sha256 does not match pattern",
                    item,
                );
            }
        }
        if let Some(bytes) = entry.get("bytes") {
            self.integer(
                bytes,
                &format!("{base}/bytes"),
                item,
                Some(1),
                Some(MAX_FILE_BYTES as i64),
                "bytes",
            );
        }
        if role == Some("audio") {
            match entry.get("duration_ms") {
                None => self.add(
                    format!("{base}/duration_ms"),
                    "missing required field",
                    item,
                ),
                Some(duration) => self.integer(
                    duration,
                    &format!("{base}/duration_ms"),
                    item,
                    Some(1),
                    Some(86_400_000),
                    "duration_ms",
                ),
            }
        } else if entry.contains_key("duration_ms") {
            self.add(
                format!("{base}/duration_ms"),
                "duration_ms forbidden outside audio",
                item,
            );
        }
    }

    fn check_consent(&mut self, consent: &Value, base: &str, item: Option<usize>) {
        let Some(consent) = consent.as_object() else {
            self.add(base, "consent must be an object", item);
            return;
        };
        self.required(
            consent,
            base,
            &[
                "status",
                "start_ms",
                "marked_later",
                "formula",
                "formula_version",
                "allow_transcription_service",
                "allow_cloud_storage",
            ],
            item,
        );
        if let Some(status) = consent.get("status") {
            self.one_of(
                status,
                &format!("{base}/status"),
                item,
                &["denied", "granted", "pending"],
                "status",
            );
        }
        if let Some(start) = consent.get("start_ms") {
            self.integer(
                start,
                &format!("{base}/start_ms"),
                item,
                Some(0),
                None,
                "start_ms",
            );
        }
        if let Some(end) = consent.get("end_ms") {
            self.integer(
                end,
                &format!("{base}/end_ms"),
                item,
                Some(1),
                None,
                "end_ms",
            );
        }
        if consent.get("status").and_then(Value::as_str) == Some("granted")
            && !consent.contains_key("end_ms")
        {
            self.add(format!("{base}/end_ms"), "missing required field", item);
        }
        for field in [
            "marked_later",
            "allow_transcription_service",
            "allow_cloud_storage",
        ] {
            if let Some(value) = consent.get(field) {
                self.boolean(value, &format!("{base}/{field}"), item, field);
            }
        }
        if let Some(formula) = consent.get("formula") {
            self.string(
                formula,
                &format!("{base}/formula"),
                item,
                1,
                2000,
                None,
                "formula",
            );
        }
        if let Some(version) = consent.get("formula_version") {
            self.integer(
                version,
                &format!("{base}/formula_version"),
                item,
                Some(1),
                None,
                "formula_version",
            );
        }
    }

    fn check_item(&mut self, value: &Value, index: usize) {
        let base = format!("/items/{index}");
        let at = Some(index);
        let Some(item) = value.as_object() else {
            self.add(&base, "item must be an object", at);
            return;
        };
        self.required(
            item,
            &base,
            &["id", "revision", "type", "captured_at", "metadata"],
            at,
        );
        if let Some(id) = item.get("id") {
            self.string(id, &format!("{base}/id"), at, 1, 64, Some(&ID_RE), "id");
        }
        if let Some(revision) = item.get("revision") {
            self.integer(
                revision,
                &format!("{base}/revision"),
                at,
                Some(1),
                None,
                "revision",
            );
        }
        let kind = item.get("type").and_then(Value::as_str);
        if let Some(value) = item.get("type") {
            self.one_of(
                value,
                &format!("{base}/type"),
                at,
                &["document", "interview", "photo"],
                "type",
            );
        }
        if let Some(captured) = item.get("captured_at") {
            if !is_date_time(captured) {
                self.add(
                    format!("{base}/captured_at"),
                    "expected RFC 3339 date-time with zone",
                    at,
                );
            }
        }
        if let Some(metadata) = item.get("metadata") {
            self.check_metadata(metadata, &format!("{base}/metadata"), at);
        }
        let forbid = |checker: &mut Self, fields: &[&str], kind: &str| {
            for field in fields {
                if item.contains_key(*field) {
                    checker.add(
                        format!("{base}/{field}"),
                        format!("{field} forbidden on {kind}"),
                        at,
                    );
                }
            }
        };
        match kind {
            Some("document") => {
                if !item.contains_key("pages") {
                    self.add(format!("{base}/pages"), "missing required field", at);
                }
                forbid(
                    self,
                    &["files", "participants", "consent", "markers"],
                    "document",
                );
                match item.get("pages") {
                    Some(Value::Array(pages)) => {
                        if pages.is_empty() {
                            self.add(format!("{base}/pages"), "pages must not be empty", at);
                        }
                        for (p, page) in pages.iter().enumerate() {
                            self.check_page(page, &format!("{base}/pages/{p}"), at);
                        }
                    }
                    Some(_) => self.add(format!("{base}/pages"), "pages must be an array", at),
                    None => {}
                }
            }
            Some("photo") => {
                if !item.contains_key("files") {
                    self.add(format!("{base}/files"), "missing required field", at);
                }
                forbid(
                    self,
                    &["pages", "participants", "consent", "markers"],
                    "photo",
                );
                self.check_files_list(item.get("files"), &base, at);
            }
            Some("interview") => {
                if !item.contains_key("files") {
                    self.add(format!("{base}/files"), "missing required field", at);
                }
                if !item.contains_key("consent") {
                    self.add(format!("{base}/consent"), "missing required field", at);
                }
                if item.contains_key("pages") {
                    self.add(format!("{base}/pages"), "pages forbidden on interview", at);
                }
                self.check_files_list(item.get("files"), &base, at);
                if let Some(consent) = item.get("consent") {
                    self.check_consent(consent, &format!("{base}/consent"), at);
                }
                self.check_participants(item.get("participants"), &base, at);
                self.check_markers(item.get("markers"), &base, at);
            }
            _ => {}
        }
    }

    fn check_participants(&mut self, value: Option<&Value>, base: &str, at: Option<usize>) {
        let Some(value) = value else { return };
        let Some(list) = value.as_array() else {
            self.add(
                format!("{base}/participants"),
                "participants must be an array",
                at,
            );
            return;
        };
        for (k, entry) in list.iter().enumerate() {
            let sub = format!("{base}/participants/{k}");
            let Some(entry) = entry.as_object() else {
                self.add(&sub, "participant must be an object", at);
                continue;
            };
            self.required(entry, &sub, &["name", "role"], at);
            if let Some(name) = entry.get("name") {
                self.string(name, &format!("{sub}/name"), at, 1, 200, None, "name");
            }
            if let Some(role) = entry.get("role") {
                self.one_of(
                    role,
                    &format!("{sub}/role"),
                    at,
                    &["interviewee", "interviewer"],
                    "role",
                );
            }
        }
    }

    fn check_markers(&mut self, value: Option<&Value>, base: &str, at: Option<usize>) {
        let Some(value) = value else { return };
        let Some(list) = value.as_array() else {
            self.add(format!("{base}/markers"), "markers must be an array", at);
            return;
        };
        for (k, marker) in list.iter().enumerate() {
            let sub = format!("{base}/markers/{k}");
            let Some(marker) = marker.as_object() else {
                self.add(&sub, "marker must be an object", at);
                continue;
            };
            self.required(marker, &sub, &["ms", "text"], at);
            if let Some(ms) = marker.get("ms") {
                self.integer(ms, &format!("{sub}/ms"), at, Some(0), None, "ms");
            }
            if let Some(text) = marker.get("text") {
                self.string(text, &format!("{sub}/text"), at, 1, 500, None, "text");
            }
        }
    }

    fn check_files_list(&mut self, files: Option<&Value>, base: &str, at: Option<usize>) {
        let Some(files) = files else { return };
        match files.as_array() {
            Some(list) if (1..=2).contains(&list.len()) => {
                for (k, entry) in list.iter().enumerate() {
                    self.check_file(entry, &format!("{base}/files/{k}"), at);
                }
            }
            _ => self.add(
                format!("{base}/files"),
                "files length out of range 1..2",
                at,
            ),
        }
    }

    fn check_page(&mut self, page: &Value, base: &str, at: Option<usize>) {
        let Some(page) = page.as_object() else {
            self.add(base, "page must be an object", at);
            return;
        };
        self.required(page, base, &["page_id", "files"], at);
        if let Some(id) = page.get("page_id") {
            self.string(
                id,
                &format!("{base}/page_id"),
                at,
                1,
                64,
                Some(&ID_RE),
                "page_id",
            );
        }
        match page.get("files") {
            Some(Value::Array(list)) => {
                if (1..=2).contains(&list.len()) {
                    for (k, entry) in list.iter().enumerate() {
                        self.check_file(entry, &format!("{base}/files/{k}"), at);
                    }
                } else {
                    self.add(
                        format!("{base}/files"),
                        "files length out of range 1..2",
                        at,
                    );
                }
            }
            Some(_) => self.add(format!("{base}/files"), "files must be an array", at),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_times_need_a_zone_and_a_real_day() {
        for good in [
            "2026-11-23T10:15:00-03:00",
            "2026-11-23T10:15:00Z",
            "2024-02-29T00:00:00.5+00:00",
        ] {
            assert!(is_date_time(&Value::from(good)), "{good}");
        }
        for bad in [
            "2026-11-23T10:15:00",
            "2026-02-30T10:15:00Z",
            "2026-11-23",
            "x",
        ] {
            assert!(!is_date_time(&Value::from(bad)), "{bad}");
        }
    }

    #[test]
    fn a_float_is_not_an_integer() {
        assert_eq!(as_int(&serde_json::json!(3)), Some(3));
        assert_eq!(as_int(&serde_json::json!(3.0)), None);
        assert_eq!(as_int(&serde_json::json!(true)), None);
    }
}
