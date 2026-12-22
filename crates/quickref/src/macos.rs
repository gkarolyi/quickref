//! Native application commands must remain available even with no open window.
use super::{Reader, Result, Screen, Session, input};
use gpui::{
    App, Context, Div, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions,
    prelude::*,
};

actions!(
    quickref,
    [
        About,
        Settings,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        ShowReader,
        CloseWindow,
        Minimize,
        Zoom,
        FullScreen,
        Find,
        Commands,
        Help
    ]
);

type ReaderAction = fn(&mut Reader, &mut Window, &mut Context<Reader>);

struct Desktop {
    new_session: fn() -> Result<Session>,
    opening: bool,
    pending: Option<ReaderAction>,
}
impl gpui::Global for Desktop {}

pub(super) fn install(cx: &mut App, new_session: fn() -> Result<Session>) {
    // Install the input bindings before GPUI derives menu key equivalents.
    super::init_theme(cx);
    cx.set_quit_mode(gpui::QuitMode::Explicit);
    cx.set_global(Desktop {
        new_session,
        opening: false,
        pending: None,
    });
    cx.on_action(|_: &Quit, cx| cx.quit())
        .on_action(|_: &Hide, cx| cx.hide())
        .on_action(|_: &HideOthers, cx| cx.hide_other_apps())
        .on_action(|_: &ShowAll, cx| cx.unhide_other_apps())
        .on_action(|_: &ShowReader, cx| cx.defer(reopen))
        .on_action(|_: &Settings, cx| {
            cx.defer(|cx| show(cx, |r, w, cx| navigate(r, Screen::Installed, w, cx)))
        })
        .on_action(|_: &Help, cx| {
            cx.defer(|cx| show(cx, |r, w, cx| navigate(r, Screen::Help, w, cx)))
        })
        .on_action(|_: &About, cx| cx.defer(|cx| show(cx, about)));
    cx.bind_keys([
        KeyBinding::new("cmd-,", Settings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", ShowReader, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-f", Find, None),
        KeyBinding::new("cmd-shift-p", Commands, None),
        KeyBinding::new("cmd-shift-/", Help, None),
    ]);
    use MenuItem as Item;
    cx.set_menus([
        Menu::new("QuickRef").items([
            Item::action("About QuickRef", About),
            Item::separator(),
            Item::action("Settings…", Settings),
            Item::separator(),
            Item::os_submenu("Services", SystemMenuType::Services),
            Item::separator(),
            Item::action("Hide QuickRef", Hide),
            Item::action("Hide Others", HideOthers),
            Item::action("Show All", ShowAll),
            Item::separator(),
            Item::action("Quit QuickRef", Quit),
        ]),
        Menu::new("File").items([
            Item::action("Show QuickRef", ShowReader),
            Item::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            Item::os_action("Undo", input::Undo, OsAction::Undo),
            Item::os_action("Redo", input::Redo, OsAction::Redo),
            Item::separator(),
            Item::os_action("Cut", input::Cut, OsAction::Cut),
            Item::os_action("Copy", input::Copy, OsAction::Copy),
            Item::os_action("Paste", input::Paste, OsAction::Paste),
            Item::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            Item::separator(),
            Item::action("Find…", Find),
        ]),
        Menu::new("View").items([
            Item::action("Command Palette…", Commands),
            Item::separator(),
            Item::action("Toggle Full Screen", FullScreen),
        ]),
        Menu::new("Window").items([
            Item::action("Minimize", Minimize),
            Item::action("Zoom", Zoom),
        ]),
        Menu::new("Help").items([Item::action("QuickRef Help", Help)]),
    ]);
}

pub(super) fn window_actions(root: Div, reader: &Reader, cx: &mut Context<Reader>) -> Div {
    root.on_action(|_: &CloseWindow, w, _| w.remove_window())
        .on_action(|_: &Minimize, w, _| w.minimize_window())
        .on_action(|_: &Zoom, w, _| w.zoom_window())
        .on_action(|_: &FullScreen, w, _| w.toggle_fullscreen())
        .on_action(cx.listener(|r, _: &Commands, w, cx| r.toggle_commands(w, cx)))
        .when(
            reader.library.screen == Screen::Reader && reader.command.is_none(),
            |root| root.on_action(cx.listener(|r, _: &Find, w, cx| r.start_find(cx, w))),
        )
}

fn about(_: &mut Reader, window: &mut Window, cx: &mut Context<Reader>) {
    drop(window.prompt(
        gpui::PromptLevel::Info,
        "QuickRef",
        Some(concat!("Version ", env!("CARGO_PKG_VERSION"))),
        &["OK"],
        cx,
    ));
}

fn navigate(r: &mut Reader, screen: Screen, w: &mut Window, cx: &mut Context<Reader>) {
    if r.command.is_some() {
        r.toggle_commands(w, cx);
    }
    r.docset_menu = None;
    r.stop_find();
    r.switch(screen);
    cx.notify();
}

pub(super) fn reopen(cx: &mut App) {
    if !cx.global::<Desktop>().opening {
        show(cx, |_, _, _| {});
    }
}

pub(super) fn show(cx: &mut App, action: ReaderAction) {
    if let Some(handle) = cx
        .windows()
        .into_iter()
        .find_map(|w| w.downcast::<Reader>())
    {
        cx.activate(true);
        let _ = handle.update(cx, |reader, window, cx| {
            window.activate_window();
            action(reader, window, cx);
        });
        return;
    }
    let desktop = cx.global_mut::<Desktop>();
    desktop.pending = Some(action);
    if !desktop.opening {
        match (desktop.new_session)() {
            Ok(session) => open(cx, session),
            Err(err) => eprintln!("QuickRef: cannot reopen library: {err}"),
        }
    }
}

pub(super) fn open(cx: &mut App, session: Session) {
    // Opening is asynchronous. Dock clicks and hotkeys must share one pending window.
    cx.global_mut::<Desktop>().opening = true;
    let task = super::open_window(cx, session);
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            let desktop = cx.global_mut::<Desktop>();
            desktop.opening = false;
            let action = desktop.pending.take();
            match result {
                Ok(handle) => {
                    cx.activate(true);
                    if let Some(action) = action {
                        let _ = handle.update(cx, action);
                    }
                }
                Err(err) => eprintln!("QuickRef: cannot open window: {err}"),
            }
        });
    })
    .detach();
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    async fn menu_commands_survive_closing_the_last_window(cx: &mut TestAppContext) {
        cx.update(|cx| {
            install(cx, Session::reference_fixture);
            reopen(cx);
            reopen(cx);
        });
        cx.run_until_parked();
        let window = cx.update(|cx| {
            assert_eq!(cx.windows().len(), 1);
            let menus = cx.get_menus().unwrap();
            assert_eq!(
                menus.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
                ["QuickRef", "File", "Edit", "View", "Window", "Help"]
            );
            cx.windows()[0].downcast::<Reader>().unwrap()
        });
        cx.simulate_keystrokes(window.into(), "cmd-shift-p");
        window
            .update(cx, |r, _, _| assert!(r.command.is_some()))
            .unwrap();
        cx.simulate_keystrokes(window.into(), "cmd-,");
        window
            .update(cx, |r, _, _| {
                assert!(r.command.is_none());
                assert!(r.library.screen == Screen::Installed);
            })
            .unwrap();
        cx.simulate_keystrokes(window.into(), "escape cmd-f x cmd-w");
        // Unlike AppKit, GPUI's test platform retains its last active window after removal.
        gpui::VisualTestContext::from_window(window.into(), cx).deactivate_window();
        cx.update(|cx| {
            assert!(cx.windows().is_empty());
            assert!(cx.is_action_available(&Quit));
            assert!(!cx.is_action_available(&CloseWindow));
            cx.dispatch_action(&Settings);
        });
        cx.run_until_parked();
        let quit = std::rc::Rc::new(std::cell::Cell::new(false));
        let next = cx.update(|cx| {
            assert_eq!(cx.windows().len(), 1);
            let next = cx.windows()[0].downcast::<Reader>().unwrap();
            assert_ne!(next.window_id(), window.window_id());
            next.update(cx, |r, _, _| assert!(r.library.screen == Screen::Installed))
                .unwrap();
            // The test platform's quit() is a no-op; observe the dispatched application action.
            let seen = quit.clone();
            cx.on_action(move |_: &Quit, cx| {
                seen.set(true);
                cx.propagate();
            });
            next
        });
        cx.simulate_keystrokes(next.into(), "cmd-shift-p cmd-q");
        assert!(quit.get());
    }
}
