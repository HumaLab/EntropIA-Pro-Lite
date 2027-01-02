//! Real WebKit contexts: a second tab alone cannot prove on-disk persistence.
use super::{bounds, profile, viewer};
use tauri::{
    test::{mock_context, noop_assets},
    webview::cookie::Cookie,
    Manager, Url, Webview, WebviewUrl, WebviewWindowBuilder,
};

#[test]
#[ignore = "requires a display; run under xvfb-run -a"]
fn browser_profile_restart() {
    const PHASE: &str = "ENTROPIA_TEST_BROWSER_PHASE";
    let Ok(phase) = std::env::var(PHASE) else {
        let root = tempfile::Builder::new()
            .prefix("entropia-browser-test-")
            .tempdir()
            .unwrap();
        for phase in ["write", "restart", "cleared"] {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "navegador::session_test::browser_profile_restart",
                    "--ignored",
                    "--test-threads=1",
                ])
                .env(PHASE, phase)
                .env("HOME", root.path())
                .env("XDG_DATA_HOME", root.path().join("data"))
                .env("XDG_CONFIG_HOME", root.path().join("config"))
                .env("XDG_CACHE_HOME", root.path().join("cache"))
                .status()
                .unwrap();
            assert!(status.success(), "failed phase: {phase}");
            assert!(
                root.path().join(phase).is_file(),
                "phase did not execute: {phase}"
            );
        }
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("entropia-browser-test-"));
    assert!(matches!(phase.as_str(), "write" | "restart" | "cleared"));
    let app = tauri::Builder::default()
        .any_thread()
        .build(mock_context(noop_assets()))
        .unwrap();
    let handle = app.handle();
    assert!(profile::profile_dir(handle, false)
        .unwrap()
        .starts_with(root.join("data")));
    assert!(handle
        .path()
        .app_cache_dir()
        .unwrap()
        .starts_with(root.join("cache")));
    let cache = crate::path_utils::cache_dir(handle).unwrap();
    assert!(cache.starts_with(root.join("data")));
    std::fs::create_dir_all(&cache).unwrap();
    let pending = || crate::navegador_clear::navegador_clear_pending(handle.clone()).unwrap();
    assert_eq!(pending(), phase == "cleared");
    crate::navegador_clear::on_start(handle, true).unwrap();
    assert!(!pending());
    let blank = Url::parse("about:blank").unwrap();
    let _main = WebviewWindowBuilder::new(&app, "main", WebviewUrl::External(blank.clone()))
        .incognito(true)
        .build()
        .unwrap();
    let bounds = bounds::sanitize(20.0, 80.0, 600.0, 400.0).unwrap();
    let view = |id| handle.get_webview(&super::tabs::label(id)).unwrap();
    let normal = view(
        viewer::open(handle, blank.clone(), bounds, false)
            .unwrap()
            .active
            .unwrap(),
    );
    let add = |private| {
        let id = viewer::new_tab(handle, private).unwrap().active.unwrap();
        viewer::navigate(handle, id, blank.clone()).unwrap();
        view(id)
    };
    let has = |v: &Webview, name: &str| {
        v.cookies_for_url(Url::parse("https://profile.test/").unwrap())
            .unwrap()
            .iter()
            .any(|c| c.name() == name)
    };
    let put = |v: &Webview, name: &str| {
        let cookie = Cookie::parse(format!(
            "{name}=synthetic; Domain=profile.test; Path=/; Max-Age=3600; Secure"
        ))
        .unwrap();
        v.set_cookie(cookie).unwrap();
        assert!(has(v, name));
    };
    assert_eq!(has(&normal, "normal_probe"), phase == "restart");
    assert!(!has(&normal, "private_probe"));
    if phase == "write" {
        put(&normal, "normal_probe");
        assert!(has(&add(false), "normal_probe"));
    }
    let private = add(true);
    assert!(!has(&private, "normal_probe"));
    assert!(!has(&private, "private_probe"));
    if phase == "write" {
        put(&private, "private_probe");
        assert!(!has(&normal, "private_probe"));
    }
    assert!(!has(&handle.get_webview("main").unwrap(), "normal_probe"));
    if phase == "restart" {
        crate::navegador_clear::navegador_schedule_clear(handle.clone()).unwrap();
        assert!(pending());
        assert!(has(&normal, "normal_probe"));
    }
    viewer::close(handle).unwrap();
    std::fs::write(root.join(phase), b"ok").unwrap();
}
