//! Importing files from the owner's enabled folders into a collection
//! (`odd/tasks/agent-corpus-tools.md` D9, T5a-2).
//!
//! The same result as the app's own import (`lib/collection-import.ts`): one
//! item per file titled by its name without the extension, the file copied to
//! `assets/{collection}/{item}/{uuid}_{name}`, its provenance under the
//! reserved `__entropia_file_metadata` key, one asset row, and for a PDF the
//! original kept as a parent with one single-page PDF asset per page.
//!
//! What only this path does: every source is checked by its real path (links
//! and `..` resolved) to be a regular file directly inside an enabled folder
//! and outside the archive's own data, and a duplicate is detected inside the
//! same transaction that creates the item, so two imports of one file cannot
//! both pass the check.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Largest file one import may copy.
pub const MAX_SOURCE_BYTES: u64 = 1024 * 1024 * 1024;

/// What a file is, by its extension: the app's own list (`lib/file-import.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Image,
    Pdf,
    Audio,
}

impl FileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Audio => "audio",
        }
    }
}

/// The kind of a file by its extension, case-insensitive. The list is the
/// app's own (`lib/file-import.ts` `SUPPORTED_*`), so a file the app classified
/// is never refused here.
pub fn classify(path: &Path) -> Option<FileKind> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "tiff" | "tif" => Some(FileKind::Image),
        "pdf" => Some(FileKind::Pdf),
        "wav" | "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" => Some(FileKind::Audio),
        _ => None,
    }
}

/// Bounds a source must respect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceLimits {
    pub max_bytes: u64,
}

impl Default for SourceLimits {
    fn default() -> Self {
        Self {
            max_bytes: MAX_SOURCE_BYTES,
        }
    }
}

/// A file that passed every check, as it was when it was checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceFile {
    /// The real path, links and `..` resolved.
    #[schemars(with = "String")]
    pub path: PathBuf,
    pub name: String,
    pub kind: FileKind,
    pub size_bytes: u64,
    /// Unix milliseconds, when the system reports them.
    pub modified_at: Option<i64>,
    pub created_at: Option<i64>,
    pub accessed_at: Option<i64>,
    pub readonly: bool,
}

fn millis(time: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    time.ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_millis() as i64)
}

/// One enabled import folder, and whether imports from it include its
/// subfolders. The path is stored in its plain form (no `\\?\` on Windows),
/// as `add_import_folder` recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFolder {
    pub path: PathBuf,
    pub recursive: bool,
}

/// Whether an enabled folder is `plain`, a folder in its plain form. The
/// folders are compared in plain form too, so a list holding a verbatim
/// (`\\?\`) spelling still matches on Windows.
pub(crate) fn same_folder(enabled: &Path, plain: &Path) -> bool {
    crate::path_utils::normalize_windows_path(enabled) == plain
}

/// Whether `real` sits inside `folder`, component-wise, both in plain form:
/// directly inside it, or anywhere beneath it when the folder includes its
/// subfolders. A link that resolves outside the folder never matches, because
/// `real` is the canonical path.
fn inside_folder(real: &Path, folder: &ImportFolder) -> bool {
    let folder_path = crate::path_utils::normalize_windows_path(&folder.path);
    if folder.recursive {
        return real.starts_with(&folder_path);
    }
    real.parent().is_some_and(|parent| parent == folder_path)
}

/// Whether `path`, by its real location (links and `..` resolved), lies
/// within `folder` under that folder's own rule: directly inside it, or
/// anywhere below it when it includes its subfolders. A path that cannot be
/// resolved is not within.
pub fn within_folder(path: &Path, folder: &ImportFolder) -> bool {
    std::fs::canonicalize(path)
        .is_ok_and(|real| inside_folder(&crate::path_utils::normalize_windows_path(&real), folder))
}

pub fn check_source(
    path: &str,
    folders: &[ImportFolder],
    data_dir: &Path,
    limits: &SourceLimits,
) -> Result<SourceFile, String> {
    let real =
        std::fs::canonicalize(path).map_err(|_| format!("missing: {path} does not exist"))?;
    let data_dir = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    if real.starts_with(&data_dir) {
        return Err(format!("in_archive: {path} is part of EntropIA's own data"));
    }
    let metadata =
        std::fs::metadata(&real).map_err(|_| format!("missing: {path} cannot be read"))?;
    if !metadata.is_file() {
        return Err(format!("not_a_file: {path} is not a file"));
    }
    // Enabled folders are stored in their plain form (no `\\?\` on Windows);
    // the real path is compared in plain form too.
    let real = crate::path_utils::normalize_windows_path(&real);
    let inside = folders.iter().any(|folder| inside_folder(&real, folder));
    if !inside {
        return Err(format!(
            "not_in_folder: {path} is not directly inside an enabled folder"
        ));
    }
    describe(path, real, &metadata, limits)
}

/// Check one candidate the owner chose for the app's own import: a file from
/// the picker or a drop, or one the app staged for the Internet Archive, the
/// Navegador copy or the sample collection.
///
/// The owner chose the path, so there is no enabled-folder rule (D10(a)). The
/// one place the import never reads is the archive's own `assets`: a file there
/// is already imported, and importing it again would copy a document into
/// itself. The app does stage inside the data directory, so `in_archive` here
/// means exactly that folder. The other reasons are the same as
/// [`check_source`]: `missing`, `not_a_file`, `unsupported`, `too_large`.
pub fn check_app_source(
    path: &str,
    data_dir: &Path,
    limits: &SourceLimits,
) -> Result<SourceFile, String> {
    let real =
        std::fs::canonicalize(path).map_err(|_| format!("missing: {path} does not exist"))?;
    let data_dir = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    if real.starts_with(data_dir.join("assets")) {
        return Err(format!("in_archive: {path} is part of EntropIA's own data"));
    }
    let metadata =
        std::fs::metadata(&real).map_err(|_| format!("missing: {path} cannot be read"))?;
    if !metadata.is_file() {
        return Err(format!("not_a_file: {path} is not a file"));
    }
    describe(path, real, &metadata, limits)
}

/// Check one file the owner named by its full path in the in-app help chat.
///
/// The owner typed the path, so there is no enabled-folder rule, as with
/// [`check_app_source`]; the owner still approves the file list before
/// anything is copied. Unlike the app's own staging, nothing inside the
/// archive's data directory is accepted: the help chat never imports
/// EntropIA's own files.
pub fn check_named_source(
    path: &str,
    data_dir: &Path,
    limits: &SourceLimits,
) -> Result<SourceFile, String> {
    let real =
        std::fs::canonicalize(path).map_err(|_| format!("missing: {path} does not exist"))?;
    let data_dir = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    if real.starts_with(&data_dir) {
        return Err(format!("in_archive: {path} is part of EntropIA's own data"));
    }
    check_app_source(path, &data_dir, limits)
}

/// The file a check accepted, by its kind and size.
fn describe(
    path: &str,
    real: PathBuf,
    metadata: &std::fs::Metadata,
    limits: &SourceLimits,
) -> Result<SourceFile, String> {
    let kind = classify(&real)
        .ok_or_else(|| format!("unsupported: {path} is not a PDF, an image or an audio file"))?;
    if metadata.len() > limits.max_bytes {
        return Err(format!(
            "too_large: {path} is larger than {} bytes",
            limits.max_bytes
        ));
    }
    Ok(SourceFile {
        name: real
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default(),
        path: real,
        kind,
        size_bytes: metadata.len(),
        modified_at: millis(metadata.modified()),
        created_at: millis(metadata.created()),
        accessed_at: millis(metadata.accessed()),
        readonly: metadata.permissions().readonly(),
    })
}

/// The supported files directly inside one enabled folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FolderListing {
    pub files: Vec<SourceFile>,
    /// More files exist than were listed.
    pub truncated: bool,
}

/// The path of `real` below its matching enabled root, `/`-separated
/// (`Fondo/Caja 2/f2.jpg`), as the approval dialog names a nested file.
/// `None` when the file is not inside any of the folders.
pub fn relative_to_root(real: &Path, folders: &[ImportFolder]) -> Option<String> {
    let real = crate::path_utils::normalize_windows_path(real);
    // The deepest matching root wins, so folders nested in each other name
    // the file from the closest one down.
    let folder = folders
        .iter()
        .filter(|folder| {
            crate::path_utils::normalize_windows_path(&folder.path) != real
                && real.starts_with(crate::path_utils::normalize_windows_path(&folder.path))
        })
        .max_by_key(|folder| folder.path.components().count())?;
    let relative = real
        .strip_prefix(crate::path_utils::normalize_windows_path(&folder.path))
        .ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

/// Resolve a relative entry the assistant names against one folder: `files`
/// entries of `documents_import` may carry one when the folder includes its
/// subfolders. The result stays below `folder.path`: an empty entry, an
/// absolute path, a drive or UNC prefix, a `.` or `..` component, a component
/// carrying `:` (a drive-relative name like `C:x` would replace the joined
/// base; NTFS names alternate data streams that way) and any separator at all
/// while the folder is direct-only are refused. Both `/` and `\\` separate
/// the parts.
pub fn resolve_relative(folder: &ImportFolder, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty() {
        return Err("invalid_relative: the path below the folder is empty".to_string());
    }
    let as_path = Path::new(relative);
    if as_path.is_absolute()
        || as_path.has_root()
        || as_path
            .components()
            .any(|component| matches!(component, std::path::Component::Prefix(_)))
    {
        return Err(format!(
            "invalid_relative: {relative:?} is not a path below the folder"
        ));
    }
    let parts: Vec<&str> = relative.split(['/', '\\']).collect();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == ".." || part.contains(':'))
    {
        return Err(format!(
            "invalid_relative: {relative:?} is not a plain path of file names"
        ));
    }
    if parts.len() > 1 && !folder.recursive {
        return Err(format!(
            "invalid_relative: {} does not include its subfolders",
            folder.path.display()
        ));
    }
    Ok(parts
        .iter()
        .fold(folder.path.clone(), |path, part| path.join(part)))
}

/// What a scan of one enabled import folder found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderWalk {
    /// The supported files, in path order, each with its path below the
    /// folder root, `/`-separated.
    pub files: Vec<(PathBuf, String)>,
    /// Supported files in subfolders the folder does not include. Always `0`
    /// for a recursive walk.
    pub nested_outside: usize,
    /// More supported files exist than the walk was allowed to collect.
    pub truncated: bool,
}

/// Walk one enabled folder for the scan command. Recursive: every supported
/// file beneath it, a folder's own files first, then each subfolder, both in
/// natural order, at most `max` of them (then `truncated`). Direct-only: the
/// supported files directly inside it, plus a recursive count of the supported
/// files in its subfolders as `nested_outside`. The rules are [`walk_folder`]'s:
/// hidden entries, `Thumbs.db` and `desktop.ini` are skipped, linked folders
/// are never followed, and a folder that cannot be read is left out.
pub fn walk_import_folder(root: &Path, recursive: bool, max: usize) -> FolderWalk {
    let mut walk = FolderWalk::default();
    if recursive {
        collect_files(root, "", max, &mut walk);
    } else {
        let (files, folders) = entries_of(root);
        for name in files {
            if walk.files.len() == max {
                walk.truncated = true;
                break;
            }
            let path = root.join(&name);
            if classify(&path).is_some() {
                walk.files.push((path, name));
            }
        }
        for name in folders {
            if walk.nested_outside >= max {
                walk.truncated = true;
                break;
            }
            let (count, capped) = count_supported(&root.join(&name), max - walk.nested_outside);
            walk.nested_outside += count;
            walk.truncated |= capped;
        }
    }
    walk
}

/// One directory's non-link entries, natural order: files first, then folders.
fn entries_of(dir: &Path) -> (Vec<String>, Vec<String>) {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        log::warn!(target: "corpus", "a scan could not read {}: it is left out", dir.display());
        return (files, folders);
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_skipped_entry(&name) {
            continue;
        }
        // `DirEntry::file_type` does not follow links: a linked folder is
        // neither a dir nor a file here, and is left out.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() {
            files.push(name);
        }
    }
    files.sort_by(|a, b| natural_cmp(a, b));
    folders.sort_by(|a, b| natural_cmp(a, b));
    (files, folders)
}

/// Collect the supported files beneath `dir`, relative `prefix` below, until
/// `walk` holds `max` of them.
fn collect_files(dir: &Path, prefix: &str, max: usize, walk: &mut FolderWalk) {
    let (files, folders) = entries_of(dir);
    let child = |name: &str| {
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        }
    };
    for name in files {
        if walk.files.len() == max {
            walk.truncated = true;
            return;
        }
        let path = dir.join(&name);
        if classify(&path).is_some() {
            walk.files.push((path, child(&name)));
        }
    }
    for name in folders {
        if walk.files.len() == max {
            walk.truncated = true;
            return;
        }
        collect_files(&dir.join(&name), &child(&name), max, walk);
    }
}

/// How many supported files sit beneath `dir`, subfolders included, counting
/// at most `budget` of them: the answer is `(count, capped)`, where `capped`
/// says the count reached the budget and more files may exist, so a huge tree
/// is never walked fully just to be counted.
fn count_supported(dir: &Path, budget: usize) -> (usize, bool) {
    let (files, folders) = entries_of(dir);
    let here = files
        .iter()
        .filter(|name| classify(&dir.join(name)).is_some())
        .count();
    if here >= budget {
        return (budget, here > budget || !folders.is_empty());
    }
    let mut total = here;
    let mut capped = false;
    for name in folders {
        if total >= budget {
            capped = true;
            break;
        }
        let (count, child_capped) = count_supported(&dir.join(&name), budget - total);
        total += count;
        capped |= child_capped;
    }
    (total, capped)
}

/// The direct subfolders of `root`, natural order, the way [`entries_of`] sees
/// them (hidden ones and linked folders left out).
pub fn subfolders_of(root: &Path) -> Vec<String> {
    entries_of(root).1
}

/// How many supported files sit beneath `dir`, subfolders included, counting
/// at most `budget` of them (`true` when more may exist). The bounded count
/// [`walk_import_folder`] reports per skipped subfolder.
pub fn count_supported_files(dir: &Path, budget: usize) -> (usize, bool) {
    count_supported(dir, budget)
}

/// List the supported files directly inside `folder` (never its subfolders),
/// by name, at most `max_files`. `folder` must be one of the enabled ones.
pub fn list_folder(
    folder: &Path,
    folders: &[ImportFolder],
    data_dir: &Path,
    max_files: usize,
) -> Result<FolderListing, String> {
    let real = std::fs::canonicalize(folder)
        .map_err(|_| format!("not_enabled: {} is not an enabled folder", folder.display()))?;
    let plain = crate::path_utils::normalize_windows_path(&real);
    if !folders
        .iter()
        .any(|enabled| same_folder(&enabled.path, &plain))
    {
        return Err(format!(
            "not_enabled: {} is not an enabled folder",
            folder.display()
        ));
    }
    let mut names: Vec<PathBuf> = std::fs::read_dir(&real)
        .map_err(|error| format!("unreadable: {}: {error}", folder.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| classify(path).is_some())
        .collect();
    names.sort();
    let limits = SourceLimits::default();
    let mut files = Vec::new();
    let mut truncated = false;
    for path in names {
        let Ok(file) = check_source(&path.to_string_lossy(), folders, data_dir, &limits) else {
            continue;
        };
        if files.len() == max_files {
            truncated = true;
            break;
        }
        files.push(file);
    }
    Ok(FolderListing { files, truncated })
}

/// One file the app's import will try, after any folder in the request was
/// opened up into the files inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSource {
    pub source_path: String,
    /// Inside a folder imported whole: the path from that folder's own name
    /// down, `/`-separated. `None` for a path the owner chose by itself.
    pub relative_path: Option<String>,
}

/// Most files one folder import may hold. A folder past it is refused whole
/// rather than half-imported: picking a whole disk by mistake must not start
/// copying it.
pub const MAX_FOLDER_IMPORT_FILES: usize = 10_000;

/// Open every folder among `paths` into the files beneath it, in path order:
/// a folder's own files first, then each subfolder, both in natural order
/// (`f2` before `f10`). Every other path passes through unchanged, so the
/// import still reports a missing or unsupported file exactly as before.
///
/// Hidden entries (a leading `.`) and the system's own `Thumbs.db` and
/// `desktop.ini` are left out; unsupported files are kept, so the summary can
/// name them. Linked folders are not followed, so a link loop cannot make the
/// walk endless. Fails with `too_many` past `max_files` files and with
/// `unreadable` when a folder cannot be listed.
pub fn expand_import_paths(
    paths: &[String],
    max_files: usize,
) -> Result<Vec<ImportSource>, String> {
    let mut sources = Vec::new();
    for path in paths {
        let root = Path::new(path);
        if !std::fs::metadata(root).is_ok_and(|metadata| metadata.is_dir()) {
            sources.push(ImportSource {
                source_path: path.clone(),
                relative_path: None,
            });
            continue;
        }
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        walk_folder(root, &name, &mut sources, max_files)?;
    }
    Ok(sources)
}

fn walk_folder(
    dir: &Path,
    relative: &str,
    sources: &mut Vec<ImportSource>,
    max_files: usize,
) -> Result<(), String> {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let entries = std::fs::read_dir(dir)
        .map_err(|error| format!("unreadable: {}: {error}", dir.display()))?;
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_skipped_entry(&name) {
            continue;
        }
        // `DirEntry::file_type` does not follow links: a linked folder is
        // neither a dir nor a file here, and is left out.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() {
            files.push(name);
        }
    }
    files.sort_by(|a, b| natural_cmp(a, b));
    folders.sort_by(|a, b| natural_cmp(a, b));
    let child = |name: &str| {
        if relative.is_empty() {
            name.to_string()
        } else {
            format!("{relative}/{name}")
        }
    };
    for name in files {
        if sources.len() == max_files {
            return Err(format!(
                "too_many: {} holds more than {max_files} files",
                dir.display()
            ));
        }
        sources.push(ImportSource {
            source_path: dir.join(&name).to_string_lossy().to_string(),
            relative_path: Some(child(&name)),
        });
    }
    for name in folders {
        walk_folder(&dir.join(&name), &child(&name), sources, max_files)?;
    }
    Ok(())
}

/// Entries a folder import never offers: hidden ones and the files Windows
/// writes into folders on its own.
fn is_skipped_entry(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
}

/// Natural, case- and accent-insensitive order: digit runs compare by value
/// (`f2` before `f10`), `Índice` sorts with the `i`s. Names equal under that
/// order fall back to their raw spelling, so the order is total.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    natural_key(a).cmp(&natural_key(b)).then_with(|| a.cmp(b))
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NaturalPart {
    /// Leading zeros dropped; compared by length first, then digit by digit,
    /// so any length of number compares by value without overflow.
    Number(usize, String),
    Text(String),
}

fn natural_key(name: &str) -> Vec<NaturalPart> {
    let mut parts = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(&first) = chars.peek() {
        let mut run = String::new();
        if first.is_ascii_digit() {
            while let Some(&c) = chars.peek().filter(|c| c.is_ascii_digit()) {
                run.push(c);
                chars.next();
            }
            let digits = run.trim_start_matches('0').to_string();
            parts.push(NaturalPart::Number(digits.len(), digits));
        } else {
            while let Some(&c) = chars.peek().filter(|c| !c.is_ascii_digit()) {
                run.extend(c.to_lowercase().map(fold_accent));
                chars.next();
            }
            parts.push(NaturalPart::Text(run));
        }
    }
    parts
}

/// The base letter of an accented Latin vowel or `ç`; anything else as is.
fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        other => other,
    }
}

/// What importing one file did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", tag = "outcome")]
pub enum ImportOutcome {
    /// A new item with `assets` asset rows (a PDF counts its pages too).
    Imported {
        item_id: String,
        title: String,
        assets: usize,
    },
    /// The same unchanged file is already an item of the collection.
    Duplicate { item_id: String },
}

/// The item of `collection_id` that already holds this unchanged file: the
/// app's rule (`findImportedFromSource`), same path ignoring case, same size,
/// same modification time.
/// The path provenance records and duplicates are matched by: the real path in
/// its plain form, as the renderer always wrote it (never `\\?\` on Windows),
/// so a file imported before keeps matching.
pub(crate) fn original_path(file: &SourceFile) -> String {
    crate::path_utils::normalize_windows_path_string(&file.path)
}

pub fn find_duplicate(
    conn: &Connection,
    collection_id: &str,
    file: &SourceFile,
) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT id FROM items
         WHERE collection_id = ?1
           AND lower(json_extract(metadata, '$.__entropia_file_metadata.originalPath')) = lower(?2)
           AND json_extract(metadata, '$.__entropia_file_metadata.sizeBytes') = ?3
           AND json_extract(metadata, '$.__entropia_file_metadata.modifiedAt') IS ?4
         LIMIT 1",
        params![
            collection_id,
            original_path(file),
            file.size_bytes as i64,
            file.modified_at
        ],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| format!("unavailable: could not check for an earlier import: {error}"))
}

fn now_ms() -> i64 {
    crate::processing::repository::now_ms()
}

/// `ms` since the epoch, UTC, with milliseconds: the shape the app has always
/// written (`new Date().toISOString()`, e.g. `2026-11-02T22:03:48.123Z`).
fn rfc3339_utc_ms(ms: i64) -> String {
    let ms = ms.max(0);
    let stamp = crate::navegador::capture::rfc3339_utc((ms / 1000) as u64);
    let millis = ms % 1000;
    format!("{}.{millis:03}Z", stamp.trim_end_matches('Z'))
}

/// The reserved key an import's own provenance lives under
/// (`lib/item-metadata.ts`). Nothing a caller sends may replace it.
const FILE_METADATA_KEY: &str = "__entropia_file_metadata";

/// Longest stored file name one import may write, extension included.
const STORED_NAME_MAX_CHARS: usize = 255;

/// What the caller may override about one import (D10(b)).
///
/// The agent's own import passes none of it: its title comes from the file
/// name, it stores the file under its own name and it never adds metadata.
/// The app's import names the item (a saved web capture has the page's title),
/// stores the copy under a name it chose, adds the provenance of its own flow
/// beside the file's, and decides the duplicate question itself when it has
/// already asked the person about it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOverrides {
    /// The item's title; by default the file name without its extension.
    pub title: Option<String>,
    /// The name the stored copy and its recorded original name carry.
    pub file_name: Option<String>,
    /// Written beside `__entropia_file_metadata`, never replacing that key.
    pub extra_metadata: Option<serde_json::Map<String, serde_json::Value>>,
    /// Import even when this unchanged source is already in the collection.
    pub allow_duplicate: bool,
    /// Where the file sat inside a folder the owner imported whole, from that
    /// folder's own name down (`Fondo/Caja 2/f2.jpg`), as
    /// [`expand_import_paths`] reported it. Recorded as `relativePath`.
    pub relative_path: Option<String>,
}

fn provenance(
    file: &SourceFile,
    stored_name: &str,
    overrides: &ImportOverrides,
) -> serde_json::Value {
    let mut metadata = overrides.extra_metadata.clone().unwrap_or_default();
    let imported_at = rfc3339_utc_ms(now_ms());
    let mut file_metadata = serde_json::json!({
            "originalName": stored_name,
            "originalPath": original_path(file),
            "importedAt": imported_at,
            "sizeBytes": file.size_bytes,
            "readonly": file.readonly,
            "isFile": true,
            "isDirectory": false,
            "createdAt": file.created_at,
            "modifiedAt": file.modified_at,
            "accessedAt": file.accessed_at,
    });
    if let Some(relative) = overrides
        .relative_path
        .as_deref()
        .filter(|relative| !relative.is_empty())
    {
        file_metadata["relativePath"] = serde_json::json!(relative);
    }
    metadata.insert(FILE_METADATA_KEY.to_string(), file_metadata);
    serde_json::Value::Object(metadata)
}

/// What the history keeps of an import: the source as the person picked it.
fn import_params(
    file: &SourceFile,
    stored_name: &str,
    overrides: &ImportOverrides,
) -> serde_json::Value {
    let mut params = serde_json::json!({
        "originalName": stored_name,
        "originalPath": original_path(file),
        "sizeBytes": file.size_bytes,
        "kind": file.kind.as_str(),
        "modifiedAt": file.modified_at,
    });
    // Flows that import on the person's behalf (web captures, the assistant)
    // add their own provenance keys to the item metadata; name them here.
    if let Some(extra) = overrides.extra_metadata.as_ref() {
        params["flowMetadataKeys"] = serde_json::json!(extra.keys().collect::<Vec<_>>());
    }
    if overrides.allow_duplicate {
        params["allowDuplicate"] = serde_json::json!(true);
    }
    params
}

/// The item title for a file: its name without the last extension, bounded
/// like any item title.
fn title_for(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    };
    let title: String = stem
        .trim()
        .chars()
        .take(super::commands::ITEM_TITLE_MAX_CHARS)
        .collect();
    if title.is_empty() {
        "Documento".to_string()
    } else {
        title
    }
}

fn stored_key(absolute: &Path, data_dir: &Path) -> Result<String, String> {
    crate::path_utils::derive_rel_path(&absolute.to_string_lossy(), data_dir).map_err(|error| {
        format!(
            "unavailable: could not store {}: {error:?}",
            absolute.display()
        )
    })
}

/// The native text of one split page file, when its text layer is usable
/// (S4): the same `is_quality_text` rule the OCR executor applies. Any
/// failure — the file cannot be read, the layer cannot be parsed — answers
/// `None` and is logged, never raised: a bad text layer must never fail the
/// import. The stamp is the page file the asset row points to, as the
/// executor's native result stamps the file it read.
fn native_text_of_page(
    page_path: &Path,
    page_key: &str,
) -> Option<(String, crate::derived_source::SourceStamp)> {
    let bytes = match std::fs::read(page_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!(
                target: "corpus",
                "import leaves {page_key} without native text: cannot read {}: {error}",
                page_path.display()
            );
            return None;
        }
    };
    match crate::ocr::pdf::extract_pdf_text(&bytes) {
        Ok(text) if crate::ocr::pdf::is_quality_text(&text) => Some((
            text,
            crate::derived_source::SourceStamp::of(page_key, &bytes),
        )),
        Ok(_) => None,
        Err(error) => {
            log::warn!(
                target: "corpus",
                "import leaves {page_key} without native text: {error}"
            );
            None
        }
    }
}

/// One asset row to record for an imported item.
struct NewAsset<'a> {
    item_id: &'a str,
    path: &'a str,
    kind: FileKind,
    size: u64,
    sort_index: i64,
    parent: Option<&'a str>,
    page_number: Option<i64>,
}

fn insert_asset(conn: &Connection, asset: &NewAsset<'_>) -> Result<String, String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO assets (id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            asset.item_id,
            asset.path,
            asset.kind.as_str(),
            asset.sort_index,
            asset.size as i64,
            asset.parent,
            asset.page_number,
            now_ms()
        ],
    )
    .map_err(|error| format!("unavailable: could not record the file: {error}"))?;
    Ok(id)
}

/// Remove what a failed import created: its asset rows, its item and its folder.
fn discard(conn: &Connection, item_id: &str, item_dir: &Path) {
    let _ = conn.execute("DELETE FROM assets WHERE item_id = ?1", [item_id]);
    let _ = conn.execute("DELETE FROM items WHERE id = ?1", [item_id]);
    let _ = std::fs::remove_dir_all(item_dir);
}

/// The name the stored copy carries: the caller's, or the source's own. It
/// must stay a plain file name, since it names a file inside the item folder.
fn stored_copy_name<'a>(
    file: &'a SourceFile,
    overrides: &'a ImportOverrides,
) -> Result<&'a str, String> {
    let name = overrides.file_name.as_deref().unwrap_or(&file.name).trim();
    let plain = !name.is_empty()
        && name.chars().count() <= STORED_NAME_MAX_CHARS
        && !name.contains(['/', '\\', ':', '\0'])
        && name != "."
        && name != "..";
    if !plain {
        return Err(format!(
            "invalid_argument: {name:?} is not a usable file name"
        ));
    }
    Ok(name)
}

/// The item's title: the caller's, or the file name without its extension.
fn title_with_override(file: &SourceFile, overrides: &ImportOverrides) -> String {
    match overrides
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
    {
        Some(title) => title
            .chars()
            .take(super::commands::ITEM_TITLE_MAX_CHARS)
            .collect(),
        None => title_for(&file.name),
    }
}

/// Import one checked file into `collection_id`.
///
/// The duplicate check and the item row share one transaction, so a second
/// import of the same file sees the first one's item. The copy and the PDF
/// split run outside any transaction (they can take a while), then the asset
/// rows and the search entry are written in a second one. Any failure removes
/// the item, its rows and its folder.
///
/// `overrides` is what the app may add to an import (D10(b)); the agent path
/// passes [`ImportOverrides::default`] and gets the same result as before.
pub fn import_file(
    conn: &Connection,
    data_dir: &Path,
    collection_id: &str,
    file: &SourceFile,
    overrides: &ImportOverrides,
) -> Result<ImportOutcome, String> {
    let stored_name = stored_copy_name(file, overrides)?;
    let collection: Option<String> = conn
        .query_row(
            "SELECT id FROM collections WHERE id = ?1",
            [collection_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("unavailable: could not read the collection: {error}"))?;
    if collection.is_none() {
        return Err(format!("not_found: no collection {collection_id}"));
    }
    let item_id = uuid::Uuid::new_v4().to_string();
    let title = title_with_override(file, overrides);
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| format!("unavailable: could not begin the import: {error}"))?;
    let admitted = (|| {
        if !overrides.allow_duplicate {
            if let Some(existing) = find_duplicate(conn, collection_id, file)? {
                return Ok(Some(existing));
            }
        }
        let now = now_ms();
        conn.execute(
            "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                item_id,
                title,
                collection_id,
                provenance(file, stored_name, overrides).to_string(),
                now
            ],
        )
        .map_err(|error| format!("unavailable: could not create the item: {error}"))?;
        Ok::<_, String>(None)
    })();
    match admitted {
        Ok(Some(existing)) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Ok(ImportOutcome::Duplicate { item_id: existing });
        }
        Ok(None) => conn
            .execute_batch("COMMIT")
            .map_err(|error| format!("unavailable: could not commit the item: {error}"))?,
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(error);
        }
    }

    let item_dir = data_dir.join("assets").join(collection_id).join(&item_id);
    let copied = (|| {
        std::fs::create_dir_all(&item_dir)
            .map_err(|error| format!("unavailable: could not create the item folder: {error}"))?;
        let destination = item_dir.join(format!("{}_{stored_name}", uuid::Uuid::new_v4()));
        std::fs::copy(&file.path, &destination)
            .map_err(|error| format!("unavailable: could not copy {stored_name}: {error}"))?;
        let mut pages = Vec::new();
        if file.kind == FileKind::Pdf {
            let bytes = std::fs::read(&destination)
                .map_err(|error| format!("unavailable: could not read the copy: {error}"))?;
            // The page assets are named after the stored copy, as the app has
            // always named them (`splitPdfPages` with the copy's base name).
            let base = title_for(stored_name);
            let limits = crate::ocr::commands::split_limits_for(&item_dir);
            pages = crate::ocr::pdf::split_pdf_to_files(&bytes, &item_dir, &base, &limits)
                .map_err(|error| {
                    format!("invalid_file: {stored_name} could not be split into pages: {error}")
                })?;
            if pages.is_empty() {
                return Err(format!("invalid_file: {stored_name} has no pages"));
            }
        }
        Ok((destination, pages))
    })();
    let (destination, pages) = match copied {
        Ok(copied) => copied,
        Err(error) => {
            discard(conn, &item_id, &item_dir);
            return Err(error);
        }
    };

    // Hashed before the transaction: reading the files can take a moment.
    let stored_hash = crate::asset_history::sha256_file(&destination);
    let page_hashes: Vec<Option<String>> = pages
        .iter()
        .map(|(_, page_path)| crate::asset_history::sha256_file(page_path))
        .collect();
    // The text layer is read outside any transaction: parsing pages must
    // not hold the BEGIN IMMEDIATE lock. Publishing happens with the asset
    // rows below, in the same commit.
    let native_texts: Vec<Option<(String, crate::derived_source::SourceStamp)>> = pages
        .iter()
        .map(|(_, page_path)| {
            let page_key = stored_key(page_path, data_dir).ok()?;
            native_text_of_page(page_path, &page_key)
        })
        .collect();
    let recorded = (|| {
        conn.execute_batch("BEGIN IMMEDIATE").map_err(|error| {
            format!("unavailable: could not begin recording the files: {error}")
        })?;
        let rows = (|| {
            let original_key = stored_key(&destination, data_dir)?;
            let parent = insert_asset(
                conn,
                &NewAsset {
                    item_id: &item_id,
                    path: &original_key,
                    kind: file.kind,
                    size: file.size_bytes,
                    sort_index: 0,
                    parent: None,
                    page_number: None,
                },
            )?;
            crate::asset_history::record_best_effort(
                conn,
                &crate::asset_history::ProcessEvent::new(
                    &parent,
                    crate::asset_history::PROCESS_IMPORT,
                    "EntropIA (importación de archivo)",
                )
                .params(import_params(file, stored_name, overrides))
                .input_sha256(stored_hash.clone())
                .output_sha256(stored_hash.clone()),
            );
            for (index, ((page_number, page_path), page_hash)) in
                pages.iter().zip(&page_hashes).enumerate()
            {
                let size = std::fs::metadata(page_path)
                    .map(|meta| meta.len())
                    .unwrap_or(0);
                let page_key = stored_key(page_path, data_dir)?;
                let page_asset = insert_asset(
                    conn,
                    &NewAsset {
                        item_id: &item_id,
                        path: &page_key,
                        kind: FileKind::Pdf,
                        size,
                        sort_index: i64::from(*page_number) - 1,
                        parent: Some(&parent),
                        page_number: Some(i64::from(*page_number)),
                    },
                )?;
                crate::asset_history::record_best_effort(
                    conn,
                    &crate::asset_history::ProcessEvent::new(
                        &page_asset,
                        crate::asset_history::PROCESS_PAGE_SPLIT,
                        "EntropIA split_pdf_to_files (crate lopdf)",
                    )
                    .params(serde_json::json!({
                        "parentAssetId": parent,
                        "page": page_number,
                        "pageCount": pages.len(),
                    }))
                    .input_sha256(stored_hash.clone())
                    .output_sha256(page_hash.clone()),
                );
                // S4: a usable text layer is stored at once, exactly as the
                // OCR executor's native result would publish it (same rows,
                // method, history event and stamp). Pages without one keep
                // no extraction, as before.
                if let Some((text, source)) =
                    native_texts.get(index).and_then(|native| native.as_ref())
                {
                    crate::processing::ocr::publish_ocr_output(
                        conn,
                        &page_asset,
                        &crate::processing::ocr::native_page_output(text.clone(), source.clone()),
                    )?;
                }
            }
            crate::nlp::fts::index_item_from_db(conn, &item_id)
                .map_err(|error| format!("unavailable: could not index the item: {error}"))?;
            Ok::<_, String>(1 + pages.len())
        })();
        match rows {
            Ok(count) => {
                conn.execute_batch("COMMIT")
                    .map_err(|error| format!("unavailable: could not commit the files: {error}"))?;
                Ok(count)
            }
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    })();
    match recorded {
        Ok(assets) => Ok(ImportOutcome::Imported {
            item_id,
            title,
            assets,
        }),
        Err(error) => {
            discard(conn, &item_id, &item_dir);
            Err(error)
        }
    }
}
