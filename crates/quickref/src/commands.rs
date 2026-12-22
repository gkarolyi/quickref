use super::{
    Reader, Screen,
    collection::{Request, installed_sources},
    theme::{rgb, *},
};
use gpui::{prelude::*, *};
use gpui_base::input::{self, Input, InputEvent, InputState};
use quickref_core::{DASH, Docset, Source};

#[derive(Default)]
pub(super) struct Palette {
    scroll: UniformListScrollHandle,
    docsets_only: bool,
    pub(super) open_after_install: bool,
    pub(super) error: Option<String>,
}

#[derive(Clone)]
enum Command {
    Screen(Screen),
    Scheme(usize),
    Outline,
    Open(Source),
    SearchCatalogs,
    RefreshCatalogs,
    Install(Request),
}

struct Row {
    title: String,
    detail: String,
    command: Command,
}

impl Row {
    fn element(
        &self,
        i: usize,
        selected: usize,
        busy: bool,
        cx: &mut Context<Reader>,
    ) -> Stateful<Div> {
        let disabled = busy && matches!(self.command, Command::Install(_));
        div()
            .id(("command", i))
            .debug_selector(|| format!("command-{i}"))
            .rounded_sm()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(30.))
            .border_l_2()
            .border_color(rgb(if i == selected { BLUE } else { PANEL }))
            .text_size(px(13.))
            .when(i == selected, |d| d.bg(rgb(ACTIVE)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(relative(0.45))
                    .truncate()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(self.detail.clone()),
            )
            .when(disabled, |d| d.opacity(0.5))
            .when(!disabled, |d| {
                let command = self.command.clone();
                d.cursor_pointer()
                    .hover(|d| d.bg(rgb(RULE)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_command(i, cx);
                        this.run_command(command.clone(), cx);
                    }))
            })
    }
}

enum Catalog<'a> {
    Cold,
    Loading,
    Ready(&'a [Docset]),
    Failed(&'a [Docset]),
}

fn commands(query: &str, sources: &[Source], catalog: Catalog, docsets_only: bool) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    let matches = |text: &str| {
        let text = text.to_lowercase();
        q.split_whitespace().all(|word| text.contains(word))
    };
    let mut rows: Vec<_> = [
        ("Manage installed docsets", Screen::Installed),
        ("Discover and install documentation", Screen::Discover),
        ("Import local documentation", Screen::Import),
        ("Settings: Appearance", Screen::Appearance),
        ("Help: Keyboard shortcuts", Screen::Help),
        ("Open reader", Screen::Reader),
        ("Choose popular docsets", Screen::Welcome),
    ]
    .into_iter()
    .map(|(name, s)| (name.to_string(), Command::Screen(s)))
    .chain([("Toggle reader outline".into(), Command::Outline)])
    .chain(
        SCHEMES
            .iter()
            .enumerate()
            .map(|(i, name)| (format!("Colour scheme: {name}"), Command::Scheme(i))),
    )
    .filter(|(name, _)| !docsets_only && matches(name))
    .map(|(title, command)| Row {
        title,
        detail: String::new(),
        command,
    })
    .collect();
    let browse = !docsets_only && q.is_empty();
    if browse {
        rows.insert(
            2,
            Row {
                title: "Search docset catalogs".into(),
                detail: "DevDocs · Dash / Zeal".into(),
                command: Command::SearchCatalogs,
            },
        );
    }
    for source in sources {
        if matches(&format!(
            "Open {} {} {}",
            source.name, source.id, source.version
        )) {
            rows.push(Row {
                title: format!("Open {}", source.name),
                detail: format!("{} · {}", source.id, source.version),
                command: Command::Open(source.clone()),
            });
        }
    }
    if browse {
        return rows;
    }
    // Wait for both providers before enabling installs so a late response can't
    // change the highlighted download under the user's Enter key.
    let entries = match catalog {
        Catalog::Cold => {
            rows.push(Row {
                title: format!("Search catalogs for “{}”", query.trim()),
                detail: "DevDocs · Dash / Zeal".into(),
                command: Command::SearchCatalogs,
            });
            return rows;
        }
        Catalog::Loading => return rows,
        Catalog::Ready(entries) | Catalog::Failed(entries) => entries,
    };
    for doc in entries {
        let provider = if doc.provider == DASH {
            "Dash / Zeal"
        } else {
            "DevDocs"
        };
        if !matches(&format!(
            "Install {} {} {} {provider}",
            doc.name, doc.id, doc.version
        )) {
            continue;
        }
        if installed_sources(sources, &doc.provider, &doc.id, &doc.name)
            .any(|source| source.version == doc.version)
        {
            continue;
        }
        rows.push(Row {
            title: format!("Install {}", doc.name),
            detail: format!(
                "{provider} · {}",
                if doc.version.is_empty() {
                    "latest"
                } else {
                    &doc.version
                }
            ),
            command: Command::Install(Request::catalog(doc)),
        });
    }
    if matches!(catalog, Catalog::Failed(_)) || q == "refresh" {
        rows.push(Row {
            title: "Refresh docset catalogs".into(),
            detail: "DevDocs · Dash / Zeal".into(),
            command: Command::RefreshCatalogs,
        });
    }
    rows
}

impl Reader {
    pub fn set_scheme(&mut self, index: usize, cx: &mut Context<Self>) {
        apply(index, cx);
        self.error = std::fs::write(self.session.root.join("scheme"), SCHEMES[index])
            .err()
            .map(|e| e.to_string());
        cx.notify();
    }
    pub fn command_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search commands and docsets…"));
        cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.command.is_some() {
                this.library.palette.error = None;
                this.library.palette.open_after_install = false;
                this.select_command(0, cx);
            }
        })
        .detach();
        input
    }
    pub fn toggle_commands(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.library.palette = Palette::default();
        if self.command.take().is_some() {
            self.library.reset_focus = true;
        } else {
            self.session.cancel();
            self.editing = false;
            self.stop_find();
            self.library.reset_focus = false;
            self.command = Some(0);
            self.command_input.update(cx, |s, cx| {
                s.set_value("", w, cx);
                s.focus(w, cx);
            });
        }
        cx.notify();
    }
    fn select_command(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.command != Some(index) {
            self.library.palette.open_after_install = false;
        }
        self.command = Some(index);
        self.library
            .palette
            .scroll
            .scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn open_from_palette(&mut self, source: &Source) {
        if let Err(e) = self.session.open_home(source) {
            self.library.palette.error = Some(e.to_string());
            return;
        }
        self.last_row.set(None);
        self.command = None;
        self.switch(Screen::Reader);
    }

    fn run_command(&mut self, cmd: Command, cx: &mut Context<Self>) {
        match cmd {
            Command::SearchCatalogs | Command::RefreshCatalogs => {
                if self.command_input.read(cx).value().trim().is_empty() {
                    self.library.palette.docsets_only = true;
                }
                self.select_command(0, cx);
                self.load_catalogs(matches!(cmd, Command::RefreshCatalogs), cx);
            }
            Command::Install(request) => {
                if !self.library.busy {
                    self.library.palette.error = None;
                    self.library.palette.open_after_install = true;
                    self.install(vec![request], cx);
                }
            }
            Command::Open(source) => self.open_from_palette(&source),
            Command::Screen(s) => {
                self.command = None;
                self.switch(s);
            }
            Command::Scheme(i) => {
                self.command = None;
                self.library.reset_focus = true;
                self.set_scheme(i, cx);
            }
            Command::Outline => {
                self.command = None;
                self.switch(Screen::Reader);
                self.show_outline = !self.show_outline;
            }
        }
        cx.notify();
    }
    pub fn palette(&self, selected: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.command_input.read(cx).value();
        let state = &self.library.discovery;
        let loading = !state.loading.is_empty();
        let catalog = if loading {
            Catalog::Loading
        } else if !state.errors.is_empty() {
            Catalog::Failed(&state.entries)
        } else if state.started || self.session.offline_fixture() {
            Catalog::Ready(&state.entries)
        } else {
            Catalog::Cold
        };
        let docsets_only = self.library.palette.docsets_only;
        let rows = commands(&query, &self.session.sources, catalog, docsets_only);
        let count = rows.len();
        let selected = selected.min(count.saturating_sub(1));
        let active = rows.get(selected).map(|row| row.command.clone());
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x08091555))
            .flex()
            .justify_center()
            .pt(px(super::chrome::BAR_HEIGHT + 8.))
            .items_start()
            .child(
                div()
                    .id("commands")
                    .w_full()
                    .max_w(px(490.))
                    .max_h(relative(0.95))
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .shadow_lg()
                    .p_1()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(RULE))
                    .capture_action(cx.listener(|this, _: &input::Escape, w, cx| {
                        cx.stop_propagation();
                        this.toggle_commands(w, cx);
                    }))
                    .capture_action(cx.listener(move |this, _: &input::MoveDown, _, cx| {
                        cx.stop_propagation();
                        this.select_command((selected + 1) % count.max(1), cx);
                    }))
                    .capture_action(cx.listener(move |this, _: &input::MoveUp, _, cx| {
                        cx.stop_propagation();
                        this.select_command(
                            selected.checked_sub(1).unwrap_or(count.saturating_sub(1)),
                            cx,
                        );
                    }))
                    .capture_action(cx.listener(move |this, _: &input::Enter, _, cx| {
                        cx.stop_propagation();
                        if let Some(cmd) = active.clone() {
                            this.run_command(cmd, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .px_2()
                            .h(px(36.))
                            .flex_none()
                            .mb_1()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(Input::new(&self.command_input)),
                    )
                    .when(docsets_only, |d| {
                        d.child(
                            div()
                                .px_2()
                                .py_1()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child("Docset catalogs · Esc to close"),
                        )
                    })
                    .when(count == 0 && !loading, |d| {
                        d.child(div().p_2().text_sm().child(if docsets_only {
                            "No matching docsets"
                        } else {
                            "No matching commands or docsets"
                        }))
                    })
                    .when(count > 0, |d| {
                        d.child(
                            uniform_list(
                                "command-results",
                                count,
                                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .map(|i| {
                                            rows[i].element(i, selected, this.library.busy, cx)
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(&self.library.palette.scroll)
                            .w_full()
                            .min_h_0()
                            .h(px(30. * count.min(11) as f32)),
                        )
                    })
                    .when(loading, |d| {
                        d.child(
                            div()
                                .p_2()
                                .text_sm()
                                .text_color(rgb(CYAN))
                                .child("Loading docset catalogs…"),
                        )
                    })
                    .when(self.library.busy, |d| {
                        d.child(
                            div()
                                .id("palette-progress")
                                .debug_selector(|| "palette-progress".into())
                                .p_2()
                                .text_sm()
                                .text_color(rgb(CYAN))
                                .child(self.library.status.clone()),
                        )
                    })
                    .children(self.library.palette.error.iter().chain(&state.errors).map(
                        |error| {
                            div()
                                .debug_selector(|| "palette-error".into())
                                .p_2()
                                .text_sm()
                                .text_color(rgb(ERROR))
                                .child(error.clone())
                        },
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Catalog, Command, Request, commands};
    use quickref_core::{DASH, DEVDOCS, Docset, Source};

    fn python(provider: &str, id: &str, version: &str) -> Docset {
        Docset {
            provider: provider.into(),
            id: id.into(),
            name: "Python".into(),
            version: version.into(),
            size: 0,
            icon: None,
            home: None,
            attribution: None,
        }
    }

    #[test]
    fn palette_replaces_only_the_installed_provider_and_version_with_open() {
        let installed = Source {
            id: "python-3".into(),
            name: "Python".into(),
            version: "3.12".into(),
            attribution: "Python Software Foundation".into(),
        };
        let catalog = [
            python(DEVDOCS, "python~3", "3.12"),
            python(DEVDOCS, "python~3", "3.13"),
            python(DASH, "Python", "3.12"),
        ];
        let rows = commands("python", &[installed], Catalog::Ready(&catalog), false);
        assert_eq!(rows.len(), 3);
        assert!(
            matches!(&rows[0].command, Command::Open(s) if s.id == "python-3" && s.version == "3.12")
        );
        assert_eq!(rows[1].detail, "DevDocs · 3.13");
        assert_eq!(rows[2].detail, "Dash / Zeal · 3.12");
        assert!(matches!(&rows[2].command,
            Command::Install(Request::Exact { provider, id, version: Some(v), .. })
            if provider == DASH && id == "Python" && v == "3.12"));
    }

    #[test]
    fn palette_requests_latest_only_when_dash_has_no_published_version() {
        let catalog = [python(DASH, "Python", "")];
        let rows = commands("python", &[], Catalog::Ready(&catalog), false);
        assert_eq!(rows[0].detail, "Dash / Zeal · latest");
        assert!(matches!(
            rows[0].command,
            Command::Install(Request::Exact { version: None, .. })
        ));
    }

    #[test]
    fn palette_searches_across_provider_slug_and_version_without_changing_install_id() {
        let catalog = [
            python(DEVDOCS, "python~3", "3.13"),
            python(DASH, "Python", "3.13"),
        ];
        let rows = commands(
            " 3.13  PYTHON~3 devdocs ",
            &[],
            Catalog::Ready(&catalog),
            false,
        );
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(&rows[0].command, Command::Install(Request::Exact { provider, id, .. }) if provider == DEVDOCS && id == "python~3")
        );
        assert!(commands("python 3.10", &[], Catalog::Ready(&catalog), false).is_empty());
        assert!(matches!(
            commands("nord", &[], Catalog::Ready(&catalog), false)[0].command,
            Command::Scheme(_)
        ));
    }

    #[test]
    fn palette_catalog_search_waits_for_providers_and_keeps_retry_available() {
        let catalog = [python(DEVDOCS, "python", "3.13")];
        let root = commands("", &[], Catalog::Cold, false);
        assert!(matches!(root[2].command, Command::SearchCatalogs));
        assert!(matches!(
            commands("python", &[], Catalog::Cold, false)[0].command,
            Command::SearchCatalogs
        ));
        assert!(commands("python", &[], Catalog::Loading, false).is_empty());
        assert!(commands("", &[], Catalog::Loading, true).is_empty());
        let partial = commands("", &[], Catalog::Failed(&catalog), true);
        assert_eq!(partial.len(), 2);
        assert!(matches!(partial[0].command, Command::Install(_)));
        assert!(matches!(partial[1].command, Command::RefreshCatalogs));
        assert!(matches!(
            commands("python", &[], Catalog::Failed(&[]), false)[0].command,
            Command::RefreshCatalogs
        ));
    }
}
