use super::*;
use std::{fs, path::Path};

const SEARCH_PYTHON: &str = "ctrl-shift-p p y t h o n";

fn preview(window: &mut Window, cx: &mut App) -> gpui::Entity<Reader> {
    let view = open_reader(Session::reference_fixture().unwrap(), window, cx);
    view.update(cx, |reader, _| reader.preview_catalog());
    view
}

async fn setup(cx: &mut TestAppContext) -> (VisualTestContext, gpui::Entity<Reader>) {
    let window = cx
        .update(|cx| cx.open_window(Default::default(), preview))
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let view = window.root(&mut cx).unwrap();
    cx.run_until_parked();
    (cx, view)
}

fn fail(reader: &mut Reader, cx: &mut Context<Reader>) {
    reader.finish_preview_install(Err("Python: download interrupted".into()), cx);
}

fn succeed(reader: &mut Reader, cx: &mut Context<Reader>) {
    // Install the preview catalog's exact version into the real fixture library.
    let pack = reader.session.root.join("python.quickref");
    fs::create_dir_all(pack.join("pages")).unwrap();
    fs::write(
        pack.join("manifest.json"),
        r#"{"format_version":1,"id":"python","name":"Python","version":"3.13","attribution":"Offline example"}"#,
    )
    .unwrap();
    fs::write(
        pack.join("symbols.json"),
        r#"[{"name":"dict.get","kind":"Method","target":"index.html#dict.get"}]"#,
    )
    .unwrap();
    fs::write(
        pack.join("pages/index.html"),
        "<h1>Python</h1><h2 id='dict.get'>dict.get(key, default=None)</h2><p>Return the default for an absent key.</p>",
    )
    .unwrap();
    let source = quickref_core::Library::open(&reader.session.root)
        .unwrap()
        .import(&pack)
        .unwrap();
    reader.finish_preview_install(Ok(source), cx);
}

#[gpui::test]
async fn keyboard_opens_installed_home(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    cx.simulate_keystrokes("ctrl-shift-p up");
    view.read_with(&cx, |r, _| assert!(r.command.unwrap() > 1));
    cx.simulate_keystrokes("down");
    view.read_with(&cx, |r, _| assert_eq!(r.command, Some(0)));
    cx.simulate_keystrokes("down s u r v e y");
    view.read_with(&cx, |r, _| assert_eq!(r.command, Some(0)));
    assert!(cx.debug_bounds("command-0").is_some());
    assert!(
        cx.debug_bounds("command-1").is_none(),
        "duplicate catalog row"
    );
    cx.simulate_keystrokes("enter");
    view.read_with(&cx, |r, _| {
        assert!(r.command.is_none() && r.session.picker.is_none());
        let page = r.session.current.as_ref().unwrap();
        assert_eq!(page.source.name, "Survey Field Guide");
        assert_eq!(page.blocks[0].text, "Symbol index");
    });
    cx.simulate_keystrokes("ctrl-[");
    view.read_with(&cx, |r, _| {
        assert_eq!(
            r.session.current.as_ref().unwrap().hit.name,
            "HashMap::entry"
        )
    });
}

#[gpui::test]
async fn catalog_install_retries_and_opens_home(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    cx.simulate_keystrokes(SEARCH_PYTHON);
    assert!(cx.debug_bounds("command-0").is_some());
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("palette-progress").is_some());
    view.update(&mut cx, fail);
    cx.run_until_parked();
    assert!(cx.debug_bounds("palette-progress").is_none());
    assert!(cx.debug_bounds("palette-error").is_some());
    view.read_with(&cx, |r, cx| {
        assert_eq!(r.command_input.read(cx).value().as_ref(), "python");
        assert_eq!(
            r.session.current.as_ref().unwrap().hit.name,
            "HashMap::entry"
        );
    });
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("palette-error").is_none());
    assert!(cx.debug_bounds("palette-progress").is_some());
    view.update(&mut cx, succeed);
    cx.run_until_parked();
    view.read_with(&cx, |r, _| {
        assert!(r.command.is_none() && r.error.is_none());
        assert_eq!(r.library.screen, Screen::Reader);
        let page = r.session.current.as_ref().unwrap();
        assert_eq!(page.source.id, "python");
        assert_eq!(page.source.version, "3.13");
        assert_eq!(page.blocks[0].text, "Python");
    });
    cx.simulate_keystrokes("ctrl-[");
    view.read_with(&cx, |r, _| {
        assert_eq!(
            r.session.current.as_ref().unwrap().hit.name,
            "HashMap::entry"
        )
    });
}

#[gpui::test]
async fn dismissed_install_does_not_replace_a_new_palette(cx: &mut TestAppContext) {
    let (mut cx, view) = setup(cx).await;
    cx.simulate_keystrokes(SEARCH_PYTHON);
    cx.simulate_keystrokes("enter escape");
    view.read_with(&cx, |r, _| assert!(r.command.is_none()));
    cx.simulate_keystrokes("ctrl-shift-p r u s t");
    view.update(&mut cx, succeed);
    cx.run_until_parked();
    view.read_with(&cx, |r, cx| {
        assert!(r.session.sources.iter().any(|s| s.id == "python"));
        assert_eq!(
            r.session.current.as_ref().unwrap().hit.name,
            "HashMap::entry"
        );
        assert!(r.command.is_some());
        assert_eq!(r.command_input.read(cx).value().as_ref(), "rust");
    });
}

pub(super) fn capture_frames(cx: &mut gpui::HeadlessAppContext, output: &Path) {
    let window = cx.open_window(size(px(1140.), px(724.)), preview).unwrap();
    let capture = |cx: &mut gpui::HeadlessAppContext, name: &str, keys| {
        draw_after_keys(cx, window, keys);
        let image = cx.capture_screenshot(window.into()).unwrap();
        image
            .save(output.join(format!("palette-{name}.png")))
            .unwrap();
        image
    };
    draw_after_keys(cx, window, "");
    let installed = capture(cx, "installed", "ctrl-shift-p s u r v e y");
    assert!(installed != capture(cx, "open", "enter"));
    let catalog = capture(cx, "catalog", SEARCH_PYTHON);
    let progress = capture(cx, "progress", "enter");
    assert!(catalog != progress);
    window.update(cx, |r, _, cx| fail(r, cx)).unwrap();
    let error = capture(cx, "error", "");
    assert!(error != progress && error != catalog);
    draw_after_keys(cx, window, "enter");
    window.update(cx, |r, _, cx| succeed(r, cx)).unwrap();
    assert!(error != capture(cx, "success", ""));
}
