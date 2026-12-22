use super::{Outcome, Reader, Screen, Session};
use gpui::{App, Entity, HeadlessAppContext, TestAppContext, VisualTestContext, Window, px, size};
use quickref_core::{
    Library,
    website::{self, Plan, Progress, Report},
};
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
};

fn import_screen(window: &mut Window, cx: &mut App) -> Entity<Reader> {
    let view = crate::open_reader(Session::empty_fixture().unwrap(), window, cx);
    view.update(cx, |reader, _| reader.switch(Screen::Import));
    view
}

#[test]
#[ignore = "explicit live website import; requires QUICKREF_WEBSITE_URL and a headless graphics adapter"]
fn capture_live_website() {
    let url = env::var("QUICKREF_WEBSITE_URL")
        .expect("set QUICKREF_WEBSITE_URL to a public HTTPS documentation URL");
    let scope = env::var("QUICKREF_WEBSITE_SCOPE").ok();
    let output = env::var_os("QUICKREF_WEBSITE_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut key = DefaultHasher::new();
            (&url, &scope).hash(&mut key);
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../artifacts/gpui/website-{:016x}",
                key.finish()
            ))
        });
    fs::create_dir_all(&output).unwrap();
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let window = cx
        .open_window(size(px(1140.), px(724.)), import_screen)
        .unwrap();
    let capture = |cx: &mut HeadlessAppContext, name: &str| {
        crate::tests::draw_after_keys(cx, window, "");
        let path = output.join(format!("{name}.png"));
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(&path)
            .unwrap();
        eprintln!("Saved {}", path.display());
    };
    window
        .update(&mut cx, |reader, window, cx| {
            reader
                .library
                .website
                .url
                .update(cx, |state, cx| state.set_value(url, window, cx));
            reader.start_website(cx);
        })
        .unwrap();
    cx.run_until_parked();
    let (root, plan) = window
        .update(&mut cx, |reader, window, cx| {
            let site = &reader.library.website;
            let form = site
                .form
                .as_ref()
                .unwrap_or_else(|| panic!("Preview failed: {:?}", site.message));
            if let Some(scope) = scope {
                assert_eq!(form.mode, "site", "Go scope is selected by mode");
                form.scope
                    .update(cx, |state, cx| state.set_value(scope, window, cx));
            }
            (reader.session.root.clone(), form.plan(cx))
        })
        .unwrap();
    capture(&mut cx, "preview");

    // The headless dispatcher runs background work synchronously. Draw directly from the real
    // crawler callback so even the first progress frame is available before install returns.
    let cancel = window
        .update(&mut cx, |reader, _, cx| reader.begin_website(cx))
        .unwrap();
    let mut captured = None;
    let result = website::install(
        &mut Library::open(&root).unwrap(),
        &plan,
        &mut |progress| {
            let pages = progress.pages;
            if captured.is_none() || (captured == Some(0) && pages > 0) {
                window
                    .update(&mut cx, |reader, _, cx| {
                        reader.website_progress(progress, cx)
                    })
                    .unwrap();
                capture(&mut cx, "progress");
                captured = Some(pages);
            }
        },
        &|| cancel.load(Ordering::Relaxed),
    );
    window
        .update(&mut cx, |reader, window, cx| {
            reader.finish_website(result.map(Outcome::Installed), window, cx);
            let site = &reader.library.website;
            let report = site
                .installed
                .as_ref()
                .unwrap_or_else(|| panic!("Install failed: {:?}", site.message));
            eprintln!("{report:?}");
            assert!(reader.error.is_none(), "{:?}", reader.error);
        })
        .unwrap();
    assert!(captured.is_some(), "No progress from website::install");
    capture(&mut cx, "success");
    window
        .update(&mut cx, |reader, _, cx| {
            reader.open_website(cx);
            assert!(reader.session.current.is_some(), "{:?}", reader.error);
        })
        .unwrap();
    capture(&mut cx, "open");
}

async fn setup(cx: &mut TestAppContext) -> (VisualTestContext, Entity<Reader>) {
    let window = cx
        .update(|cx| cx.open_window(Default::default(), import_screen))
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let view = window.root(&mut cx).unwrap();
    cx.run_until_parked();
    (cx, view)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let position = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(position, Default::default());
    cx.run_until_parked();
}

fn preview(cx: &mut VisualTestContext, view: &Entity<Reader>, mode: &str, scope: &str) {
    let plan = Plan {
        url: format!("{scope}/api"),
        scope: scope.into(),
        mode: mode.into(),
        id: "test".into(),
        name: "Test".into(),
        version: "1".into(),
    };
    cx.update(|window, cx| {
        view.update(cx, |reader, cx| {
            reader.begin_website(cx);
            reader.finish_website(Ok(Outcome::Preview(plan)), window, cx);
        })
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn website_and_catalog_jobs_are_independent(cx: &mut TestAppContext) {
    use crate::collection::Request;
    let (mut cx, view) = setup(cx).await;
    preview(&mut cx, &view, "site", "https://actualbudget.org/docs");
    let cancel = view.update(&mut cx, |reader, cx| {
        reader.preview_catalog();
        let entries = &mut reader.library.discovery.entries;
        let mut rails = entries[0].clone();
        rails.name = "Ruby on Rails".into();
        rails.id = "rails".into();
        entries.push(rails);
        let cancel = reader.begin_website(cx);
        reader.switch(Screen::Discover);
        cx.notify();
        cancel
    });
    click(&mut cx, "download-0");
    cx.simulate_keystrokes("ctrl-shift-p r a i l s enter enter");
    view.update(&mut cx, |reader, cx| {
        let rails = Request::catalog(&reader.library.discovery.entries[1]);
        let go = Request::Popular("Go");
        assert!(reader.library.website.running());
        assert_eq!(
            reader.library.discovery.install_label(&rails),
            Some("Installing…")
        );
        reader.install(vec![go.clone(), go.clone()], cx);
        assert_eq!(reader.library.discovery.install_label(&go), Some("Queued"));
        reader.finish_preview_install(Err("Python failed".into()), cx);
        assert_eq!(
            reader.library.discovery.install_label(&go),
            Some("Installing…")
        );
        assert!(reader.library.palette.error.is_none());
        assert!(reader.library.palette.open_after_install.as_ref() == Some(&rails));
        assert!(!cancel.load(Ordering::Relaxed));
    });
    cancel.store(true, Ordering::Relaxed);
    cx.update(|window, cx| {
        view.update(cx, |reader, cx| {
            reader.finish_website(
                Err(quickref_core::Error::Invalid("stopped".into())),
                window,
                cx,
            );
            assert!(reader.library.discovery.running());
            reader.finish_preview_install(Err("Rails failed".into()), cx);
            let error = reader.library.palette.error.as_deref().unwrap();
            assert!(error.contains("Rails failed") && !error.contains("Python"));
            reader.finish_preview_install(Err("Go failed".into()), cx);
            assert!(!reader.library.busy());
            assert_eq!(
                reader.library.website.message.as_deref(),
                Some("Cancelled.")
            );
        })
    });
}

#[gpui::test]
async fn website_preview_edits_retry_and_cancel(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    // An empty seed and invalid scope are both rejected by core before networking.
    click(&mut cx, "website-action");
    view.read_with(&cx, |reader, _| {
        assert!(!reader.library.busy());
        assert!(reader.library.website.message.is_some());
    });
    preview(&mut cx, &view, "site", "https://example.org/docs");
    cx.update(|window, cx| {
        view.update(cx, |reader, cx| {
            let form = reader.library.website.form.as_ref().unwrap();
            form.version
                .update(cx, |s, cx| s.set_value(" 2 ", window, cx));
            form.scope
                .update(cx, |s, cx| s.set_value("not a URL", window, cx));
        })
    });
    click(&mut cx, "website-action");
    let cancel = view.update(&mut cx, |reader, cx| {
        let site = &reader.library.website;
        assert!(!reader.library.busy() && site.message.is_some());
        let plan = site.form.as_ref().unwrap().plan(cx);
        assert_eq!(plan.scope, "not a URL");
        assert_eq!(plan.version, "2");
        let cancel = reader.begin_website(cx);
        reader.website_progress(
            Progress {
                pages: 1,
                pending: 3,
                assets: 2,
                url: plan.url,
            },
            cx,
        );
        cancel
    });
    click(&mut cx, "cancel-website");
    assert!(cancel.load(Ordering::Relaxed));
    cx.update(|window, cx| {
        view.update(cx, |reader, cx| {
            assert!(reader.library.busy());
            reader.finish_website(
                Err(quickref_core::Error::Invalid("stopped".into())),
                window,
                cx,
            );
            assert!(!reader.library.busy());
            assert_eq!(
                reader.library.website.message.as_deref(),
                Some("Cancelled.")
            );
            assert_eq!(
                reader
                    .library
                    .website
                    .form
                    .as_ref()
                    .unwrap()
                    .plan(cx)
                    .version,
                "2"
            );
            assert!(reader.session.sources.is_empty());
        })
    });
    click(&mut cx, "change-url");
    view.read_with(&cx, |reader, _| {
        assert!(reader.library.website.form.is_none())
    });
}

#[gpui::test]
async fn website_go_scope_controls(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    let scope = "https://pkg.go.dev/example.org/pkg@v1.0.0";
    preview(&mut cx, &view, "package", scope);
    for mode in ["module", "package"] {
        click(&mut cx, mode);
        view.read_with(&cx, |reader, cx| {
            let plan = reader.library.website.form.as_ref().unwrap().plan(cx);
            assert_eq!(plan.mode, mode);
            assert_eq!(plan.scope, scope);
        });
    }
    for mode in ["std", "package"] {
        preview(&mut cx, &view, mode, "https://pkg.go.dev/std@go1.23.0");
        assert!(cx.debug_bounds("module").is_none());
        assert!(cx.debug_bounds("package").is_none());
    }
}

#[gpui::test]
async fn website_success_refreshes_and_opens_the_installed_copy(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    preview(&mut cx, &view, "site", "https://example.org/docs");
    cx.update(|window, cx| {
        view.update(cx, |reader, cx| {
            reader.begin_website(cx);
            let pack =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/fidelity.quickref");
            let source = Library::open(&reader.session.root)
                .unwrap()
                .import(&pack)
                .unwrap();
            let report = Report {
                source,
                pages: 2,
                assets: 0,
                symbols: 1,
                warnings: vec!["Missing image".into()],
            };
            reader.finish_website(Ok(Outcome::Installed(report)), window, cx);
            assert_eq!(reader.session.sources.len(), 1);
            assert!(!reader.library.busy());
            assert_eq!(reader.library.screen, Screen::Import);
        })
    });
    view.read_with(&cx, |reader, _| {
        assert!(!reader.library.website.show_warnings)
    });
    for expanded in [true, false] {
        click(&mut cx, "website-warnings");
        view.read_with(&cx, |reader, _| {
            assert_eq!(reader.library.website.show_warnings, expanded)
        });
    }
    click(&mut cx, "open-website");
    view.read_with(&cx, |reader, _| {
        assert_eq!(reader.library.screen, Screen::Reader);
        assert_eq!(
            reader.session.current.as_ref().unwrap().source.id,
            "fidelity"
        );
    });
}
