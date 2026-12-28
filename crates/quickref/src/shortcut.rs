use super::Reader;
use futures::{StreamExt, channel::mpsc};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use gpui::{App, Context, Task, Window};

// A macOS app can outlive every reader window. Keep the registration and
// foreground listener alive until the app exits, not just until the first close.
struct Registration {
    _manager: GlobalHotKeyManager,
    _listener: Task<()>,
}
impl gpui::Global for Registration {}

fn shortcut() -> HotKey {
    HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
}

pub(super) fn install(cx: &mut App) {
    if std::env::var("QUICKREF_DISABLE_GLOBAL_SHORTCUT").as_deref() == Ok("1") {
        return;
    }
    #[cfg(target_os = "linux")]
    if cx.compositor_name() != "X11" {
        return;
    }
    let (tx, rx) = mpsc::unbounded();
    // The native callback may run on the X11 thread. Only GPUI's foreground task touches the UI.
    GlobalHotKeyEvent::set_event_handler(Some(move |event| {
        let _ = tx.unbounded_send(event);
    }));
    let manager = GlobalHotKeyManager::new().and_then(|manager| {
        manager.register(shortcut())?;
        Ok(manager)
    });
    match manager {
        Ok(manager) => {
            cx.set_global(Registration {
                _manager: manager,
                _listener: listen(rx, cx, hide),
            });
        }
        Err(error) => eprintln!("QuickRef: cannot register Ctrl+Alt+Space: {error}"),
    }
}

fn listen(
    mut events: mpsc::UnboundedReceiver<GlobalHotKeyEvent>,
    cx: &App,
    hide: impl Fn(&mut Window, &mut Context<Reader>) + 'static,
) -> Task<()> {
    let id = shortcut().id();
    cx.spawn(async move |cx| {
        while let Some(event) = events.next().await {
            if event.id != id || event.state != HotKeyState::Pressed {
                continue;
            }
            cx.update(|cx| {
                if let Some(handle) = cx
                    .windows()
                    .into_iter()
                    .find_map(|w| w.downcast::<Reader>())
                {
                    let _ = handle.update(cx, |reader, window, cx| {
                        if window.is_window_active() {
                            hide(window, cx);
                        } else {
                            summon(reader, window, cx);
                        }
                    });
                } else {
                    #[cfg(any(target_os = "macos", all(test, feature = "ui-tests")))]
                    super::macos::show(cx, summon);
                }
            });
        }
    })
}

fn hide(_window: &mut Window, _cx: &mut Context<Reader>) {
    #[cfg(target_os = "macos")]
    _cx.hide();
    // The Linux app-level hide API is a no-op. Let the X11 window manager
    // iconify the window; activation requests restore it on the next press.
    #[cfg(target_os = "linux")]
    _window.minimize_window();
}

fn summon(reader: &mut Reader, window: &mut Window, cx: &mut Context<Reader>) {
    cx.activate(true);
    window.activate_window();
    if reader.command.is_some() {
        reader.toggle_commands(window, cx);
    }
    reader.close_font_picker();
    reader.docset_menu = None;
    reader.session.cancel();
    // Re-enter edit mode on render to clear and refocus even an already-open picker.
    reader.editing = false;
    reader.error = reader
        .session
        .search(false, String::new())
        .err()
        .map(|e| e.to_string());
    cx.notify();
}

#[cfg(all(test, feature = "ui-tests"))]
pub(super) fn capture_summon(cx: &mut gpui::HeadlessAppContext, output: &std::path::Path) {
    use gpui::{px, size};
    let window = cx
        .open_window(size(px(1140.), px(724.)), |window, cx| {
            super::open_reader(super::Session::reference_fixture().unwrap(), window, cx)
        })
        .unwrap();
    super::tests::draw_after_keys(cx, window, "");
    window.update(cx, summon).unwrap();
    super::tests::draw_after_keys(cx, window, "");
    super::tests::draw_after_keys(cx, window, "r o t a t e");
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(output.join("summon.png"))
        .unwrap();
    for (name, url) in [
        ("quicklink-search", "quickref://search?q=orbit:rotate"),
        (
            "quicklink-show",
            "quickref://show?ref=rust-collections:HashMap::get",
        ),
    ] {
        window
            .update(cx, |reader, window, cx| {
                super::macos::apply_link(
                    reader,
                    window,
                    cx,
                    quickref::Quicklink::parse(url).unwrap(),
                );
            })
            .unwrap();
        super::tests::draw_after_keys(cx, window, "");
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(output.join(format!("{name}.png")))
            .unwrap();
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::*;
    use crate::{Session, open_reader};
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    async fn shortcut_reopens_closed_reader_with_global_search(cx: &mut TestAppContext) {
        let (tx, rx) = mpsc::unbounded();
        let _task = cx.update(|cx| {
            crate::macos::install(cx, Session::reference_fixture);
            crate::macos::reopen(cx);
            listen(rx, cx, |_, _| unreachable!("the reader was closed"))
        });
        cx.run_until_parked();
        let first = cx.read(|cx| cx.windows()[0]);
        cx.simulate_keystrokes(first, "cmd-l cmd-w");
        assert!(cx.read(|cx| cx.windows().is_empty()));
        tx.unbounded_send(GlobalHotKeyEvent {
            id: shortcut().id(),
            state: HotKeyState::Pressed,
        })
        .unwrap();
        cx.run_until_parked();
        let next = cx.read(|cx| cx.windows()[0].downcast::<Reader>().unwrap());
        cx.simulate_keystrokes(next.into(), "m a p");
        next.update(cx, |reader, _, _| {
            let picker = reader.session.picker.as_ref().unwrap();
            assert!(!picker.scoped);
            assert_eq!(picker.query, "map");
        })
        .unwrap();
    }

    #[gpui::test]
    async fn summon_focuses_fresh_global_search(cx: &mut TestAppContext) {
        let session = Session::fixtures().unwrap();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |w, cx| open_reader(session, w, cx))
            })
            .await
            .unwrap();
        let (tx, rx) = mpsc::unbounded();
        let other = cx.add_window(|_, _| gpui::EmptyView);
        let _task = cx.update(|cx| {
            // Simulate the desktop returning focus to the previous window.
            listen(rx, cx, move |_, cx| {
                other.update(cx, |_, w, _| w.activate_window()).unwrap();
            })
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let reader = window.root(&mut cx).unwrap();
        let send = |id, state| tx.unbounded_send(GlobalHotKeyEvent { id, state }).unwrap();
        let id = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space).id();
        cx.simulate_keystrokes("ctrl-k a x i s");
        other
            .update(&mut cx, |_, w, _| w.activate_window())
            .unwrap();
        send(id, HotKeyState::Released);
        send(id + 1, HotKeyState::Pressed);
        cx.run_until_parked();
        reader.read_with(&cx, |reader, cx| {
            assert_eq!(cx.active_window(), Some(other.into()));
            let picker = reader.session.picker.as_ref().unwrap();
            assert!(picker.scoped);
            assert_eq!(picker.query, "axis");
        });
        for keys in [
            "",
            "escape ctrl-f r",
            "escape ctrl-shift-p n",
            "escape ctrl-,",
        ] {
            if !keys.is_empty() {
                cx.simulate_keystrokes(keys);
            }
            send(id, HotKeyState::Pressed);
            cx.run_until_parked();
            cx.simulate_keystrokes("b e a r");
            reader.read_with(&cx, |reader, cx| {
                assert_eq!(cx.active_window(), Some(window.into()));
                assert!(reader.command.is_none() && reader.find.is_none());
                let picker = reader.session.picker.as_ref().unwrap();
                assert!(!picker.scoped);
                assert_eq!(picker.query, "bear");
                assert_eq!(picker.results[0].hit.name, "bearing");
                assert_eq!(reader.session.current.as_ref().unwrap().hit.name, "rotate");
            });
            send(id, HotKeyState::Pressed);
            cx.run_until_parked();
            reader.read_with(&cx, |reader, cx| {
                assert_eq!(cx.active_window(), Some(other.into()));
                assert_eq!(reader.session.picker.as_ref().unwrap().query, "bear");
                assert_eq!(reader.session.current.as_ref().unwrap().hit.name, "rotate");
            });
        }
    }
}
