use super::{Reader, Session, theme::*};
use gpui::{prelude::*, *};
use gpui_base::input::{Input, InputEvent, InputState};
use quickref_core::{Library, Source};
use std::path::PathBuf;

mod discover;
use discover::Discovery;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Reader,
    Installed,
    Welcome,
    Discover,
    Import,
}

pub struct Collection {
    pub screen: Screen,
    pub reset_focus: bool,
    filter: Entity<InputState>,
    discovery: Discovery,
    status: String,
    busy: bool,
}

impl Collection {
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
            filter,
            reset_focus: false,
            status: String::new(),
            busy: false,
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
        self.error = None;
    }

    pub(super) fn collection_content(&self, cx: &mut Context<Self>) -> Div {
        let screen = self.library.screen;
        if screen == Screen::Welcome {
            return self.welcome(cx);
        }
        let sidebar = div()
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
                    .child("Library"),
            )
            .children(
                [
                    ("installed", "Installed", Screen::Installed),
                    ("discover", "Discover", Screen::Discover),
                    ("import", "Import…", Screen::Import),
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
            .child(
                div()
                    .text_sm()
                    .child(format!("{} installed versions", self.session.sources.len())),
            )
            .child(div().flex_1())
            .child(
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
        if screen == Screen::Discover {
            return div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(sidebar)
                .child(self.discover(cx));
        }
        let body = div().flex().flex_col().flex_1().min_w_0().p_8().gap_3()
            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child(if screen==Screen::Import {"Import documentation"} else {"Installed"}))
            .when(screen==Screen::Installed,|d| {
                let query = self.library.filter.read(cx).value().trim().to_lowercase();
                let rows = self.session.sources.iter().filter(|s| format!("{} {} {}",s.name,s.id,s.version).to_lowercase().contains(&query)).collect::<Vec<_>>();
                d.child(div().text_sm().text_color(rgb(MUTED)).child("Search a specific version or manage your offline copies."))
                    .child(div().mt_2().bg(rgb(SIDEBAR)).border_1().border_color(rgb(RULE)).rounded_md().p_2().child(Input::new(&self.library.filter)))
                    .child(div().mt_4().flex().gap_3().items_center().child(label("DOCSET").flex_1()).child(label("VERSION").w(px(84.))).child(label("SOURCE ID").w(px(106.))).child(div().w(px(82.))))
                    .child(div().id("installed-rows").flex_1().min_h_0().overflow_y_scroll().when(rows.is_empty(),|d|d.child(label("No installed documentation matches.").mt_4())).children(rows.into_iter().enumerate().map(|(i,s)|self.installed_row(i,s,cx))))
                    .child(div().flex().justify_end().child(button("add-docs","+ Add documentation").on_click(cx.listener(|this,_,_,cx| {this.switch(Screen::Discover);cx.notify();}))))
            })
            .when(screen==Screen::Import,|d|d.child(div().text_sm().text_color(rgb(MUTED)).child("Choose a local Dash .docset, QuickRef pack or supported archive. Imported copies remain available offline."))
                .child(div().mt_4().flex().gap_3().child(button("choose-folder","Choose folder…").on_click(cx.listener(|this,_,_,cx|this.choose_path(true,cx)))).child(button("choose-file","Choose file…").on_click(cx.listener(|this,_,_,cx|this.choose_path(false,cx))))))
            .when(!self.library.status.is_empty(),|d|d.child(div().text_sm().text_color(rgb(CYAN)).child(self.library.status.clone())));
        div().flex().flex_1().min_h_0().child(sidebar).child(body)
    }

    fn installed_row(&self, i: usize, s: &Source, cx: &mut Context<Self>) -> Div {
        let source = s.clone();
        let id = s.id.clone();
        let bundled = matches!(
            (s.id.as_str(), s.version.as_str()),
            ("orbit", "1.2.0") | ("survey", "2.4")
        );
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
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(s.name.clone()),
                            )
                            .when(bundled, |d| d.child(label("Bundled sample"))),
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
                button(("search-install", i), "Search")
                    .debug_selector(|| format!("search-install-{i}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch(Screen::Reader);
                        this.error = this
                            .session
                            .search_in(Some(source.clone()), String::new())
                            .err()
                            .map(|e| e.to_string());
                        cx.notify();
                    })),
            )
    }

    fn choose_path(&mut self, directories: bool, cx: &mut Context<Self>) {
        if self.library.busy {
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
        if self.library.busy {
            return;
        }
        self.library.busy = true;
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
                this.library.busy = false;
                this.library.status.clear();
                match result {
                    Ok(source) => {
                        this.switch(Screen::Installed);
                        this.error = this.session.refresh().err().map(|e| e.to_string());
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
