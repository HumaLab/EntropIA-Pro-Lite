//! The engine the library reads its scanned pages with: which one the user
//! chose, what it needs to run, and the page provider of the shared one.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::bibliography::ocr_contract::SHARED_PAGE_MODEL_ID;
use crate::bibliography::selective_ocr::PageOcrProvider;
use crate::ocr::shared_engine::{self, OcrlEngine};
use crate::processing::ocr::OCRL_PACKAGE_REQUIRED_CODE;
use crate::processing::scheduler::ExecOutput;

/// Setting that chooses the library's engine in Lite: `ocrh`, the default, or
/// `ocrl`. Pro ignores it and follows [`OcrlEngine::chosen`].
pub const LIBRARY_OCR_SETTING_ENGINE: &str = "library_ocr_engine";

/// The engines the library can read with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryOcrEngine {
    /// The shared OCRL engine: PP-DocLayoutV4 + PP-OCRv6 Tiny, on this
    /// computer, from the downloaded package.
    Shared,
    /// PP-OCRv5 Latin over the whole page, on this computer. Pro only.
    V5Latin,
    /// The remote GLM-OCR, paid with the user's key. Lite only.
    Glm,
}

impl LibraryOcrEngine {
    /// The engine a work processed now is read with. In Lite the user's choice
    /// stands without the package, and the work waits for it: its pages never
    /// go to the cloud instead. In Pro v5 reads until the package is there. A
    /// missing, blank or unknown setting is the default.
    ///
    /// `package_installed` is asked only when the answer depends on it: it may
    /// read 70 MB.
    pub fn chosen(conn: &Connection, package_installed: impl FnOnce() -> bool) -> Self {
        if cfg!(feature = "local-ml") {
            return match OcrlEngine::chosen(conn) {
                OcrlEngine::Tiny if package_installed() => Self::Shared,
                OcrlEngine::Tiny | OcrlEngine::V5Latin => Self::V5Latin,
            };
        }
        match crate::settings::get_raw_setting(conn, LIBRARY_OCR_SETTING_ENGINE) {
            Some(value) if value.trim() == "ocrl" => Self::Shared,
            _ => Self::Glm,
        }
    }

    /// [`Self::chosen`] for the archive `conn` has open. Blocking thread only.
    pub(crate) fn of_archive(conn: &Connection) -> Self {
        Self::chosen(conn, || package_installed(conn))
    }

    /// Whether this engine has what it needs in the archive `conn` has open.
    pub(crate) fn can_run(self, conn: &Connection) -> bool {
        match self {
            Self::Shared => package_installed(conn),
            Self::V5Latin => true,
            Self::Glm => !crate::ocr::get_glm_ocr_api_key(conn).is_empty(),
        }
    }

    /// The name the interface gets.
    pub fn id(self) -> &'static str {
        match self {
            Self::Shared => OcrlEngine::Tiny.id(),
            Self::V5Latin => OcrlEngine::V5Latin.id(),
            Self::Glm => "glm",
        }
    }
}

/// Whether the shared engine's package is installed for the archive `conn` has
/// open. An archive without a file has no models beside it.
fn package_installed(conn: &Connection) -> bool {
    conn.path()
        .filter(|path| !path.is_empty())
        .is_some_and(|path| OcrlEngine::Tiny.package_installed(Path::new(path)))
}

type Check = Box<dyn Fn() -> Result<(), String> + Send + Sync>;
type Read = Box<dyn Fn(&[u8]) -> Result<String, String> + Send + Sync>;

/// The shared OCRL engine as the library reads with it: page by page, with its
/// layout, reading order and line rescue, and never a whole document.
pub struct SharedPageOcr {
    check: Check,
    read: Read,
}

impl SharedPageOcr {
    pub fn new(db_path: PathBuf) -> Self {
        let models = db_path.clone();
        Self::with_engine(
            move || {
                if !OcrlEngine::Tiny.package_installed(&models) {
                    return Err("configuration: el paquete de OCRL no está instalado o está dañado. Descargalo en Configuración, o elegí OCRH para la Biblioteca.".to_string());
                }
                shared_engine::ensure_loaded(&models)
            },
            move |image| shared_engine::read_page(&db_path, image).map(|page| page.ocr.text),
        )
    }

    /// The same provider over another way of checking and reading, so tests
    /// need no models.
    pub fn with_engine(
        check: impl Fn() -> Result<(), String> + Send + Sync + 'static,
        read: impl Fn(&[u8]) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            check: Box::new(check),
            read: Box::new(read),
        }
    }
}

impl PageOcrProvider for SharedPageOcr {
    fn recognize_page(&self, image: &[u8]) -> Result<String, String> {
        (self.read)(image)
    }

    fn ready(&self) -> Result<(), String> {
        (self.check)()
    }

    /// It has no key and no network: what it can lack is its package. Lite
    /// waits for it. Pro tries again, and that attempt reads with v5.
    fn map_error(&self, error: &str) -> ExecOutput {
        let message = error.to_string();
        if !error.starts_with("configuration:") {
            return ExecOutput::Fatal {
                code: "ocr_failed".to_string(),
                message,
            };
        }
        if cfg!(feature = "local-ml") {
            return ExecOutput::Retryable {
                code: "provider_transient".to_string(),
                message,
            };
        }
        ExecOutput::Blocked {
            code: OCRL_PACKAGE_REQUIRED_CODE.to_string(),
            message,
        }
    }

    fn page_unit(&self) -> &'static str {
        "ocrl-page"
    }

    fn name(&self) -> &str {
        "paddle"
    }

    fn model_id(&self) -> &str {
        SHARED_PAGE_MODEL_ID
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_follows_the_variant_the_setting_and_the_package() {
        use LibraryOcrEngine::{Glm, Shared, V5Latin};
        let conn = Connection::open_in_memory().unwrap();
        // An archive without settings is the default too.
        let default = if cfg!(feature = "local-ml") {
            V5Latin
        } else {
            Glm
        };
        let unasked = || panic!("hashed the package for an engine nobody chose");
        assert_eq!(LibraryOcrEngine::chosen(&conn, unasked), default);
        conn.execute_batch("CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();
        // (library_ocr_engine, ocrl_engine, package, Lite, Pro)
        for (library, ocrl, package, lite, pro) in [
            ("", "", true, Glm, V5Latin),
            ("", "", false, Glm, V5Latin),
            ("ocrh", "tiny", true, Glm, Shared),
            ("ocrl", "tiny", true, Shared, Shared),
            ("ocrl", "tiny", false, Shared, V5Latin),
            (" ocrl\n", "v5_latin", true, Shared, V5Latin),
            ("OCRL", "v5_latin", false, Glm, V5Latin),
            ("glm", "other", true, Glm, V5Latin),
        ] {
            for (key, value) in [("library_ocr_engine", library), ("ocrl_engine", ocrl)] {
                conn.execute(
                    "INSERT OR REPLACE INTO app_settings VALUES (?1, ?2)",
                    [key, value],
                )
                .unwrap();
            }
            assert_eq!(
                LibraryOcrEngine::chosen(&conn, || package),
                if cfg!(feature = "local-ml") {
                    pro
                } else {
                    lite
                },
                "{library:?} {ocrl:?} package={package}"
            );
        }
    }

    #[test]
    fn the_shared_engine_names_its_pages_with_a_four_field_contract() {
        let contract = SharedPageOcr::new(PathBuf::from("unused.sqlite")).ocr_contract();
        assert_eq!(contract, "ocr-v1:paddle:PP-DocLayoutV4_PP-OCRv6_tiny:p1");
        assert_ne!(
            contract,
            crate::bibliography::processing::production_page_ocr_contract()
        );
    }
}
