//! Behavior of the ingest service over an archive built by the real migrations
//! and real files in temporary folders.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::ingest::*;
use crate::automation::test_archive::{seeded_archive, ALFA, BETA};

struct Fixture {
    _root: tempfile::TempDir,
    data_dir: PathBuf,
    inbox: PathBuf,
    conn: Connection,
}

/// An archive whose data directory is `root/data`, and an enabled folder
/// `root/inbox` outside it.
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let data_dir = root.path().join("data");
    let inbox = root.path().join("inbox");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&inbox).unwrap();
    let conn = crate::db::open::open_archive_connection(&seeded_archive(&data_dir)).unwrap();
    Fixture {
        data_dir: std::fs::canonicalize(&data_dir).unwrap(),
        inbox: crate::bibliography::attachment::plain_canonical(&inbox).unwrap(),
        _root: root,
        conn,
    }
}

impl Fixture {
    fn folders(&self) -> Vec<ImportFolder> {
        vec![ImportFolder {
            path: self.inbox.clone(),
            recursive: false,
        }]
    }

    /// The same folder with the subfolders option on.
    fn recursive_folders(&self) -> Vec<ImportFolder> {
        vec![ImportFolder {
            path: self.inbox.clone(),
            recursive: true,
        }]
    }

    fn write(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.inbox.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }

    fn check(&self, path: &str) -> Result<SourceFile, String> {
        check_source(
            path,
            &self.folders(),
            &self.data_dir,
            &SourceLimits::default(),
        )
    }

    /// The app's own check: the owner chose the path, so no folder is needed.
    fn app_check(&self, path: &str) -> Result<SourceFile, String> {
        check_app_source(path, &self.data_dir, &SourceLimits::default())
    }

    /// A file written inside the data directory, such as one the app staged
    /// for the Internet Archive, the Navegador copy or the sample collection.
    fn write_in_data(&self, relative: &str, bytes: &[u8]) -> String {
        let path = self.data_dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }

    fn items_in(&self, collection: &str) -> i64 {
        self.conn
            .query_row(
                "SELECT count(*) FROM items WHERE collection_id = ?1",
                [collection],
                |row| row.get(0),
            )
            .unwrap()
    }
}

/// One asset row: id, path, sort index, parent, page number.
type AssetRow = (String, String, i64, Option<String>, Option<i64>);

/// A PDF with `count` pages of long, plain-language text: every page passes
/// the executor's `is_quality_text` rule, so S4 stores it as native text.
fn pdf_with_rich_pages(count: u32) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut document = Document::with_version("1.5");
    let font = document.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources = document.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let pages_id = document.new_object_id();
    let kids: Vec<Object> = (0..count)
        .map(|index| {
            let line = format!(
                "El cabildo de Buenos Aires sesiono en asamblea general el dia veinticinco de mayo MARCADORPAGINA{index} fin del acta capitular"
            );
            let content = document.add_object(Stream::new(
                dictionary! {},
                format!("BT /F1 12 Tf 20 100 Td ({line}) Tj ET").into_bytes(),
            ));
            document
                .add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                    "Resources" => resources,
                    "Contents" => content,
                })
                .into()
        })
        .collect();
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => count as i64, "Kids" => kids,
        }),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    bytes
}

/// A one-page PDF lopdf splits fine but the text parser cannot read: its font
/// uses a custom encoding with no ToUnicode map, so decoding the text layer
/// fails (a panic the parser contains into an error) while the page
/// structure stays intact.
fn pdf_with_undecodable_page() -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, ObjectId, Stream};
    let mut document = Document::with_version("1.5");
    let differences: Vec<Object> = vec![42.into()];
    let font = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => dictionary! { "BaseEncoding" => "NoSuchEncoding", "Differences" => differences },
    });
    let resources = document.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let pages_id: ObjectId = document.new_object_id();
    let content = document.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 12 Tf 20 100 Td <010203010203> Tj ET".to_vec(),
    ));
    let page: Object = document
        .add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources,
            "Contents" => content,
        })
        .into();
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => 1_i64, "Kids" => vec![page],
        }),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    bytes
}

/// S4: a PDF whose text layer is usable stores that text at import, one
/// native extraction per page, exactly as the OCR executor would publish it.
#[test]
fn importing_a_pdf_with_a_usable_text_layer_stores_native_text_at_once() {
    let f = fixture();
    let path = f.write("Actas.pdf", &pdf_with_rich_pages(2));
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported {
        item_id, assets, ..
    } = import_file(
        &f.conn,
        &f.data_dir,
        BETA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap()
    else {
        panic!("expected an import");
    };
    assert_eq!(assets, 3, "the original plus two pages");

    let mut statement = f
        .conn
        .prepare(
            "SELECT id, path, page_number FROM assets
             WHERE item_id = ?1 AND parent_asset_id IS NOT NULL ORDER BY page_number",
        )
        .unwrap();
    let pages: Vec<(String, String, i64)> = statement
        .query_map([&item_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(pages.len(), 2);
    for (index, (asset_id, asset_path, page_number)) in pages.iter().enumerate() {
        assert_eq!(*page_number, index as i64 + 1);
        let (method, text, source_path, source_sha256): (
            String,
            String,
            Option<String>,
            Option<String>,
        ) = f
            .conn
            .query_row(
                "SELECT method, text_content, source_path, source_sha256
                 FROM extractions WHERE asset_id = ?1",
                [asset_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(method, "native", "page {page_number}: stored as native");
        assert!(
            text.contains(&format!("MARCADORPAGINA{index}")),
            "page {page_number}: its own text, got {text:?}"
        );
        // The stamp is the page file the asset points to, as the executor's
        // native result stamps the file it read.
        assert_eq!(source_path.as_deref(), Some(asset_path.as_str()));
        let on_disk = crate::asset_history::sha256_file(&f.data_dir.join(asset_path)).unwrap();
        assert_eq!(source_sha256.as_deref(), Some(on_disk.as_str()));
        let (process, tool): (String, String) = f
            .conn
            .query_row(
                "SELECT process, tool FROM asset_process_events
                 WHERE asset_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [asset_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(process, "ocr");
        assert_eq!(tool, "pdfium (capa de texto del PDF)");
    }
    // The container keeps no extraction of its own.
    let parent: String = f
        .conn
        .query_row(
            "SELECT id FROM assets WHERE item_id = ?1 AND parent_asset_id IS NULL",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    let parent_extractions: i64 = f
        .conn
        .query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id = ?1",
            [&parent],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(parent_extractions, 0);
}

/// S4: a page without a usable layer (too little text to be quality) imports
/// exactly as before: no extraction, no failure.
#[test]
fn importing_a_pdf_without_a_usable_text_layer_stores_no_text() {
    let f = fixture();
    // "Pagina 0" is far below the quality bar, like a scanned page.
    let path = f.write("Corta.pdf", &pdf_with_pages(1));
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported {
        item_id, assets, ..
    } = import_file(
        &f.conn,
        &f.data_dir,
        BETA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap()
    else {
        panic!("expected an import");
    };
    assert_eq!(assets, 2, "the original plus one page");
    let page: String = f
        .conn
        .query_row(
            "SELECT id FROM assets WHERE item_id = ?1 AND parent_asset_id IS NOT NULL",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    let extractions: i64 = f
        .conn
        .query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id = ?1",
            [&page],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(extractions, 0, "no usable layer, no extraction");
}

/// S4: a text layer that cannot be read never fails the import: the page
/// imports without text, like a scan.
#[test]
fn an_unreadable_text_layer_never_fails_the_import() {
    let bytes = pdf_with_undecodable_page();
    assert!(
        crate::ocr::pdf::extract_pdf_text(&bytes).is_err(),
        "the fixture must actually break the text parser"
    );
    // The import reads the split page files, not the source: the broken
    // encoding must survive the split for this test to exercise the
    // failure path instead of the empty-layer one.
    let pages = crate::ocr::pdf::split_pdf_to_single_page_bytes(&bytes).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(
        crate::ocr::pdf::extract_pdf_text(&pages[0].1).is_err(),
        "the split page must break the text parser too"
    );
    let f = fixture();
    let path = f.write("Danada.pdf", &bytes);
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported { item_id, .. } = import_file(
        &f.conn,
        &f.data_dir,
        BETA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap() else {
        panic!("expected an import");
    };
    let page: String = f
        .conn
        .query_row(
            "SELECT id FROM assets WHERE item_id = ?1 AND parent_asset_id IS NOT NULL",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    let extractions: i64 = f
        .conn
        .query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id = ?1",
            [&page],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(extractions, 0, "the broken layer leaves no text behind");
}

/// S4: pages stored as native at import read as already done, so a batch
/// without "Incluir texto nativo" skips them instead of re-running OCR.
#[test]
fn imported_native_pages_read_as_already_done() {
    use crate::processing::eligibility::{ocr_decision, OcrDecision};
    let f = fixture();
    let path = f.write("Actas.pdf", &pdf_with_rich_pages(2));
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported { item_id, .. } = import_file(
        &f.conn,
        &f.data_dir,
        BETA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap() else {
        panic!("expected an import");
    };
    let mut statement = f
        .conn
        .prepare("SELECT id FROM assets WHERE item_id = ?1 AND parent_asset_id IS NOT NULL")
        .unwrap();
    let pages: Vec<String> = statement
        .query_map([&item_id], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(pages.len(), 2);
    for page in &pages {
        assert_eq!(
            ocr_decision(&f.conn, page).unwrap(),
            OcrDecision::AlreadyDone {
                method: "native".to_string()
            },
            "{page}: a batch without native inclusion skips it"
        );
    }
}
/// A PDF with `count` pages of text, built in memory.
fn pdf_with_pages(count: u32) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut document = Document::with_version("1.5");
    let font = document.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources = document.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let pages_id = document.new_object_id();
    let kids: Vec<Object> = (0..count)
        .map(|index| {
            let content = document.add_object(Stream::new(
                dictionary! {},
                format!("BT /F1 12 Tf 20 100 Td (Pagina {index}) Tj ET").into_bytes(),
            ));
            document
                .add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                    "Resources" => resources,
                    "Contents" => content,
                })
                .into()
        })
        .collect();
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => count as i64, "Kids" => kids,
        }),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn file_kinds_follow_the_apps_own_list() {
    for (name, kind) in [
        ("carta.PDF", Some(FileKind::Pdf)),
        ("foto.jpeg", Some(FileKind::Image)),
        ("scan.tif", Some(FileKind::Image)),
        ("entrevista.m4a", Some(FileKind::Audio)),
        // The app's own audio list includes `ogg`, so an import that used to
        // accept it keeps accepting it now that the service does the work.
        ("entrevista.ogg", Some(FileKind::Audio)),
        // A WhatsApp voice note saved on its own (audit 1.8.1, item 15).
        ("nota-de-voz.OPUS", Some(FileKind::Audio)),
        ("notas.txt", None),
        ("sin_extension", None),
    ] {
        assert_eq!(classify(Path::new(name)), kind, "{name}");
    }
}

/// The frontend's lists in `lib/file-import.ts` and [`classify`] must agree:
/// a file the picker offers and the service refuses (or the reverse) is a
/// silent import failure.
#[test]
fn classify_agrees_with_the_frontend_lists() {
    let source = include_str!("../../../src/lib/file-import.ts");
    let list = |name: &str| -> Vec<String> {
        let start = source
            .find(&format!("const {name} = ["))
            .unwrap_or_else(|| panic!("{name} is no longer in file-import.ts"));
        let rest = &source[start..];
        let body = &rest[rest.find('[').unwrap() + 1..rest.find(']').unwrap()];
        body.split(',')
            .map(|entry| entry.trim().trim_matches('\'').to_string())
            .filter(|entry| !entry.is_empty())
            .collect()
    };
    let images = list("SUPPORTED_IMAGES");
    let audio = list("SUPPORTED_AUDIO");
    assert!(audio.contains(&"opus".to_string()), "{audio:?}");
    for ext in &images {
        assert_eq!(
            classify(Path::new(&format!("a.{ext}"))),
            Some(FileKind::Image),
            "{ext}"
        );
    }
    for ext in &audio {
        assert_eq!(
            classify(Path::new(&format!("a.{ext}"))),
            Some(FileKind::Audio),
            "{ext}"
        );
    }
    assert_eq!(classify(Path::new("a.pdf")), Some(FileKind::Pdf));
}

#[test]
fn a_supported_file_directly_in_an_enabled_folder_is_accepted() {
    let f = fixture();
    let path = f.write("Carta de Sarmiento.pdf", b"%PDF-1.4 x");
    let source = f.check(&path).unwrap();
    assert_eq!(source.name, "Carta de Sarmiento.pdf");
    assert_eq!(source.kind, FileKind::Pdf);
    assert_eq!(source.size_bytes, 10);
    // The real path is kept as the OS spells it (verbatim on Windows, which
    // allows long paths for the copy); what the app records is the plain form.
    assert_eq!(
        crate::path_utils::normalize_windows_path(&source.path),
        f.inbox.join("Carta de Sarmiento.pdf")
    );
    assert_eq!(
        original_path(&source),
        f.inbox.join("Carta de Sarmiento.pdf").to_string_lossy()
    );
    assert!(source.modified_at.is_some());
}

#[test]
fn files_outside_an_enabled_folder_or_in_the_archive_are_refused() {
    let f = fixture();
    std::fs::create_dir(f.inbox.join("sub")).unwrap();
    std::fs::write(f.inbox.join("sub").join("a.pdf"), b"%PDF").unwrap();
    std::fs::write(f.data_dir.join("b.pdf"), b"%PDF").unwrap();
    let outside = f._root.path().join("c.pdf");
    std::fs::write(&outside, b"%PDF").unwrap();
    for (path, reason) in [
        (f.inbox.join("sub").join("a.pdf"), "not_in_folder"),
        (f.data_dir.join("b.pdf"), "in_archive"),
        (outside.clone(), "not_in_folder"),
        (f.inbox.join("missing.pdf"), "missing"),
        (f.inbox.join("sub"), "not_a_file"),
        (PathBuf::from(f.write("notas.txt", b"x")), "unsupported"),
    ] {
        let error = f.check(&path.to_string_lossy()).unwrap_err();
        assert!(error.starts_with(reason), "{}: {error}", path.display());
    }
}

/// An enabled folder that holds the archive itself never exposes it.
#[test]
fn the_archive_is_refused_even_inside_an_enabled_folder() {
    let f = fixture();
    let parent = f.data_dir.parent().unwrap().to_path_buf();
    std::fs::write(f.data_dir.join("x.pdf"), b"%PDF").unwrap();
    std::fs::write(parent.join("ok.pdf"), b"%PDF").unwrap();
    let folders = vec![
        ImportFolder {
            path: parent.clone(),
            recursive: false,
        },
        ImportFolder {
            path: f.data_dir.clone(),
            recursive: false,
        },
    ];
    let limits = SourceLimits::default();
    assert!(check_source(
        &parent.join("ok.pdf").to_string_lossy(),
        &folders,
        &f.data_dir,
        &limits
    )
    .is_ok());
    let inside = check_source(
        &f.data_dir.join("x.pdf").to_string_lossy(),
        &folders,
        &f.data_dir,
        &limits,
    )
    .unwrap_err();
    assert!(inside.starts_with("in_archive"), "{inside}");
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_out_of_the_folder_is_refused() {
    let f = fixture();
    let outside = f._root.path().join("secreto.pdf");
    std::fs::write(&outside, b"%PDF").unwrap();
    std::os::unix::fs::symlink(&outside, f.inbox.join("enlace.pdf")).unwrap();
    let error = f
        .check(&f.inbox.join("enlace.pdf").to_string_lossy())
        .unwrap_err();
    assert!(error.starts_with("not_in_folder"), "{error}");
}

#[test]
fn a_file_over_the_size_cap_is_refused() {
    let f = fixture();
    let path = f.write("grande.pdf", b"%PDF-1.4 0123456789");
    let error = check_source(
        &path,
        &f.folders(),
        &f.data_dir,
        &SourceLimits { max_bytes: 4 },
    )
    .unwrap_err();
    assert!(error.starts_with("too_large"), "{error}");
}

#[test]
fn listing_a_folder_shows_its_supported_files_by_name() {
    let f = fixture();
    f.write("b.pdf", b"%PDF");
    f.write("a.jpg", b"jpg");
    f.write("c.txt", b"x");
    std::fs::create_dir(f.inbox.join("sub")).unwrap();
    std::fs::write(f.inbox.join("sub").join("d.pdf"), b"%PDF").unwrap();
    let listing = list_folder(&f.inbox, &f.folders(), &f.data_dir, 500).unwrap();
    let names: Vec<&str> = listing
        .files
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    assert_eq!(names, vec!["a.jpg", "b.pdf"]);
    assert!(!listing.truncated);
    let capped = list_folder(&f.inbox, &f.folders(), &f.data_dir, 1).unwrap();
    assert_eq!(capped.files.len(), 1);
    assert!(capped.truncated);
    let refused = list_folder(&f.inbox.join("sub"), &f.folders(), &f.data_dir, 500).unwrap_err();
    assert!(refused.starts_with("not_enabled"), "{refused}");
}

#[test]
fn importing_an_image_creates_an_item_with_its_copy_and_provenance() {
    let f = fixture();
    let path = f.write("Retrato de Mitre.jpg", b"jpeg bytes");
    let source = f.check(&path).unwrap();
    let outcome = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap();
    let ImportOutcome::Imported {
        item_id,
        title,
        assets,
    } = outcome
    else {
        panic!("expected an import, got {outcome:?}");
    };
    assert_eq!(title, "Retrato de Mitre");
    assert_eq!(assets, 1);
    let (stored_title, metadata): (String, String) = f
        .conn
        .query_row(
            "SELECT title, metadata FROM items WHERE id = ?1 AND collection_id = ?2",
            [&item_id, ALFA],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(stored_title, "Retrato de Mitre");
    let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
    let provenance = &metadata["__entropia_file_metadata"];
    assert_eq!(provenance["originalName"], "Retrato de Mitre.jpg");
    assert_eq!(provenance["originalPath"], path);
    assert_eq!(provenance["sizeBytes"], 10);
    assert_eq!(provenance["isFile"], true);
    let (asset_path, kind, size): (String, String, i64) = f
        .conn
        .query_row(
            "SELECT path, type, size FROM assets WHERE item_id = ?1",
            [&item_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert!(
        asset_path.starts_with(&format!("assets/{ALFA}/{item_id}/")),
        "stored as the relative key: {asset_path}"
    );
    assert!(asset_path.ends_with("_Retrato de Mitre.jpg"));
    assert_eq!(kind, "image");
    assert_eq!(size, 10);
    assert_eq!(
        std::fs::read(f.data_dir.join(&asset_path)).unwrap(),
        b"jpeg bytes"
    );
    let found: i64 = f
        .conn
        .query_row(
            "SELECT count(*) FROM fts_items f JOIN items i ON i.rowid = f.rowid
             WHERE fts_items MATCH 'mitre' AND i.id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(found, 1, "the title is searchable at once");
}

#[test]
fn importing_a_pdf_keeps_the_original_and_adds_one_asset_per_page() {
    let f = fixture();
    let path = f.write("Actas.pdf", &pdf_with_pages(3));
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported {
        item_id, assets, ..
    } = import_file(
        &f.conn,
        &f.data_dir,
        BETA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap()
    else {
        panic!("expected an import");
    };
    assert_eq!(assets, 4, "the original plus three pages");
    let mut statement = f
        .conn
        .prepare(
            "SELECT id, path, sort_index, parent_asset_id, page_number FROM assets
             WHERE item_id = ?1 ORDER BY parent_asset_id IS NOT NULL, sort_index",
        )
        .unwrap();
    let rows: Vec<AssetRow> = statement
        .query_map([&item_id], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let parent = &rows[0];
    assert_eq!(parent.3, None);
    assert_eq!(parent.4, None);
    for (index, page) in rows[1..].iter().enumerate() {
        assert_eq!(page.2, index as i64, "sort index follows the page");
        assert_eq!(page.3.as_deref(), Some(parent.0.as_str()));
        assert_eq!(page.4, Some(index as i64 + 1));
        assert!(f.data_dir.join(&page.1).is_file(), "{}", page.1);
    }
}

#[test]
fn the_same_unchanged_file_is_not_imported_twice_into_a_collection() {
    let f = fixture();
    let path = f.write("Carta.pdf", &pdf_with_pages(1));
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported { item_id, .. } = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap() else {
        panic!("expected an import");
    };
    let before = f.items_in(ALFA);
    assert_eq!(
        import_file(
            &f.conn,
            &f.data_dir,
            ALFA,
            &source,
            &ImportOverrides::default()
        )
        .unwrap(),
        ImportOutcome::Duplicate { item_id }
    );
    assert_eq!(f.items_in(ALFA), before);
    assert!(
        matches!(
            import_file(
                &f.conn,
                &f.data_dir,
                BETA,
                &source,
                &ImportOverrides::default()
            )
            .unwrap(),
            ImportOutcome::Imported { .. }
        ),
        "another collection may hold its own copy"
    );
}

#[test]
fn a_failed_import_leaves_no_item_and_no_files() {
    let f = fixture();
    let path = f.write("Roto.pdf", b"%PDF-1.4 not really a pdf");
    let source = f.check(&path).unwrap();
    let before = f.items_in(ALFA);
    let error = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap_err();
    assert!(!error.is_empty());
    assert_eq!(f.items_in(ALFA), before);
    let leftovers = std::fs::read_dir(f.data_dir.join("assets").join(ALFA))
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "the item's folder was removed");
}

#[test]
fn importing_into_an_unknown_collection_is_refused_before_anything_is_copied() {
    let f = fixture();
    let path = f.write("a.jpg", b"x");
    let source = f.check(&path).unwrap();
    let error = import_file(
        &f.conn,
        &f.data_dir,
        "col_missing",
        &source,
        &ImportOverrides::default(),
    )
    .unwrap_err();
    assert!(error.starts_with("not_found"), "{error}");
    assert!(!f.data_dir.join("assets").join("col_missing").exists());
}

/// D10(a): the app's own import reads what it stages inside the data directory
/// (Internet Archive staging, the Navegador copy, the sample collection) and
/// never a file it already imported under `assets/`.
#[test]
fn the_app_may_import_what_it_stages_but_never_its_own_assets() {
    let f = fixture();
    let staged = f.write_in_data("staging/internet-archive/Carta.pdf", b"%PDF");
    assert_eq!(f.app_check(&staged).unwrap().kind, FileKind::Pdf);
    let sample = f.write_in_data("sample-staging/acta.jpg", b"jpg");
    assert_eq!(f.app_check(&sample).unwrap().kind, FileKind::Image);

    let already_imported = f.write_in_data("assets/col-1/item-1/abc_Carta.pdf", b"%PDF");
    let error = f.app_check(&already_imported).unwrap_err();
    assert!(error.starts_with("in_archive"), "{error}");

    for (path, reason) in [
        (
            f.data_dir
                .join("staging")
                .join("missing.pdf")
                .to_string_lossy()
                .to_string(),
            "missing",
        ),
        (
            f.data_dir.join("staging").to_string_lossy().to_string(),
            "not_a_file",
        ),
        (f.write_in_data("staging/notas.txt", b"x"), "unsupported"),
    ] {
        let error = f.app_check(&path).unwrap_err();
        assert!(error.starts_with(reason), "{path}: {error}");
    }

    let big = f.write_in_data("staging/grande.pdf", b"%PDF-1.4 0123456789");
    let error = check_app_source(&big, &f.data_dir, &SourceLimits { max_bytes: 4 }).unwrap_err();
    assert!(error.starts_with("too_large"), "{error}");
}

/// D10(c): the app has always written `importedAt` with milliseconds
/// (`new Date().toISOString()`), and a copy's provenance is compared against it.
#[test]
fn an_import_records_when_it_happened_in_milliseconds() {
    let f = fixture();
    let path = f.write("foto.jpg", b"jpg");
    let source = f.app_check(&path).unwrap();
    let ImportOutcome::Imported { item_id, .. } = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap() else {
        panic!("expected an import");
    };
    let metadata: String = f
        .conn
        .query_row(
            "SELECT metadata FROM items WHERE id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
    let imported_at = metadata["__entropia_file_metadata"]["importedAt"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(imported_at.len(), 24, "{imported_at}");
    assert!(imported_at.ends_with('Z'), "{imported_at}");
    assert_eq!(&imported_at[19..20], ".", "{imported_at}");
    assert!(
        imported_at[20..23].chars().all(|c| c.is_ascii_digit()),
        "{imported_at}"
    );
    assert_eq!(&imported_at[4..5], "-", "{imported_at}");
}

/// D10(b): the app names the item and the stored copy. A saved web capture, for
/// instance, arrives with the page's title and a file name made from it.
#[test]
fn the_app_can_name_the_item_the_copy_and_the_pages() {
    let f = fixture();
    let path = f.write("capture-1.pdf", &pdf_with_pages(2));
    let source = f.app_check(&path).unwrap();
    let overrides = ImportOverrides {
        title: Some("The paper".to_string()),
        file_name: Some("The paper.pdf".to_string()),
        ..ImportOverrides::default()
    };
    let ImportOutcome::Imported { item_id, title, .. } =
        import_file(&f.conn, &f.data_dir, ALFA, &source, &overrides).unwrap()
    else {
        panic!("expected an import");
    };
    assert_eq!(title, "The paper");
    let (stored_title, metadata): (String, String) = f
        .conn
        .query_row(
            "SELECT title, metadata FROM items WHERE id = ?1",
            [&item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(stored_title, "The paper");
    let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
    assert_eq!(
        metadata["__entropia_file_metadata"]["originalName"], "The paper.pdf",
        "the copy's original name follows the name the app chose"
    );
    assert_eq!(metadata["__entropia_file_metadata"]["originalPath"], path);

    let mut statement = f
        .conn
        .prepare("SELECT path FROM assets WHERE item_id = ?1 ORDER BY sort_index")
        .unwrap();
    let paths: Vec<String> = statement
        .query_map([&item_id], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(paths[0].ends_with("_The paper.pdf"), "{}", paths[0]);
    assert!(paths[1].ends_with("The paper_page_1.pdf"), "{}", paths[1]);
    assert!(paths[2].ends_with("The paper_page_2.pdf"), "{}", paths[2]);
}

/// D10(b): `extraMetadata` is written beside `__entropia_file_metadata` and
/// can never replace it, whatever the caller sent.
#[test]
fn extra_metadata_sits_beside_the_import_provenance_and_never_replaces_it() {
    let f = fixture();
    let path = f.write("captura.jpg", b"jpg");
    let source = f.app_check(&path).unwrap();
    let extra: serde_json::Map<String, serde_json::Value> = serde_json::json!({
        "__entropia_web_capture": { "captureId": "c1" },
        "__entropia_file_metadata": { "originalName": "forged.jpg" },
        "tema": "historia"
    })
    .as_object()
    .unwrap()
    .clone();
    let overrides = ImportOverrides {
        extra_metadata: Some(extra),
        ..ImportOverrides::default()
    };
    let ImportOutcome::Imported { item_id, .. } =
        import_file(&f.conn, &f.data_dir, ALFA, &source, &overrides).unwrap()
    else {
        panic!("expected an import");
    };
    let metadata: String = f
        .conn
        .query_row(
            "SELECT metadata FROM items WHERE id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
    assert_eq!(metadata["__entropia_web_capture"]["captureId"], "c1");
    assert_eq!(metadata["tema"], "historia");
    assert_eq!(
        metadata["__entropia_file_metadata"]["originalName"],
        "captura.jpg"
    );
}

/// D10(b): a caller that already decided the file is new (the Navegador copy
/// asked the person) imports it even when an identical source is there.
#[test]
fn a_duplicate_can_be_allowed_for_a_file_the_app_already_checked() {
    let f = fixture();
    let path = f.write("Carta.pdf", &pdf_with_pages(1));
    let source = f.app_check(&path).unwrap();
    let first = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap();
    assert!(matches!(first, ImportOutcome::Imported { .. }));
    let allowed = ImportOverrides {
        allow_duplicate: true,
        ..ImportOverrides::default()
    };
    let before = f.items_in(ALFA);
    let second = import_file(&f.conn, &f.data_dir, ALFA, &source, &allowed).unwrap();
    assert!(
        matches!(second, ImportOutcome::Imported { .. }),
        "{second:?}"
    );
    assert_eq!(f.items_in(ALFA), before + 1);
}

/// The agent's own import keeps its rule: no overrides, a duplicate is skipped.
#[test]
fn an_import_without_overrides_keeps_its_title_and_its_duplicate_rule() {
    let f = fixture();
    let path = f.write("Acta de 1891.jpg", b"jpg");
    let source = f.check(&path).unwrap();
    let ImportOutcome::Imported { item_id, title, .. } = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &source,
        &ImportOverrides::default(),
    )
    .unwrap() else {
        panic!("expected an import");
    };
    assert_eq!(title, "Acta de 1891");
    assert_eq!(
        import_file(
            &f.conn,
            &f.data_dir,
            ALFA,
            &source,
            &ImportOverrides::default()
        )
        .unwrap(),
        ImportOutcome::Duplicate { item_id }
    );
}

/// On Windows `canonicalize` answers `\\?\C:\…`. Provenance, duplicates and the
/// enabled folders use the plain form the renderer always wrote, so an earlier
/// import still matches and the owner never sees the prefix.
#[cfg(windows)]
#[test]
fn windows_paths_are_recorded_and_matched_without_the_verbatim_prefix() {
    let data = tempfile::tempdir().unwrap();
    let inbox = tempfile::tempdir().unwrap();
    let file = inbox.path().join("Carta.jpg");
    std::fs::write(&file, b"jpg").unwrap();
    let plain_folder =
        crate::path_utils::normalize_windows_path(std::fs::canonicalize(inbox.path()).unwrap());
    assert!(!plain_folder.to_string_lossy().starts_with(r"\\?\"));
    let plain = ImportFolder {
        path: plain_folder,
        recursive: false,
    };
    let checked = check_source(
        &file.to_string_lossy(),
        std::slice::from_ref(&plain),
        data.path(),
        &SourceLimits::default(),
    )
    .expect("a file directly inside a plainly stored folder is accepted");
    let verbatim_folder = std::fs::canonicalize(inbox.path()).unwrap();
    let verbatim = ImportFolder {
        path: verbatim_folder,
        recursive: false,
    };
    check_source(
        &file.to_string_lossy(),
        std::slice::from_ref(&verbatim),
        data.path(),
        &SourceLimits::default(),
    )
    .expect("a folder list in the verbatim spelling still matches");
    let listed = list_folder(inbox.path(), &[plain], data.path(), 10).unwrap();
    assert_eq!(listed.files.len(), 1);
    let original = original_path(&checked);
    assert!(!original.starts_with(r"\\?\"), "{original}");
}

/// A folder tree the owner picked or dropped, as `expand_import_paths` sees it.
fn folder_tree(f: &Fixture) -> PathBuf {
    let root = f.inbox.join("Fondo");
    for dir in ["Caja 10", "Caja 2/Legajo 1", "Vacía"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    for file in [
        "portada.jpg",
        "Índice.pdf",
        "notas.docx",
        ".oculto.jpg",
        "Thumbs.db",
        "desktop.ini",
        "Caja 10/f001.jpg",
        "Caja 2/f10.jpg",
        "Caja 2/f2.jpg",
        "Caja 2/Legajo 1/entrevista.mp3",
    ] {
        std::fs::write(root.join(file), b"bytes").unwrap();
    }
    root
}

#[test]
fn a_folder_expands_to_its_files_in_path_order_with_their_relative_paths() {
    let f = fixture();
    let root = folder_tree(&f);
    let loose = f.write("suelto.png", b"png");

    let expanded =
        expand_import_paths(&[root.to_string_lossy().to_string(), loose.clone()], 100).unwrap();

    let relative: Vec<Option<&str>> = expanded
        .iter()
        .map(|source| source.relative_path.as_deref())
        .collect();
    assert_eq!(
        relative,
        vec![
            // A folder's own files first, in natural order, then each
            // subfolder in natural order: "Caja 2" before "Caja 10".
            Some("Fondo/Índice.pdf"),
            Some("Fondo/notas.docx"),
            Some("Fondo/portada.jpg"),
            Some("Fondo/Caja 2/f2.jpg"),
            Some("Fondo/Caja 2/f10.jpg"),
            Some("Fondo/Caja 2/Legajo 1/entrevista.mp3"),
            Some("Fondo/Caja 10/f001.jpg"),
            // A file picked by itself keeps no relative path.
            None,
        ],
        "hidden and system files are left out, unsupported ones stay for the summary"
    );
    assert_eq!(
        Path::new(&expanded[3].source_path),
        root.join("Caja 2").join("f2.jpg")
    );
    assert_eq!(expanded[7].source_path, loose);
}

#[test]
fn a_path_that_is_not_a_folder_passes_through_unchanged() {
    let f = fixture();
    let missing = f.inbox.join("no-existe.jpg").to_string_lossy().to_string();

    let expanded = expand_import_paths(std::slice::from_ref(&missing), 100).unwrap();

    assert_eq!(
        expanded,
        vec![ImportSource {
            source_path: missing,
            relative_path: None,
        }],
        "the import itself reports the missing file, as it always has"
    );
}

#[test]
fn a_folder_with_more_files_than_the_cap_is_refused_whole() {
    let f = fixture();
    let root = folder_tree(&f);

    let error = expand_import_paths(&[root.to_string_lossy().to_string()], 3).unwrap_err();

    assert!(error.starts_with("too_many: "), "{error}");
}

#[test]
fn the_relative_path_override_is_recorded_beside_the_original_path() {
    let f = fixture();
    let path = f.write("f2.jpg", b"jpg");
    let source = f.app_check(&path).unwrap();
    let overrides = ImportOverrides {
        relative_path: Some("Fondo/Caja 2/f2.jpg".to_string()),
        ..ImportOverrides::default()
    };

    let ImportOutcome::Imported { item_id, .. } =
        import_file(&f.conn, &f.data_dir, ALFA, &source, &overrides).unwrap()
    else {
        panic!("expected an import");
    };
    let plain = f.write("suelto.jpg", b"other");
    let plain_source = f.app_check(&plain).unwrap();
    let ImportOutcome::Imported {
        item_id: plain_id, ..
    } = import_file(
        &f.conn,
        &f.data_dir,
        ALFA,
        &plain_source,
        &ImportOverrides::default(),
    )
    .unwrap()
    else {
        panic!("expected an import");
    };

    let metadata_of = |id: &str| -> serde_json::Value {
        let raw: String = f
            .conn
            .query_row("SELECT metadata FROM items WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    };
    let provenance = &metadata_of(&item_id)["__entropia_file_metadata"];
    assert_eq!(provenance["relativePath"], "Fondo/Caja 2/f2.jpg");
    assert_eq!(provenance["originalPath"], path);
    assert!(
        metadata_of(&plain_id)["__entropia_file_metadata"]
            .get("relativePath")
            .is_none(),
        "a file imported by itself records no relative path"
    );
}

// -- Import folders with subfolders (odd/tasks/import-folders-subfolders.md) --

/// A junction on Windows (`mklink /J`, no privilege needed) or a directory
/// symlink elsewhere. `false` when the filesystem refuses to create it.
fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|output| output.status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

#[test]
fn a_nested_file_is_accepted_only_while_its_folder_is_recursive() {
    let f = fixture();
    std::fs::create_dir_all(f.inbox.join("Periódicos")).unwrap();
    let nested = f.write_in_parent_dir(&f.inbox.join("Periódicos"), "Carta.jpg", b"jpg");

    // Direct-only: the nested file stays refused, the direct one passes.
    let error = f.check(&nested).unwrap_err();
    assert!(error.starts_with("not_in_folder"), "{error}");
    let direct = f.write("directa.jpg", b"jpg");
    assert!(f.check(&direct).is_ok());

    // With the option on, the nested file passes too.
    let inside = check_source(
        &nested,
        &f.recursive_folders(),
        &f.data_dir,
        &SourceLimits::default(),
    )
    .unwrap();
    assert_eq!(inside.name, "Carta.jpg");

    // A path written with `..` resolves to the same real path, so it is
    // accepted on its real address, never as written.
    let detour = f
        .inbox
        .join("Periódicos")
        .join("..")
        .join("Periódicos")
        .join("Carta.jpg");
    assert!(check_source(
        &detour.to_string_lossy(),
        &f.recursive_folders(),
        &f.data_dir,
        &SourceLimits::default(),
    )
    .is_ok());
}

impl Fixture {
    fn write_in_parent_dir(&self, dir: &Path, name: &str, bytes: &[u8]) -> String {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    }
}

#[test]
fn a_link_resolving_outside_the_root_is_refused_even_recursive() {
    let f = fixture();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secreto.jpg"), b"jpg").unwrap();
    let link = f.inbox.join("atajo");
    if !link_dir(outside.path(), &link) {
        // Some filesystems (and unprivileged sessions) cannot create a link;
        // the guard is exercised on Windows junctions and Unix symlinks.
        return;
    }
    std::fs::create_dir_all(f.inbox.join("real")).unwrap();
    let nested = f.inbox.join("real").join("adentro.jpg");
    std::fs::write(&nested, b"jpg").unwrap();

    // A nested file through a link that resolves outside the root: refused.
    let through_link = link.join("secreto.jpg");
    for folders in [&f.folders(), &f.recursive_folders()] {
        let error = check_source(
            &through_link.to_string_lossy(),
            folders,
            &f.data_dir,
            &SourceLimits::default(),
        )
        .unwrap_err();
        assert!(
            error.starts_with("not_in_folder"),
            "{}: {error}",
            through_link.display()
        );
    }
    // A real nested file under a recursive folder still passes.
    assert!(check_source(
        &nested.to_string_lossy(),
        &f.recursive_folders(),
        &f.data_dir,
        &SourceLimits::default(),
    )
    .is_ok());
}

#[test]
fn resolve_relative_builds_paths_below_the_root_and_refuses_escapes() {
    let folder = ImportFolder {
        path: PathBuf::from("C").join("entrada"),
        recursive: true,
    };
    let direct_only = ImportFolder {
        path: PathBuf::from("C").join("entrada"),
        recursive: false,
    };

    assert_eq!(
        resolve_relative(&folder, "Periódicos/1946/Carta.jpg").unwrap(),
        PathBuf::from("C")
            .join("entrada")
            .join("Periódicos")
            .join("1946")
            .join("Carta.jpg")
    );
    // Backslashes name the same file.
    assert_eq!(
        resolve_relative(&folder, "Periódicos\\Carta.jpg").unwrap(),
        PathBuf::from("C")
            .join("entrada")
            .join("Periódicos")
            .join("Carta.jpg")
    );
    assert_eq!(
        resolve_relative(&direct_only, "Carta.jpg").unwrap(),
        PathBuf::from("C").join("entrada").join("Carta.jpg")
    );

    let refused: &[(&str, &str)] = &[
        ("", "invalid_relative"),
        ("..", "invalid_relative"),
        (".", "invalid_relative"),
        ("Periódicos/../Carta.jpg", "invalid_relative"),
        ("Periódicos/./Carta.jpg", "invalid_relative"),
        ("/etc/passwd", "invalid_relative"),
        ("C:/Carta.jpg", "invalid_relative"),
        ("C:\\Carta.jpg", "invalid_relative"),
        ("\\\\servidor\\recurso\\Carta.jpg", "invalid_relative"),
        ("C:Carta.jpg", "invalid_relative"),
        ("Periódicos/Carta.jpg/", "invalid_relative"),
    ];
    for (entry, reason) in refused {
        let error = resolve_relative(&folder, entry).unwrap_err();
        assert!(error.starts_with(reason), "{entry:?}: {error}");
    }
    // A direct-only folder refuses any separator.
    let error = resolve_relative(&direct_only, "Periódicos/Carta.jpg").unwrap_err();
    assert!(error.starts_with("invalid_relative"), "{error}");
}

#[test]
fn relative_to_root_names_files_below_their_matching_root() {
    let f = fixture();
    let recursive = f.recursive_folders();
    let deep = f.inbox.join("Fondo").join("Caja 2").join("f2.jpg");
    std::fs::create_dir_all(deep.parent().unwrap()).unwrap();
    std::fs::write(&deep, b"jpg").unwrap();
    assert_eq!(
        relative_to_root(&deep, &recursive).as_deref(),
        Some("Fondo/Caja 2/f2.jpg")
    );
    let direct = f.write("suelta.jpg", b"jpg");
    assert_eq!(
        relative_to_root(Path::new(&direct), &recursive).as_deref(),
        Some("suelta.jpg")
    );
    // Nothing outside any folder has a path below a root.
    assert_eq!(relative_to_root(&f.data_dir, &recursive), None);
}

#[test]
fn the_walk_lists_direct_files_and_counts_nested_ones() {
    let f = fixture();
    let root = folder_tree(&f);

    // Direct-only: the folder's own supported files, in natural order, and
    // every supported file beneath the subfolders counted as skipped.
    let walk = walk_import_folder(&root, false, 100);
    let names: Vec<&str> = walk
        .files
        .iter()
        .map(|(_, relative)| relative.as_str())
        .collect();
    assert_eq!(names, vec!["Índice.pdf", "portada.jpg"]);
    assert_eq!(
        walk.nested_outside, 4,
        "f001.jpg, f10.jpg, f2.jpg, entrevista.mp3"
    );
    assert!(!walk.truncated);

    // Recursive: every supported file beneath the root, a folder's own files
    // first, then each subfolder, in natural order.
    let walk = walk_import_folder(&root, true, 100);
    let relatives: Vec<&str> = walk
        .files
        .iter()
        .map(|(_, relative)| relative.as_str())
        .collect();
    assert_eq!(
        relatives,
        vec![
            "Índice.pdf",
            "portada.jpg",
            "Caja 2/f2.jpg",
            "Caja 2/f10.jpg",
            "Caja 2/Legajo 1/entrevista.mp3",
            "Caja 10/f001.jpg",
        ]
    );
    assert_eq!(walk.nested_outside, 0);
    assert!(!walk.truncated);
    for (path, _) in &walk.files {
        assert!(path.is_file(), "{}", path.display());
    }
}

#[test]
fn the_walk_stops_at_the_cap_and_reports_it() {
    let f = fixture();
    let root = folder_tree(&f);
    // Recursive: 6 supported files beneath the root; the cap stops the walk
    // and reports it.
    let walk = walk_import_folder(&root, true, 2);
    assert_eq!(walk.files.len(), 2);
    assert!(walk.truncated);

    // Direct-only: more supported files directly inside than the cap allows.
    let flat = f.inbox.join("llano");
    std::fs::create_dir_all(&flat).unwrap();
    for name in ["a.jpg", "b.jpg", "c.jpg"] {
        std::fs::write(flat.join(name), b"jpg").unwrap();
    }
    let walk = walk_import_folder(&flat, false, 2);
    assert_eq!(walk.files.len(), 2);
    assert!(walk.truncated);
    // Exactly at the cap is not truncated.
    let walk = walk_import_folder(&flat, false, 3);
    assert_eq!(walk.files.len(), 3);
    assert!(!walk.truncated);
}

/// Windows names a drive (`C:x` replaces the joined base) and NTFS alternate
/// data streams (`file.jpg:stream`) with a colon, so a component carrying one
/// can never be a plain name below the root.
#[test]
fn resolve_relative_refuses_components_with_a_colon() {
    let folder = ImportFolder {
        path: PathBuf::from("C").join("entrada"),
        recursive: true,
    };
    for entry in [
        "C:x",
        "a/C:x.jpg",
        "Periódicos/file.jpg:stream",
        "sub:dir/Carta.jpg",
    ] {
        let error = resolve_relative(&folder, entry).unwrap_err();
        assert!(error.starts_with("invalid_relative"), "{entry:?}: {error}");
    }
}

/// A direct-only folder counts its nested files only up to the cap: a huge
/// tree is never walked fully just to report `nestedOutside`.
#[test]
fn the_nested_count_of_a_direct_only_folder_stops_at_the_cap() {
    let f = fixture();
    let root = f.inbox.join("grande");
    std::fs::create_dir_all(&root).unwrap();
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(root.join(name), b"jpg").unwrap();
    }
    for dir in ["s1", "s2"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        for index in 0..3 {
            std::fs::write(root.join(dir).join(format!("f{index}.jpg")), b"jpg").unwrap();
        }
    }
    let walk = walk_import_folder(&root, false, 3);
    assert_eq!(walk.files.len(), 2, "the folder's own files");
    assert_eq!(walk.nested_outside, 3, "the count stops at the cap");
    assert!(walk.truncated, "the cap reports that more exist");

    let walk = walk_import_folder(&root, false, 100);
    assert_eq!(walk.nested_outside, 6);
    assert!(!walk.truncated);
}

#[test]
fn the_walk_skips_hidden_files_and_never_follows_linked_folders() {
    let f = fixture();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secreto.jpg"), b"jpg").unwrap();
    let root = f.inbox.join("Fondo");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(".oculto.jpg"), b"jpg").unwrap();
    std::fs::write(root.join("Thumbs.db"), b"db").unwrap();
    std::fs::write(root.join("visible.jpg"), b"jpg").unwrap();
    let link = root.join("atajo");
    if link_dir(outside.path(), &link) {
        let walk = walk_import_folder(&root, true, 100);
        let names: Vec<&str> = walk
            .files
            .iter()
            .map(|(_, relative)| relative.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["visible.jpg"],
            "no linked folder, no hidden file"
        );
    }
}

/// A social thread becomes one item: the post on page 1, a text page per
/// comment with its text already there (emojis included); importing it again
/// adds nothing.
#[test]
fn a_social_thread_is_one_item_with_a_page_per_comment() {
    use super::social::{import_threads, SocialComment, SocialThread};
    let f = fixture();
    let comment = |author: &str, text: &str| SocialComment {
        id: None,
        author: Some(author.into()),
        published: Some("2026-08-27 21:00".into()),
        reactions: Some(1),
        reply_to: None,
        url: None,
        text: text.into(),
    };
    let thread = SocialThread {
        key: "facebook:p1".into(),
        platform: "facebook".into(),
        source: "pulso".into(),
        title: "Rompieron alambrado e intentaron usurpar un terreno".into(),
        author: Some("0223com".into()),
        published: Some("2026-08-27 20:42".into()),
        url: Some("https://www.facebook.com/0223com/posts/1".into()),
        linked_url: None,
        reactions: Some(9),
        text: "Rompieron alambrado e intentaron usurpar un terreno en Chapadmalal".into(),
        comments: vec![
            comment("Ana", "PRIMERCOMENTARIO que vergüenza 😡"),
            comment("Beto", "SEGUNDOCOMENTARIO coincido"),
        ],
    };

    let first = import_threads(&f.conn, &f.data_dir, BETA, std::slice::from_ref(&thread));
    assert!(first.failed.is_empty(), "{:?}", first.failed);
    assert_eq!(first.imported.len(), 1);
    let item_id = &first.imported[0].item_id;

    let pages: Vec<(i64, String)> = f
        .conn
        .prepare(
            "SELECT a.sort_index, e.text_content FROM assets a
             JOIN extractions e ON e.asset_id = a.id
             WHERE a.item_id = ?1 AND a.type = 'text' AND e.method = 'native'
             ORDER BY a.sort_index",
        )
        .unwrap()
        .query_map([item_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(pages.len(), 3, "the post and one page per comment");
    assert_eq!(pages[1].1, "PRIMERCOMENTARIO que vergüenza 😡");
    assert_eq!(pages[2].1, "SEGUNDOCOMENTARIO coincido");
    let on_disk: String = f
        .conn
        .query_row(
            "SELECT path FROM assets WHERE item_id = ?1 AND sort_index = 1",
            [item_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(f.data_dir.join(on_disk)).unwrap(),
        "PRIMERCOMENTARIO que vergüenza 😡"
    );

    let key: String = f
        .conn
        .query_row(
            "SELECT json_extract(metadata, '$.__entropia_social.comments[1].author') FROM items WHERE id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(key, "Beto");

    let again = import_threads(&f.conn, &f.data_dir, BETA, &[thread]);
    assert_eq!((again.imported.len(), again.duplicates), (0, 1));
    let items: i64 = f
        .conn
        .query_row(
            "SELECT COUNT(*) FROM items WHERE json_extract(metadata, '$.__entropia_social.key') = 'facebook:p1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(items, 1);
}
