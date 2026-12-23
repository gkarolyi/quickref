use super::theme::rgb;
use super::{Reader, Session, commands::Palette, theme::*};
use gpui::{prelude::*, *};
use gpui_base::input::{Input, InputEvent, InputState};
use quickref_core::{Library, Source};
use std::path::PathBuf;

mod discover;
mod website;

use discover::Discovery;
pub(super) use discover::{Request, installed_sources};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Reader,
    Installed,
    Welcome,
    Discover,
    Import,
    Appearance,
    Help,
}

pub struct Collection {
    pub screen: Screen,
    pub reset_focus: bool,
    pending_removal: Option<Source>,
    filter: Entity<InputState>,
    pub(super) discovery: Discovery,
    website: website::Website,
    pub(super) palette: Palette,
    pub(super) status: String,
    pub(super) local_busy: bool,
}

impl Collection {
    // Local file operations and removals remain exclusive. Website and
    // DevDocs jobs have independent progress and may run alongside each other.
    fn busy(&self) -> bool {
        self.local_busy || self.website.running() || self.discovery.running()
    }

    pub fn new(session: &Session, window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter installed documentation"));
        cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            screen: if session.welcome {
                Screen::Welcome
            } else {
                Screen::Reader
            },
            discovery: Discovery::new(window, cx),
            website: website::Website::new(window, cx),
            palette: Palette::default(),
            filter,
            reset_focus: false,
            pending_removal: None,
            status: String::new(),
            local_busy: false,
        }
    }
}

fn label(text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(rgb(MUTED)).child(text.into())
}

fn badge(name: &str) -> Div {
    div()
        .flex_none()
        .size(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(rgb(RULE))
        .bg(rgb(BG))
        .font_family(MONO)
        .text_color(rgb(CYAN))
        .child(name.chars().take(2).collect::<String>())
}

fn button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(RULE))
        .bg(rgb(PANEL))
        .text_sm()
        .hover(|d| d.bg(rgb(ACTIVE)))
        .child(text.into())
}

impl Reader {
    pub(super) fn empty_reader(&self, cx: &mut Context<Self>) -> Div {
        let empty = self.session.sources.is_empty();
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .id("empty-reader")
                    .debug_selector(|| "empty-reader".into())
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if empty {
                                "No documentation installed"
                            } else {
                                "Open documentation"
                            }),
                    )
                    .child(label(if empty {
                        "Download a docset or import local files to read offline."
                    } else {
                        "Use the toolbar to search your offline library."
                    }))
                    .when(empty, |d| {
                        d.child(
                            div().flex().gap_2().children(
                                [
                                    ("empty-discover", "Discover docsets", Screen::Discover),
                                    ("empty-import", "Import URL or files…", Screen::Import),
                                ]
                                .into_iter()
                                .map(|(id, title, screen)| {
                                    button(id, title).on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.switch(screen);
                                            cx.notify();
                                        },
                                    ))
                                }),
                            ),
                        )
                    }),
            )
    }

    pub(super) fn switch(&mut self, screen: Screen) {
        self.session.cancel();
        if screen == Screen::Reader && self.session.welcome {
            if let Err(e) = self.session.finish_welcome() {
                self.error = Some(e.to_string());
                return;
            }
        }
        self.library.screen = screen;
        self.library.reset_focus = true;
        self.library.pending_removal = None;
        self.error = None;
    }

    pub(super) fn collection_content(&self, cx: &mut Context<Self>) -> Div {
        let screen = self.library.screen;
        if screen == Screen::Welcome {
            return self.welcome(cx);
        }
        let sidebar = div()
            .id("settings-sidebar")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(238.))
            .p_4()
            .gap_2()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .mt_3()
                    .mb_3()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_2xl()
                    .child("Settings"),
            )
            .children(
                [
                    ("installed", "Installed", Screen::Installed),
                    ("discover", "Discover", Screen::Discover),
                    ("import", "Import…", Screen::Import),
                    ("appearance", "Appearance", Screen::Appearance),
                    ("help", "Help", Screen::Help),
                ]
                .into_iter()
                .map(|(id, title, tab)| {
                    div()
                        .id(id)
                        .debug_selector(|| id.into())
                        .cursor_pointer()
                        .rounded_md()
                        .p_2()
                        .text_sm()
                        .when(screen == tab, |d| d.bg(rgb(ACTIVE)).text_color(rgb(BLUE)))
                        .when(screen != tab, |d| d.hover(|d| d.bg(rgb(PANEL))))
                        .child(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.switch(tab);
                            cx.notify();
                        }))
                }),
            )
            .child(
                div()
                    .mt_6()
                    .pt_4()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(label("OFFLINE LIBRARY")),
            )
            .child(div().text_sm().child(match self.session.sources.len() {
                1 => "1 installed version".to_owned(),
                count => format!("{count} installed versions"),
            }))
            .child(div().flex_1());
        #[cfg(any(target_os = "macos", all(test, feature = "ui-tests")))]
        let sidebar = sidebar.when(self.unified_titlebar, |d| {
            d.child(
                button("install-cli", super::macos::cli::TITLE)
                    .text_xs()
                    .text_center()
                    .mb_2()
                    .on_click(cx.listener(|_, _, window, cx| super::macos::cli::run(window, cx))),
            )
        });
        let sidebar = sidebar.child(
            div()
                .id("return")
                .cursor_pointer()
                .text_sm()
                .text_color(rgb(BLUE))
                .child("←  Back to reader")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.switch(Screen::Reader);
                    cx.notify();
                })),
        );
        if screen == Screen::Help {
            let modifier = if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Ctrl"
            };
            let shortcuts = [
                ("Search all installed docsets", SEARCH_KEY),
                ("Search the current docset version", SYMBOL_KEY),
                ("Accept a scope or choose a version", "Tab"),
                ("Select a result or command", "↑ / ↓"),
                ("Open selection", "Enter"),
                ("Find on page", "Mod F"),
                ("Next / previous match", "Enter / Shift Enter"),
                ("Toggle outline", "Mod B"),
                ("Back", "Mod [  /  Backspace"),
                ("Forward", "Mod ]"),
                ("Commands and docsets", "Mod Shift P"),
                #[cfg(target_os = "linux")]
                ("Summon QuickRef (X11)", "Ctrl Alt Space"),
                #[cfg(target_os = "macos")]
                ("Summon QuickRef", "Control Option Space"),
                ("Settings", "Mod ,"),
                ("Reader size: larger / smaller / reset", "Mod + / − / 0"),
                ("Help", "?"),
                ("Dismiss or return to reader", "Esc"),
            ];
            return div().flex().flex_1().min_h_0().child(sidebar).child(
                div()
                    .id("shortcuts")
                    .overflow_y_scroll()
                    .p_8()
                    .flex_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .mb_3()
                            .child("Keyboard shortcuts"),
                    )
                    .children(shortcuts.into_iter().map(|(action, key)| {
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .py_2()
                            .text_sm()
                            .child(action)
                            .child(
                                div()
                                    .bg(rgb(PANEL))
                                    .rounded_sm()
                                    .px_2()
                                    .text_color(rgb(CYAN))
                                    .child(key.replace("Mod", modifier)),
                            )
                    })),
            );
        }
        if screen == Screen::Appearance {
            return div().flex().flex_1().child(sidebar).child(
                div()
                    .p_8()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Appearance"),
                    )
                    .child(label("Colour scheme"))
                    .children(SCHEMES.iter().enumerate().map(|(i, name)| {
                        button(("scheme", i), *name)
                            .flex()
                            .items_center()
                            .justify_between()
                            .p_4()
                            .border_1()
                            .border_color(rgb(if i == scheme() { BLUE } else { RULE }))
                            .child(div().flex().gap_2().children(
                                preview(i).map(|color| div().size_4().rounded_full().bg(color)),
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_scheme(i, cx)))
                    }))
                    .child(label(if cfg!(target_os = "macos") {
                        "⌘⇧P   Command palette"
                    } else {
                        "Ctrl+Shift+P   Command palette"
                    })),
            );
        }
        if screen == Screen::Discover {
            return div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(sidebar)
                .child(self.discover(cx));
        }
        let body =
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .p_8()
                .gap_3()
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child(
                    if screen == Screen::Import {
                        "Import documentation"
                    } else {
                        "Installed"
                    },
                ))
                .when(screen == Screen::Installed, |d| {
                    let query = self.library.filter.read(cx).value().trim().to_lowercase();
                    let rows = self
                        .session
                        .sources
                        .iter()
                        .filter(|s| {
                            format!("{} {} {}", s.name, s.id, s.version)
                                .to_lowercase()
                                .contains(&query)
                        })
                        .collect::<Vec<_>>();
                    d.child(div().text_sm().text_color(rgb(MUTED)).child(
                        "Manage offline copies here. Use the toolbar to search documentation.",
                    ))
                    .child(
                        div()
                            .mt_2()
                            .bg(rgb(SIDEBAR))
                            .border_1()
                            .border_color(rgb(RULE))
                            .rounded_md()
                            .p_2()
                            .child(Input::new(&self.library.filter)),
                    )
                    .child(
                        div()
                            .mt_4()
                            .flex()
                            .gap_3()
                            .items_center()
                            .child(label("DOCSET").flex_1())
                            .child(label("VERSION").w(px(84.)))
                            .child(label("SOURCE ID").w(px(106.)))
                            .child(div().w(px(32.))),
                    )
                    .child(
                        div()
                            .id("installed-rows")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .when(rows.is_empty(), |d| {
                                d.child(
                                    label(if self.session.sources.is_empty() {
                                        "No documentation installed."
                                    } else {
                                        "No installed documentation matches."
                                    })
                                    .mt_4(),
                                )
                            })
                            .children(
                                rows.into_iter()
                                    .enumerate()
                                    .map(|(i, s)| self.installed_row(i, s, cx)),
                            ),
                    )
                    .when_some(self.library.pending_removal.clone(), |d, source| {
                        d.child(self.removal_prompt(source, cx))
                    })
                    .child(div().flex().justify_end().child(
                        button("add-docs", "+ Add documentation").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.switch(Screen::Discover);
                                cx.notify();
                            },
                        )),
                    ))
                })
                .when(screen == Screen::Import, |d| d.child(self.import_panel(cx)))
                .when(!self.library.status.is_empty(), |d| {
                    d.child(
                        div()
                            .text_sm()
                            .text_color(rgb(CYAN))
                            .child(self.library.status.clone()),
                    )
                });
        div().flex().flex_1().min_h_0().child(sidebar).child(body)
    }

    fn import_panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("import-panel")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(self.website_panel(cx))
            .child(
                div()
                    .mt_6()
                    .pt_4()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Local files"),
            )
            .child(label("Import a Dash .docset, QuickRef pack or supported archive.").mt_2())
            .child(
                div()
                    .mt_3()
                    .flex()
                    .gap_3()
                    .when(self.library.busy(), |d| d.opacity(0.5))
                    .child(
                        button("choose-folder", "Choose folder…")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_path(true, cx))),
                    )
                    .child(
                        button("choose-file", "Choose file…")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_path(false, cx))),
                    ),
            )
    }

    fn installed_row(&self, i: usize, s: &Source, cx: &mut Context<Self>) -> Div {
        let removal = s.clone();
        let id = s.id.clone();
        div()
            .flex()
            .items_center()
            .gap_3()
            .py_3()
            .border_t_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(badge(&s.name))
                    .child(
                        div().min_w_0().child(
                            div()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(s.name.clone()),
                        ),
                    ),
            )
            .child(
                div()
                    .w(px(84.))
                    .truncate()
                    .text_sm()
                    .child(s.version.clone()),
            )
            .child(
                div()
                    .id(("copy-id", i))
                    .cursor_pointer()
                    .w(px(106.))
                    .truncate()
                    .font_family(MONO)
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .hover(|d| d.text_color(rgb(BLUE)))
                    .child(s.id.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                        this.library.status = format!("Copied source ID: {id}");
                        cx.notify();
                    })),
            )
            .child(
                div().w(px(32.)).child(
                    div()
                        .id(("remove", i))
                        .debug_selector(|| format!("remove-{i}"))
                        .rounded_md()
                        .p_1()
                        .text_color(rgb(MUTED))
                        .child("×")
                        .when(!self.library.busy(), |d| {
                            d.cursor_pointer()
                                .hover(|d| d.bg(rgb(PANEL)).text_color(rgb(ERROR)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.library.pending_removal = Some(removal.clone());
                                    cx.notify();
                                }))
                        }),
                ),
            )
    }

    fn removal_prompt(&self, source: Source, cx: &mut Context<Self>) -> Div {
        div()
            .rounded_md()
            .p_3()
            .bg(rgb(PANEL))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .child(format!("Remove {} {}?", source.name, source.version))
                    .child(label(format!(
                        "Only the offline copy of {} will be removed.",
                        source.id
                    ))),
            )
            .child(
                button("cancel-remove", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.library.pending_removal = None;
                    cx.notify();
                })),
            )
            .child(
                button("confirm-remove", "Remove")
                    .debug_selector(|| "confirm-remove".into())
                    .text_color(rgb(ERROR))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.library.busy() {
                            return;
                        }
                        this.library.pending_removal = None;
                        this.library.local_busy = true;
                        this.library.status = "Removing offline copy…".into();
                        let root = this.session.root.clone();
                        let source = source.clone();
                        let task = cx.background_spawn(async move {
                            Library::open(&root)
                                .and_then(|mut db| db.remove_version(&source.id, &source.version))
                        });
                        cx.spawn(async move |this, cx| {
                            let result = task.await;
                            let _ = this.update(cx, |this, cx| {
                                this.library.local_busy = false;
                                this.library.status.clear();
                                this.error = this
                                    .session
                                    .refresh()
                                    .err()
                                    .map(|e| e.to_string())
                                    .or_else(|| result.err().map(|e| e.to_string()));
                                cx.notify();
                            });
                        })
                        .detach();
                        cx.notify();
                    })),
            )
    }

    fn choose_path(&mut self, directories: bool, cx: &mut Context<Self>) {
        if self.library.busy() {
            return;
        }
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let paths = dialog.await;
            let _ = this.update(cx, |this, cx| match paths {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.import(path, cx)
                    }
                }
                Ok(Ok(None)) => (),
                _ => {
                    this.error = Some("Could not open the file chooser.".into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn import(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.library.busy() {
            return;
        }
        self.library.local_busy = true;
        self.library.status = "Importing documentation…".into();
        self.error = None;
        cx.notify();
        let root = self.session.root.clone();
        let task =
            cx.background_spawn(
                async move { Library::open(&root).and_then(|mut db| db.import(&path)) },
            );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.library.local_busy = false;
                this.library.status.clear();
                match result {
                    Ok(source) => {
                        if this.library.screen == Screen::Import {
                            this.switch(Screen::Installed);
                        }
                        this.error = this.session.refresh().err().map(|e| e.to_string());
                        if this.session.welcome
                            && let Err(e) = this.session.finish_welcome()
                        {
                            this.error = Some(e.to_string());
                        }
                        this.library.status =
                            format!("Installed {} {}", source.name, source.version);
                    }
                    Err(e) => {
                        this.error = Some(format!(
                            "Import failed. Check that the file or folder is a valid docset. {e}"
                        ))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::{Screen, Session};
    use gpui::{TestAppContext, VisualTestContext};
    use std::fs;

    #[gpui::test]
    async fn palette_waits_for_catalog_and_respects_changed_selection(cx: &mut TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, cx| {
                    crate::open_reader(Session::fixtures().unwrap(), w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        view.update(&mut cx, |reader, cx| {
            reader.preview_catalog();
            reader.library.discovery.loading = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-shift-p down down enter p y t h o n enter");
        assert!(cx.debug_bounds("command-0").is_none());
        view.update(&mut cx, |reader, cx| {
            assert!(!reader.library.busy());
            let catalog = &mut reader.library.discovery;
            let mut older = catalog.entries.last().unwrap().clone();
            older.id = "python~3.12".into();
            older.version = "3.12".into();
            catalog.entries.push(older);
            catalog.loading = false;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("enter down");
        view.update(&mut cx, |reader, cx| {
            assert!(reader.library.busy());
            let source = reader.session.sources[0].clone();
            reader.finish_preview_install(Ok(source), cx);
            assert_eq!(reader.command, Some(1));
            assert_eq!(reader.session.current.as_ref().unwrap().hit.name, "rotate");
        });
        cx.simulate_keystrokes("enter escape");
        view.update(&mut cx, |reader, cx| {
            reader.show_docsets();
            assert!(reader.docset_menu.is_some());
            let source = reader.session.sources[0].clone();
            reader.finish_preview_install(Ok(source), cx);
            assert!(reader.docset_menu.is_none());
        });
    }

    #[gpui::test]
    async fn install_and_remove_local_copy(cx: &mut TestAppContext) {
        let pack = tempfile::tempdir().unwrap();
        let root = pack.path();
        fs::create_dir(root.join("pages")).unwrap();
        fs::write(root.join("manifest.json"),r#"{"format_version":1,"id":"atlas","name":"Atlas","version":"2","attribution":"Local example"}"#).unwrap();
        fs::write(
            root.join("symbols.json"),
            r#"[{"name":"Atlas","kind":"Class","target":"index.html"},{"name":"Writer","kind":"Interface","target":"io.html#Writer"}]"#,
        )
        .unwrap();
        fs::write(
            root.join("pages/index.html"),
            concat!(
                "<h1>Atlas</h1><pre>func Write(w io.Writer)</pre>",
                "<p><a href='#legacy%20anchor'>Jump inside Atlas</a></p>",
                "<p><a href='io#Writer'>Read Writer offline</a></p>",
                "<p><a href='https://example.org/a b?x=1&amp;y=2#part'>Open website</a></p>",
                "<p><a href='file:///private/example'>Disallowed</a></p>",
                "<a name='legacy anchor'></a><h2>Legacy anchor</h2>",
            ),
        )
        .unwrap();
        fs::write(
            root.join("pages/io.html"),
            "<h1 id='Writer'>Writer</h1><p><a href='notes.html'>Open unindexed notes</a></p>",
        )
        .unwrap();
        fs::write(root.join("pages/notes.html"), "<h1>Unindexed notes</h1>").unwrap();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, cx| {
                    crate::open_reader(Session::empty_fixture().unwrap(), w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        assert!(cx.debug_bounds("empty-reader").is_some());
        view.update(&mut cx, |this, cx| {
            this.switch(Screen::Import);
            this.import(root.into(), cx);
        });
        cx.run_until_parked();
        view.read_with(&cx, |this, _| {
            assert_eq!(this.session.sources.len(), 1, "{:?}", this.error)
        });
        view.update(&mut cx, |this, cx| {
            this.switch(Screen::Reader);
            this.session.search(false, "Atlas".into()).unwrap();
            this.session.commit().unwrap();
            cx.notify();
        });
        cx.run_until_parked();
        let b = cx.debug_bounds("linked-1").unwrap();
        cx.simulate_click(
            gpui::point(b.left() + gpui::px(155.), b.bottom() - gpui::px(22.)),
            Default::default(),
        );
        cx.run_until_parked();
        view.update(&mut cx, |this, cx| {
            assert_eq!(this.session.current.as_ref().unwrap().hit.name, "Writer");
            this.session.back();
            assert_eq!(this.session.current.as_ref().unwrap().hit.name, "Atlas");
            cx.notify();
        });
        let click_link = |cx: &mut VisualTestContext, selector| {
            cx.run_until_parked();
            let b = cx.debug_bounds(selector).expect(selector);
            cx.simulate_click(
                gpui::point(b.left() + gpui::px(10.), b.center().y),
                Default::default(),
            );
            cx.run_until_parked();
        };
        assert!(cx.debug_bounds("html-links-5").is_none());
        click_link(&mut cx, "html-links-2");
        view.read_with(&cx, |this, _| {
            let page = this.session.current.as_ref().unwrap();
            assert_eq!(page.blocks[page.target].text, "Legacy anchor");
            assert!(!page.indexed);
        });
        assert_eq!(cx.opened_url(), None);
        cx.simulate_keystrokes("ctrl-[");
        click_link(&mut cx, "html-links-3");
        view.read_with(&cx, |this, _| {
            let page = this.session.current.as_ref().unwrap();
            assert_eq!(page.blocks[page.target].text, "Writer");
            assert!(page.indexed);
        });
        assert_eq!(cx.opened_url(), None);
        click_link(&mut cx, "html-links-1");
        view.read_with(&cx, |this, _| {
            let page = this.session.current.as_ref().unwrap();
            assert_eq!(page.blocks[page.target].text, "Unindexed notes");
            assert!(!page.indexed);
        });
        for _ in 0..2 {
            let center = cx.debug_bounds("back").unwrap().center();
            cx.simulate_click(center, Default::default());
            cx.run_until_parked();
        }
        click_link(&mut cx, "html-links-4");
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://example.org/a%20b?x=1&y=2#part")
        );
        view.update(&mut cx, |this, cx| {
            assert_eq!(this.session.current.as_ref().unwrap().hit.name, "Atlas");
            assert!(
                this.session.can_go_forward(),
                "external links must not change reader history"
            );
            this.switch(Screen::Installed);
            cx.notify();
        });
        cx.run_until_parked();
        for selector in ["remove-0", "confirm-remove"] {
            let pos = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(pos, Default::default());
            cx.run_until_parked();
        }
        view.read_with(&cx, |this, _| {
            assert!(this.session.sources.is_empty(), "{:?}", this.error);
            assert!(this.session.current.is_none());
            assert!(!this.session.can_go_forward());
        });
        assert!(root.join("pages/index.html").exists());
    }
}
