use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};
use quickref::{Result, Session};

mod article;
mod collection;
use collection::{Collection, Screen};
mod chrome;
mod commands;
mod find;
mod fonts;
#[cfg(any(target_os = "macos", all(test, feature = "ui-tests")))]
mod macos;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod shortcut;
mod syntax;
mod theme;
use gpui_base::input::{self, InputEvent, InputState};
use theme::*;

type PickerIndex = futures::lock::Mutex<quickref_core::PickerCache>;

// Only builders wait for the mutex. If another task owns the index, the
// current keystroke gets a separate SQLite search, never a queued build.
fn picker_lookup(
    cache: &PickerIndex,
    db: &quickref_core::Library,
    query: &str,
    source: Option<&quickref_core::Source>,
) -> std::result::Result<(Vec<quickref_core::SymbolMatch>, bool), quickref_core::Error> {
    let mut refresh = false;
    if let Some(mut cache) = cache.try_lock() {
        if let Some(results) = cache.search_if_ready(db, query, source)? {
            return Ok((results, false));
        }
        refresh = true;
    }
    Ok((db.search_picker(query, source)?, refresh))
}

struct Reader {
    command: Option<usize>,
    command_input: gpui::Entity<InputState>,
    unified_titlebar: bool,
    library: Collection,
    show_outline: bool,
    docset_menu: Option<usize>,
    docset_scroll: gpui::ScrollHandle,
    font_size: i32,
    fonts: fonts::Fonts,
    copied: Option<(std::rc::Weak<[quickref::Block]>, usize)>,
    copy_timer: Option<gpui::Task<()>>,
    outline_width: u32,
    resizing: bool,
    sidebar: chrome::Sidebar,
    position: Option<(usize, gpui::Pixels)>,
    save_task: Option<gpui::Task<()>>,
    input: gpui::Entity<InputState>,
    editing: bool,
    find: Option<find::Find>,
    find_input: gpui::Entity<InputState>,
    focus: FocusHandle,
    session: Session,
    picker_cache: std::sync::Arc<PickerIndex>,
    error: Option<String>,
}

impl Reader {
    fn zoom(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.font_size = if delta == 0 {
            16
        } else {
            (self.font_size + delta).clamp(12, 24)
        };
        if let Err(e) = std::fs::write(
            self.session.root.join("reader-size"),
            self.font_size.to_string(),
        ) {
            self.error = Some(e.to_string());
        }
        cx.notify();
    }

    fn accept_scope(&mut self, cx: &mut Context<Self>) {
        let suggestions = self.session.suggested_scopes();
        if suggestions.len() > 1 {
            self.session
                .choose_scope(self.session.picker.as_ref().unwrap().query.clone());
            cx.notify();
        } else if let Some(source) = suggestions.into_iter().next().cloned() {
            self.editing = false;
            self.error = self
                .session
                .search_in(Some(source), String::new())
                .err()
                .map(|e| e.to_string());
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> Result<()> {
        let key = &event.keystroke;
        if self.library.screen == Screen::Reader
            && self.session.picker.is_none()
            && self.find.is_none()
            && !key.modifiers.control
            && !key.modifiers.platform
            && !key.modifiers.alt
            && (key.key == "?"
                || key.key_char.as_deref() == Some("?")
                || (key.modifiers.shift && key.key == "/"))
        {
            self.switch(Screen::Help);
            return Ok(());
        }
        if (key.modifiers.control || key.modifiers.platform) && key.key == "," {
            self.switch(if self.library.screen == Screen::Reader {
                Screen::Installed
            } else {
                Screen::Reader
            });
            return Ok(());
        }
        if key.modifiers.platform || key.modifiers.control {
            match key.key.as_str() {
                "k" | "l" => {
                    if key.key == "k" && self.session.picker.as_ref().is_some_and(|p| p.scoped) {
                        return Ok(());
                    }
                    return self
                        .change_scope(key.key == "k" && self.library.screen == Screen::Reader, cx);
                }
                "[" => self.history(false),
                "]" => self.history(true),
                "b" if self.library.screen == Screen::Reader => {
                    self.show_outline = !self.show_outline
                }
                _ => (),
            }
        } else if let Some(p) = &mut self.session.picker {
            match key.key.as_str() {
                "escape" => self.session.cancel(),
                "enter" => self.commit_search()?,
                "up" => p.selected = p.selected.saturating_sub(1),
                "down" => p.move_down(),
                _ => (),
            }
        } else if self.library.screen != Screen::Reader {
            if key.key == "escape" {
                self.switch(Screen::Reader);
            }
        } else if key.key == "backspace" {
            self.history(false);
        }
        Ok(())
    }

    fn change_scope(&mut self, scoped: bool, cx: &mut Context<Self>) -> Result<()> {
        self.close_font_picker();
        let query = self
            .session
            .picker
            .as_ref()
            .map(|p| p.query.clone())
            .unwrap_or_default();
        self.session.search(scoped, String::new())?;
        self.type_query(query, cx)
    }

    fn type_query(&mut self, query: String, cx: &mut Context<Self>) -> Result<()> {
        let Some(p) = &mut self.session.picker else {
            return Ok(());
        };
        if p.query == query {
            return Ok(());
        }
        let source = p.source.clone();
        if query.trim().is_empty() {
            return self.session.search_in(source, query);
        }
        p.results.clear();
        p.recent_count = 0;
        p.selected = 0;
        p.scroll = gpui::ScrollHandle::new();
        p.commit_pending = false;
        p.query = query.clone();
        let root = self.session.root.clone();
        let cache = self.picker_cache.clone();
        let work = cx.background_spawn(async move {
            let db = quickref_core::Library::open_read_only(&root)
                .map_err(|e| e.to_string())?
                .ok_or("Missing library")?;
            picker_lookup(&cache, &db, &query, source.as_ref()).map_err(|e| e.to_string())
        });
        p.lookup = Some(cx.spawn(async move |reader, cx| {
            let result = work.await;
            let _ = reader.update(cx, |this, cx| {
                let Some(p) = &mut this.session.picker else {
                    return;
                };
                p.lookup = None;
                match result {
                    Ok((results, refresh)) => {
                        // Also catch external reinstalls with unchanged slug/version.
                        this.session.picker_warm_pending |= refresh;
                        p.results = results;
                        p.selected = p.selected.min(p.results.len().saturating_sub(1));
                        p.scroll.scroll_to_item(p.selected);
                        if p.commit_pending {
                            this.error = this.commit_search().err().map(|e| e.to_string());
                        }
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        }));
        Ok(())
    }

    fn commit_search(&mut self) -> Result<()> {
        if let Some(p) = &mut self.session.picker
            && p.lookup.is_some()
        {
            p.commit_pending = true;
            return Ok(());
        }
        if self
            .session
            .picker
            .as_ref()
            .is_some_and(|p| p.choices.is_some())
        {
            self.editing = false;
        }
        self.session.commit()?;
        if self.session.picker.is_none() {
            self.switch(Screen::Reader);
        }
        Ok(())
    }

    fn history(&mut self, forward: bool) {
        if forward && self.session.can_go_forward() {
            self.session.forward();
            self.switch(Screen::Reader);
        } else if !forward && self.session.can_go_back() {
            self.session.back();
            self.switch(Screen::Reader);
        }
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.session.picker_warm_pending) {
            let cache = self.picker_cache.clone();
            let root = self.session.root.clone();
            // Defer until this draw has finished. Queued refreshes recheck the
            // installed folders under the lock before doing any expensive work.
            window.defer(cx, move |_, cx| {
                cx.background_spawn(async move {
                    let mut cache = cache.lock().await;
                    if let Ok(Some(db)) = quickref_core::Library::open_read_only(&root) {
                        // Warming is optional: a failed build leaves SQLite available.
                        let _ = cache.warm(&db);
                    }
                })
                .detach();
            });
        }
        if self.library.screen == Screen::Discover {
            self.load_catalog(false, cx);
        }
        let editing = self.session.picker.is_some();
        if editing
            || self.library.screen != Screen::Reader
            || self.find.as_ref().is_some_and(|f| {
                self.session
                    .current
                    .as_ref()
                    .is_none_or(|p| f.page != p.hit.id)
            })
        {
            self.stop_find();
        }
        if self.library.reset_focus {
            self.library.reset_focus = false;
            window.focus(&self.focus, cx);
        }
        if self.editing != editing {
            self.editing = editing;
            if editing {
                let query = self.session.picker.as_ref().unwrap().query.clone();
                self.input.update(cx, |state, cx| {
                    state.set_value(query, window, cx);
                    state.focus(window, cx);
                });
            } else {
                window.focus(&self.focus, cx);
            }
        }
        let toolbar = self.toolbar(cx);
        let content = if self.library.screen == Screen::Reader {
            if self.show_outline {
                self.prepare_sidebar(window, cx);
            }
            if let Some(page) = &self.session.current {
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_outline, |d| d.child(self.outline(page, cx)))
                    .on_children_prepainted({
                        let scroll = page.scroll.clone();
                        let view = cx.weak_entity();
                        let previous = self.position;
                        move |_, window, cx| {
                            let top = scroll.logical_scroll_top();
                            let pos = (top.item_ix, top.offset_in_item);
                            if previous != Some(pos) {
                                let view = view.clone();
                                window.defer(cx, move |_, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.position = Some(pos);
                                        this.save_task = Some(cx.spawn(async move |view, cx| {
                                            cx.background_executor()
                                                .timer(std::time::Duration::from_millis(250))
                                                .await;
                                            let _ = view
                                                .update(cx, |this, _| this.session.save_offset());
                                        }));
                                        cx.notify();
                                    });
                                });
                            }
                        }
                    })
                    .child(article::article(
                        page,
                        self.find.as_ref(),
                        self.font_size,
                        &self.fonts,
                        window.viewport_size().width
                            - px(if self.show_outline {
                                self.outline_width as f32
                            } else {
                                0.
                            }),
                        self.copied.as_ref().and_then(|(blocks, i)| {
                            blocks
                                .ptr_eq(&std::rc::Rc::downgrade(&page.blocks))
                                .then_some(*i)
                        }),
                        cx,
                    ))
            } else {
                self.empty_reader(cx)
            }
        } else {
            self.collection_content(cx)
        };
        let root = div()
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.resizing && event.dragging() {
                    this.outline_width = (f32::from(event.position.x) as u32).clamp(160, 480);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if std::mem::take(&mut this.resizing) {
                        if let Err(e) = std::fs::write(
                            this.session.root.join("outline-width"),
                            this.outline_width.to_string(),
                        ) {
                            this.error = Some(e.to_string());
                        }
                        cx.notify();
                    }
                }),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .when(editing, |d| {
                d.capture_action(cx.listener(|this, _: &input::IndentInline, _, cx| {
                    if !this.session.suggested_scopes().is_empty() {
                        cx.stop_propagation();
                        this.accept_scope(cx);
                    }
                }))
                .capture_action(cx.listener(|this, _: &input::MoveDown, _, cx| {
                    cx.stop_propagation();
                    if let Some(p) = this.session.picker.as_mut() {
                        p.move_down();
                        p.scroll.scroll_to_item(p.selected);
                    }
                    cx.notify();
                }))
                .capture_action(cx.listener(|this, _: &input::MoveUp, _, cx| {
                    cx.stop_propagation();
                    if let Some(p) = this.session.picker.as_mut() {
                        p.selected = p.selected.saturating_sub(1);
                        p.scroll.scroll_to_item(p.selected);
                    }
                    cx.notify();
                }))
                .capture_action(cx.listener(|this, _: &input::Escape, _, cx| {
                    cx.stop_propagation();
                    this.session.cancel();
                    cx.notify();
                }))
            })
            .when(
                self.fonts.picking.is_some() && !editing && self.command.is_none(),
                |d| {
                    d.capture_action(cx.listener(|this, _: &input::Escape, _, cx| {
                        cx.stop_propagation();
                        this.close_font_picker();
                        cx.notify();
                    }))
                },
            )
            .when(self.find.is_some(), |d| {
                d.capture_action(cx.listener(|this, _: &input::Escape, _, cx| {
                    cx.stop_propagation();
                    this.stop_find();
                    cx.notify();
                }))
                .capture_action(cx.listener(
                    |this, action: &input::Enter, _, cx| {
                        cx.stop_propagation();
                        if let (Some(find), Some(page)) = (&mut this.find, &this.session.current) {
                            find.advance(action.shift, page);
                        }
                        cx.notify();
                    },
                ))
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let k = &event.keystroke;
                if let Some(i) = this.docset_menu.take() {
                    if k.modifiers.control || k.modifiers.platform {
                        cx.notify();
                    } else {
                        match k.key.as_str() {
                            "escape" => (),
                            "enter" => this.select_docset(i),
                            "up" | "down" => {
                                let last = this.session.sources.len().saturating_sub(1);
                                let next = if k.key == "up" {
                                    i.saturating_sub(1)
                                } else {
                                    (i + 1).min(last)
                                };
                                this.docset_menu = Some(next);
                                this.docset_scroll.scroll_to_item(next);
                            }
                            _ => this.docset_menu = Some(i),
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
                if (k.modifiers.control || k.modifiers.platform)
                    && k.modifiers.shift
                    && k.key == "p"
                {
                    this.toggle_commands(window, cx);
                    return;
                }
                if this.command.is_some() {
                    return;
                }
                if this.library.screen == Screen::Reader
                    && this.session.picker.is_none()
                    && this.find.is_none()
                    && this.show_outline
                    && this.sidebar_key(k, window, cx)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if this.library.screen == Screen::Reader
                    && this.session.picker.is_none()
                    && (k.modifiers.control || k.modifiers.platform)
                    && let Some(delta) = match k.key.as_str() {
                        "=" | "+" => Some(1),
                        "-" => Some(-1),
                        "0" => Some(0),
                        _ => None,
                    }
                {
                    this.zoom(delta, cx);
                    return;
                }
                if this.library.screen == Screen::Reader
                    && (k.modifiers.control || k.modifiers.platform)
                    && k.key == "f"
                {
                    this.start_find(cx, window);
                    return;
                }
                if this.find.is_some() && k.key == "escape" {
                    this.stop_find();
                } else {
                    this.error = this.key(event, cx).err().map(|e| e.to_string());
                }
                cx.notify();
            }))
            .child(toolbar)
            .when_some(self.find.as_ref(), |d, find| {
                d.child(
                    div()
                        .flex()
                        .justify_center()
                        .flex_none()
                        .p_2()
                        .bg(rgb(PANEL))
                        .child(self.find_field(find, cx)),
                )
            })
            .child(content)
            .when_some(self.error.clone(), |d, e| {
                d.child(div().text_color(rgb(ERROR)).child(e))
            })
            .when(self.session.picker.is_some(), |d| {
                d.child(self.dropdown(cx))
            })
            .when_some(self.docset_menu, |d, i| {
                d.child(self.docsets(i, window, cx))
            })
            .when_some(self.command, |d, i| d.child(self.palette(i, cx)));
        #[cfg(any(target_os = "macos", all(test, feature = "ui-tests")))]
        let root = macos::window_actions(root, self, cx);
        root
    }
}

fn init_theme(cx: &mut App) {
    if !cx.has_global::<gpui_base::Theme>() {
        fonts::register(cx);
        gpui_base::init(cx);
        let theme = gpui_base::Theme::global_mut(cx);
        theme.appearance = gpui_base::ThemeAppearance::Dark;
        theme.tokens.colors = gpui_base::ColorTokens::dark();
    }
}

fn open_reader(session: Session, window: &mut Window, cx: &mut App) -> gpui::Entity<Reader> {
    init_theme(cx);
    let saved = std::fs::read_to_string(session.root.join("scheme")).unwrap_or_default();
    apply(
        SCHEMES.iter().position(|name| *name == saved).unwrap_or(0),
        cx,
    );
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    cx.new(|cx| {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(
            &input,
            |this: &mut Reader, input, event: &InputEvent, cx| {
                let Some(p) = &this.session.picker else {
                    return;
                };
                let result = match event {
                    InputEvent::Change if p.choices.is_some() => {
                        this.session
                            .choose_scope(input.read(cx).value().to_string());
                        Ok(())
                    }
                    InputEvent::Change => this.type_query(input.read(cx).value().to_string(), cx),
                    InputEvent::PressEnter { .. } => this.commit_search(),
                    _ => return,
                };
                this.error = result.err().map(|e| e.to_string());
                cx.notify();
            },
        )
        .detach();
        cx.observe_window_activation(window, |this: &mut Reader, window, cx| {
            if window.is_window_active() {
                match this.session.refresh_installs() {
                    Ok(false) => return,
                    Ok(true) => this.docset_menu = None,
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|this: &mut Reader, _| this.session.save_offset())
            .detach();
        Reader {
            command: None,
            command_input: Reader::command_input(window, cx),
            library: Collection::new(&session, window, cx),
            show_outline: true,
            docset_menu: None,
            docset_scroll: Default::default(),
            fonts: fonts::Fonts::new(&session.root, window, cx),
            font_size: std::fs::read_to_string(session.root.join("reader-size"))
                .ok()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(16)
                .clamp(12, 24),
            copied: None,
            copy_timer: None,
            outline_width: std::fs::read_to_string(session.root.join("outline-width"))
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(320)
                .clamp(160, 480),
            resizing: false,
            sidebar: chrome::Sidebar::new(window, cx),
            position: None,
            save_task: None,
            input,
            editing: false,
            find: None,
            find_input: Reader::make_find_input(window, cx),
            unified_titlebar: cfg!(target_os = "macos"),
            session,
            picker_cache: Default::default(),
            focus,
            error: None,
        }
    })
}

fn main() -> Result<()> {
    let arg = std::env::args_os().nth(1);
    if arg
        .as_ref()
        .is_some_and(|arg| arg == "--version" || arg == "-V")
    {
        println!("QuickRef {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arg.is_some_and(|arg| arg == "--font-licenses") {
        print!("{}", fonts::LICENSES);
        return Ok(());
    }
    let session = Session::desktop()?;
    let app = gpui_platform::application();
    #[cfg(target_os = "macos")]
    let links = macos::register(&app);
    app.run(move |cx: &mut App| {
        #[cfg(target_os = "macos")]
        {
            macos::install(cx, Session::desktop);
            macos::listen(cx, links);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        shortcut::install(cx);
        #[cfg(target_os = "macos")]
        macos::open(cx, session);
        #[cfg(not(target_os = "macos"))]
        open_window(cx, session).detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

fn open_window(
    cx: &mut App,
    session: Session,
) -> gpui::Task<gpui::Result<gpui::WindowHandle<Reader>>> {
    let bounds = Bounds::centered(None, size(px(1140.), px(724.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            #[cfg(target_os = "linux")]
            app_id: Some("quickref".into()),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("QuickRef".into()),
                appears_transparent: cfg!(target_os = "macos"),
                #[cfg(target_os = "macos")]
                traffic_light_position: Some(gpui::point(
                    px(14.),
                    px((chrome::BAR_HEIGHT - 14.) / 2.),
                )),
                ..Default::default()
            }),
            #[cfg(target_os = "macos")]
            window_min_size: Some(size(px(680.), px(400.))),
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            ..Default::default()
        },
        move |window, cx| open_reader(session, window, cx),
    )
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    mod book;
    mod palette;
    mod scale;

    #[test]
    #[ignore = "informational headless keystroke-to-paint benchmark"]
    fn picker_paint_latency() {
        use std::{fs, time::Instant};
        let mut session = Session::empty_fixture().unwrap();
        let pack = session.root.join("bench.quickref");
        fs::create_dir_all(pack.join("pages")).unwrap();
        fs::write(pack.join("pages/index.html"), "<p>API</p>").unwrap();
        let symbols = (0..25000)
            .map(|i| {
                format!(
                    r#"{{"name":"module{i}::HashMap::get","kind":"Method","target":"index.html"}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        fs::write(pack.join("symbols.json"), format!("[{symbols}]")).unwrap();
        let mut db = quickref_core::Library::open(&session.root).unwrap();
        for (id, version) in [("api", 1), ("api", 2), ("lib", 1), ("lib", 2)] {
            fs::write(pack.join("manifest.json"), format!(r#"{{"format_version":1,"id":"{id}","name":"{id}","version":"{version}","attribution":"Benchmark"}}"#)).unwrap();
            db.import(&pack).unwrap();
        }
        session.refresh().unwrap();
        session.search(false, String::new()).unwrap();
        let mut cx = gpui::HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let window = cx
            .open_window(size(px(1140.), px(724.)), move |w, cx| {
                open_reader(session, w, cx)
            })
            .unwrap();
        cx.run_until_parked();
        let mut first = vec![];
        let mut settled = vec![];
        for key in ["g", "e", "t", "backspace", "backspace", "backspace"]
            .into_iter()
            .cycle()
            .take(30)
        {
            let start = Instant::now();
            cx.update_window(window.into(), |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            })
            .unwrap();
            cx.update_window(window.into(), |_, w, cx| {
                w.draw(cx).clear(cx);
            })
            .unwrap();
            first.push(start.elapsed());
            cx.run_until_parked();
            cx.update_window(window.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            settled.push(start.elapsed());
            window
                .update(&mut cx, |r, _, _| {
                    let p = r.session.picker.as_ref().unwrap();
                    assert!(!p.results.is_empty());
                    if key == "t" {
                        assert_eq!(p.query, "get");
                    }
                })
                .unwrap();
        }
        for (label, mut times) in [("first paint", first), ("settled paint", settled)] {
            times.sort();
            println!("{label} p50 {:?}, p95 {:?}", times[14], times[28]);
        }
    }

    pub(super) fn draw_after_keys(
        cx: &mut gpui::HeadlessAppContext,
        window: gpui::WindowHandle<Reader>,
        keys: &'static str,
    ) {
        for key in keys.split_whitespace() {
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }

    #[test]
    #[ignore = "requires a headless graphics adapter and system fonts"]
    fn capture_frames() {
        let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/gpui");
        std::fs::create_dir_all(&output).unwrap();
        let mut cx = gpui::HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        chrome::capture_preview(&mut cx, &output);
        let session = Session::reference_fixture().unwrap();
        let window = cx
            .open_window(size(px(1140.), px(724.)), move |window, cx| {
                open_reader(session, window, cx)
            })
            .unwrap();
        let mut capture = |name: &str, keys: &'static str| {
            draw_after_keys(&mut cx, window, keys);
            let image = cx.capture_screenshot(window.into()).unwrap();
            image.save(output.join(format!("{name}.png"))).unwrap();
            image
        };
        let reader = capture("reader", "");
        assert_ne!(reader, capture("reader-large", "ctrl-= ctrl-="));
        assert_eq!(reader, capture("reader-reset", "ctrl-0"));
        let picker = capture("picker", "ctrl-k g e t down");
        let anchor = capture("anchor", "enter");
        let back = capture("back", "backspace");
        // Opening the overlay must not move or repaint the lower document.
        assert!(
            reader
                .rows()
                .zip(picker.rows())
                .skip(reader.height() as usize / 2)
                .all(|(a, b)| a.eq(b)),
            "Picker moved or repainted the lower document"
        );
        assert!(reader != picker && reader != anchor && picker != anchor);
        // Forward becomes available on Back; everything under the toolbar must match.
        let body = (reader.height() as f32 * chrome::BAR_HEIGHT / 724.).ceil() as usize;
        assert!(
            reader
                .rows()
                .zip(back.rows())
                .skip(body)
                .all(|(a, b)| a.eq(b)),
            "Back should restore the document and sidebar"
        );
        let installed = capture("library", "ctrl-,");
        assert!(installed != back);
        let settings_search = capture("settings-search", "ctrl-l b e a r");
        assert!(settings_search != installed);
        let closed_search = capture("settings-search-closed", "escape");
        assert!(
            closed_search == installed,
            "Cancel should keep Settings open"
        );
        let restored = capture("returned", "escape");
        assert!(
            restored == back,
            "Closing Library must restore the entire frame"
        );
        assert_ne!(capture("help", "?"), back);
        assert_eq!(capture("help-closed", "escape"), back);
        capture("find", "ctrl-f e n t r y");
        capture("find-closed", "escape");
        capture("mixed-languages", "ctrl-l m o d i f y enter");
        capture("recent", "ctrl-l");
        capture("recent-closed", "escape");
        capture("commands", "ctrl-shift-p");
        capture("appearance", "a p p e a r enter");

        for (name, screen) in [
            ("onboarding", Screen::Welcome),
            ("onboarding-selected", Screen::Welcome),
            ("discover", Screen::Discover),
            ("import", Screen::Import),
            ("docsets", Screen::Reader),
            ("docset-home", Screen::Reader),
        ] {
            window
                .update(&mut cx, |reader, _, cx| {
                    reader.switch(screen);
                    if name == "discover" {
                        reader.preview_catalog();
                    }
                    if name == "docsets" {
                        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("../../fixtures/fidelity.quickref");
                        quickref_core::Library::open(&reader.session.root)
                            .unwrap()
                            .import(&fixture)
                            .unwrap();
                        reader.session.refresh().unwrap();
                        reader.show_docsets();
                        reader.docset_menu = Some(
                            reader
                                .session
                                .sources
                                .iter()
                                .position(|s| s.id == "fidelity")
                                .unwrap(),
                        );
                    }
                    if name == "docset-home" {
                        reader.select_docset(reader.docset_menu.unwrap());
                    }
                    if name == "onboarding-selected" {
                        reader.preview_choices();
                    }
                    cx.notify();
                })
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            cx.capture_screenshot(window.into())
                .unwrap()
                .save(output.join(format!("{name}.png")))
                .unwrap();
        }

        let empty = cx
            .open_window(size(px(1140.), px(724.)), |window, cx| {
                open_reader(Session::empty_fixture().unwrap(), window, cx)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(empty.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        cx.capture_screenshot(empty.into())
            .unwrap()
            .save(output.join("empty.png"))
            .unwrap();

        // Exercise the macOS content inset without drawing fake native controls.
        let session = Session::reference_fixture().unwrap();
        let window = cx
            .open_window(size(px(760.), px(724.)), move |window, cx| {
                let view = open_reader(session, window, cx);
                view.update(cx, |reader, _| reader.unified_titlebar = true);
                view
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let narrow = cx.capture_screenshot(window.into()).unwrap();
        // No code background or paragraph should bleed into the reader's right padding.
        let margin = narrow.width() - 8;
        let paper = narrow.get_pixel(margin, narrow.height() - 8);
        assert!(
            (narrow.height() / 5..narrow.height()).all(|y| narrow.get_pixel(margin, y) == paper)
        );
        narrow.save(output.join("unified.png")).unwrap();
        window
            .update(&mut cx, |reader, _, cx| {
                reader.switch(Screen::Installed);
                cx.notify();
            })
            .unwrap();
        draw_after_keys(&mut cx, window, "");
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(output.join("cli-settings.png"))
            .unwrap();
        window
            .update(&mut cx, |reader, w, cx| reader.toggle_commands(w, cx))
            .unwrap();
        draw_after_keys(&mut cx, window, "c l i");
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(output.join("cli-command.png"))
            .unwrap();

        palette::capture_frames(&mut cx, &output);
        fonts::capture(&mut cx, &output);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        shortcut::capture_summon(&mut cx, &output);
    }

    #[gpui::test]
    async fn article_scroll_tracks_the_outline(cx: &mut TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, c| {
                    open_reader(Session::reference_fixture().unwrap(), w, c)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        let initial = view.read_with(&cx, |r, _| r.sidebar.active.unwrap());
        let position = cx.debug_bounds("article-body").unwrap().center();
        for _ in 0..6 {
            cx.simulate_event(gpui::ScrollEvent {
                position,
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-300.))),
                ..Default::default()
            });
            cx.run_until_parked();
        }
        view.read_with(&cx, |r, _| {
            let page = r.session.current.as_ref().unwrap();
            let top = page.scroll.logical_scroll_top();
            assert!(r.sidebar.active.unwrap() > initial);
            assert_eq!(r.sidebar.active, page.active_row(top.item_ix));
            assert_eq!(r.position, Some((top.item_ix, top.offset_in_item)));
        });
    }

    #[gpui::test]
    async fn large_page(cx: &mut TestAppContext) {
        let mut session = Session::fixtures().unwrap();
        let page = session.current.as_mut().unwrap();
        page.outline.resize(2000, page.hit.clone());
        let text = format!(
            "needle\n{}needle\n{}",
            "more lines\n".repeat(100),
            "after\n".repeat(100)
        );
        page.blocks = vec![quickref::Block {
            tag: "pre".into(),
            html: format!("<pre>{text}</pre>"),
            text,
            has_links: false,
            links: vec![],
            inline_code: vec![],
            language: Some("rust".into()),
        }]
        .into();
        page.scroll.reset(2);
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |w, cx| open_reader(session, w, cx))
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        let pos = cx.debug_bounds("outline-1").unwrap().center();
        assert!(cx.debug_bounds("outline-1000").is_none());
        cx.simulate_event(gpui::ScrollEvent {
            position: pos,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-640.))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("outline-22").is_some());
        cx.simulate_keystrokes("ctrl-f n e e d l e enter");
        cx.run_until_parked();
        view.read_with(&cx, |r, _| {
            assert!(
                r.session
                    .current
                    .as_ref()
                    .unwrap()
                    .scroll
                    .logical_scroll_top()
                    .offset_in_item
                    > px(1000.)
            )
        });
    }

    #[gpui::test]
    async fn click_navigation(cx: &mut TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, c| {
                    let reader = open_reader(Session::fixtures().unwrap(), w, c);
                    reader.update(c, |r, _| r.unified_titlebar = true);
                    reader
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        fn click(cx: &mut VisualTestContext, name: &'static str) {
            cx.run_until_parked();
            let bounds = cx.debug_bounds(name).expect(name);
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.run_until_parked();
        let back = cx.debug_bounds("back").unwrap();
        let search = cx.debug_bounds("search").unwrap();
        assert!(back.left() >= px(84.) && back.right() < search.left());
        assert!((back.center().y - search.center().y).abs() < px(1.));
        assert!(cx.debug_bounds("palette").unwrap().left() > search.right());
        assert_eq!(
            cx.debug_bounds("outline-0").unwrap().size.width,
            cx.debug_bounds("source").unwrap().size.width
        );
        click(&mut cx, "palette");
        view.read_with(&cx, |r, _| assert_eq!(r.command, Some(0)));
        cx.simulate_keystrokes("escape");
        view.read_with(&cx, |r, _| assert!(r.command.is_none()));
        click(&mut cx, "copy-5");
        view.read_with(&cx, |r, cx| {
            assert_eq!(r.copied.as_ref().unwrap().1, 5);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                r.session.current.as_ref().unwrap().blocks[5].text
            );
        });
        cx.simulate_keystrokes("cmd-=");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.font_size, 17);
            assert_eq!(
                std::fs::read_to_string(r.session.root.join("reader-size")).unwrap(),
                "17"
            );
        });
        cx.simulate_keystrokes("cmd--");
        let handle = cx.debug_bounds("resize-outline").unwrap().center();
        let end = gpui::point(px(290.), handle.y);
        cx.simulate_mouse_down(handle, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, Default::default());
        view.read_with(&cx, |r, _| {
            assert_eq!(r.font_size, 16);
            assert_eq!(
                std::fs::read_to_string(r.session.root.join("outline-width")).unwrap(),
                "290"
            );
        });
        click(&mut cx, "reader-help");
        view.read_with(&cx, |r, _| assert_eq!(r.library.screen, Screen::Help));
        cx.simulate_keystrokes("escape");
        click(&mut cx, "source");
        cx.run_until_parked();
        let menu = cx.debug_bounds("installed-menu").unwrap();
        let trigger = cx.debug_bounds("source").unwrap();
        assert!(menu.left() < trigger.right() && menu.top() > trigger.bottom());
        view.read_with(&cx, |r, _| assert!(r.session.picker.is_none()));
        cx.simulate_keystrokes("escape");
        click(&mut cx, "source");
        click(&mut cx, "article-body");
        view.read_with(&cx, |r, _| assert!(r.docset_menu.is_none()));
        click(&mut cx, "source");
        click(&mut cx, "docset-home-1");
        view.read_with(&cx, |r, _| {
            let page = r.session.current.as_ref().unwrap();
            assert_eq!(page.source.name, "Survey Field Guide");
            assert_eq!(page.blocks[0].text, "Symbol index");
            assert!(r.docset_menu.is_none() && r.session.picker.is_none());
        });
        click(&mut cx, "back");
        click(&mut cx, "source");
        cx.simulate_keystrokes("down up enter");
        view.read_with(&cx, |r, _| {
            assert_eq!(
                r.session.current.as_ref().unwrap().blocks[0].text,
                "Symbol index"
            )
        });
        click(&mut cx, "back");
        cx.simulate_keystrokes("ctrl-k");
        cx.simulate_keystrokes("b e a r i n g");
        view.read_with(&cx, |r, _| {
            assert!(r.session.picker.as_ref().unwrap().results.is_empty())
        });
        click(&mut cx, "widen");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotate");
            assert_eq!(r.session.picker.as_ref().unwrap().query, "bearing");
        });
        click(&mut cx, "result-0");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "bearing")
        });
        click(&mut cx, "back");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotate")
        });
        click(&mut cx, "outline-1");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotateAxis")
        });
        click(&mut cx, "library");
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("search"), Some(search));
        assert_eq!(cx.debug_bounds("back"), Some(back));
        click(&mut cx, "search");
        cx.simulate_keystrokes("s u r v e y tab b e a r enter");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.library.screen, Screen::Reader);
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "bearing");
        });
        click(&mut cx, "library");
        click(&mut cx, "back");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.library.screen, Screen::Reader);
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotateAxis");
        });
        view.update(&mut cx, |r, cx| {
            r.session.welcome = true;
            r.switch(Screen::Welcome);
            cx.notify();
        });
        click(&mut cx, "popular-Python");
        click(&mut cx, "popular-Rust");
        view.read_with(&cx, |r, _| assert_eq!(r.selected_count(), 2));
        click(&mut cx, "popular-Rust");
        view.read_with(&cx, |r, _| assert_eq!(r.selected_count(), 1));
        click(&mut cx, "continue-reader");
        view.read_with(&cx, |r, _| {
            assert!(r.session.root.join("onboarded").is_file())
        });
    }

    #[gpui::test]
    async fn startup_versions_and_pending_commit(cx: &mut TestAppContext) {
        let mut session = Session::fixtures().unwrap();
        let mut other = session.current.as_ref().unwrap().source.clone();
        other.version = "older".into();
        session.sources.push(other);
        session.search(false, String::new()).unwrap();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |w, cx| open_reader(session, w, cx))
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let reader = window.root(&mut cx).unwrap();
        cx.simulate_keystrokes("o r b i t tab down enter");
        reader.read_with(&cx, |r, _| {
            assert_eq!(
                r.session
                    .picker
                    .as_ref()
                    .unwrap()
                    .source
                    .as_ref()
                    .unwrap()
                    .version,
                "older"
            )
        });
        cx.simulate_keystrokes("ctrl-l");
        reader.update(&mut cx, |r, cx| {
            r.type_query("rotate".into(), cx).unwrap();
            r.type_query("bearing".into(), cx).unwrap();
            r.commit_search().unwrap();
        });
        cx.run_until_parked();
        reader.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "bearing")
        });
    }

    #[gpui::test]
    async fn keyboard_navigation(cx: &mut TestAppContext) {
        let session = Session::fixtures().unwrap();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |window, cx| {
                    open_reader(session, window, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let reader = window.root(&mut cx).unwrap();
        cx.simulate_keystrokes("ctrl-shift-p n o r d enter");
        reader.read_with(&cx, |r, _| {
            assert_eq!(
                std::fs::read_to_string(r.session.root.join("scheme")).unwrap(),
                "Nord"
            )
        });
        cx.simulate_keystrokes("ctrl-l s u r v e y tab b e a r");
        reader.read_with(&cx, |r, _| {
            let picker = r.session.picker.as_ref().unwrap();
            assert_eq!(picker.source.as_ref().unwrap().name, "Survey Field Guide");
            assert_eq!(picker.query, "bear");
            assert_eq!(picker.results[0].hit.name, "bearing");
        });
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("ctrl-f r o t");
        reader.read_with(&cx, |r, cx| {
            assert_eq!(r.find_input.read(cx).value().as_ref(), "rot")
        });
        cx.simulate_keystrokes("enter");
        reader.read_with(&cx, |r, _| assert_eq!(r.find.as_ref().unwrap().selected, 1));
        cx.simulate_keystrokes("shift-enter");
        reader.read_with(&cx, |r, _| assert_eq!(r.find.as_ref().unwrap().selected, 0));
        cx.simulate_keystrokes("escape");
        reader.read_with(&cx, |r, _| assert!(r.find.is_none()));
        cx.simulate_keystrokes("ctrl-k");
        cx.simulate_input("rotπte");
        cx.simulate_keystrokes("left left backspace a down");
        reader.read_with(&cx, |r, _| {
            let p = r.session.picker.as_ref().unwrap();
            assert!(p.scoped);
            assert_eq!(p.query, "rotate");
            assert_eq!(p.results[p.selected].hit.name, "rotateAxis");
            assert_eq!(p.results[p.selected].ranges, [0..6]);
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotate");
        });
        cx.simulate_keystrokes("escape");
        reader.read_with(&cx, |r, _| {
            assert!(r.session.picker.is_none());
            assert_eq!(r.session.current.as_ref().unwrap().hit.name, "rotate");
        });
        cx.simulate_keystrokes("ctrl-k a x i s ctrl-l");
        reader.read_with(&cx, |r, _| {
            let p = r.session.picker.as_ref().unwrap();
            assert!(!p.scoped);
            assert_eq!(p.query, "axis");
        });
        cx.simulate_keystrokes("ctrl-k enter");
        reader.read_with(&cx, |r, _| {
            assert!(r.session.picker.is_none());
            assert_eq!(
                r.session.current.as_ref().unwrap().blocks
                    [r.session.current.as_ref().unwrap().target]
                    .text,
                "rotateAxis"
            );
        });
        cx.simulate_keystrokes("backspace ctrl-l b e a r i n g");
        reader.read_with(&cx, |r, _| {
            assert_eq!(
                r.session.current.as_ref().unwrap().blocks
                    [r.session.current.as_ref().unwrap().target]
                    .text,
                "rotate"
            );
            assert!(!r.session.picker.as_ref().unwrap().scoped);
        });
        cx.simulate_keystrokes("enter");
        reader.read_with(&cx, |r, _| {
            assert!(r.error.is_none());
            assert_eq!(
                r.session.current.as_ref().unwrap().blocks
                    [r.session.current.as_ref().unwrap().target]
                    .text,
                "bearing"
            );
        });
    }
}
