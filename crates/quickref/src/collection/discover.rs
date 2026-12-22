use super::*;
use futures::{StreamExt, channel::mpsc};
use quickref_core::{DASH, DEVDOCS, Docset, remote::InstallProgress};
use std::collections::BTreeSet;

// Local recommendations only. Resolve these against the provider on explicit install.
const POPULAR: &[(&str, &str)] = &[
    ("Python", "Py"),
    ("Rust", "Rs"),
    ("Go", "Go"),
    ("JavaScript", "JS"),
    ("TypeScript", "TS"),
    ("Ruby", "Rb"),
    ("React", "Re"),
    ("PostgreSQL", "Pg"),
    ("C++", "C+"),
];

#[derive(Default)]
struct Batch {
    queued: std::collections::VecDeque<Request>,
    active: usize,
    ready: Vec<Source>,
    failures: Vec<String>,
}

pub(crate) struct Discovery {
    batch: Batch,
    filter: Entity<InputState>,
    choices: BTreeSet<&'static str>,
    pub(crate) entries: Vec<Docset>,
    versions: Option<(String, String, Vec<quickref_core::DocsetVersion>)>,
    provider: &'static str,
    pub(crate) loading: BTreeSet<&'static str>,
    pub(crate) errors: Vec<String>,
    pub(crate) started: bool,
}

impl Discovery {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search languages, frameworks and tools")
        });
        cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        Self {
            filter,
            batch: Default::default(),
            choices: BTreeSet::new(),
            entries: vec![],
            versions: None,
            provider: "all",
            loading: Default::default(),
            errors: vec![],
            started: false,
        }
    }
    fn query(&self, cx: &App) -> String {
        self.filter.read(cx).value().trim().to_lowercase()
    }
    fn search_box(&self) -> Div {
        div()
            .flex_none()
            .rounded_md()
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(SIDEBAR))
            .p_3()
            .child(Input::new(&self.filter))
    }
}

#[derive(Clone)]
pub(crate) enum Request {
    Popular(&'static str),
    Exact {
        provider: String,
        id: String,
        name: String,
        version: Option<String>,
    },
}

impl Request {
    pub(crate) fn catalog(doc: &Docset) -> Self {
        Self::Exact {
            provider: doc.provider.clone(),
            id: doc.id.clone(),
            name: doc.name.clone(),
            version: (doc.provider == DASH && !doc.version.is_empty()).then(|| doc.version.clone()),
        }
    }
}

pub(crate) fn installed_sources<'a>(
    sources: &'a [Source],
    provider: &str,
    id: &str,
    name: &str,
) -> impl Iterator<Item = &'a Source> {
    let slug = quickref_core::remote::devdocs_source_id(id);
    sources.iter().filter(move |s| {
        let dash = s.attribution.starts_with("Imported Dash docset:");
        if provider == DASH {
            dash && (s.id.eq_ignore_ascii_case(id) || s.name.eq_ignore_ascii_case(name))
        } else {
            !dash && s.id == slug
        }
    })
}

fn resolve<'a>(catalog: &'a [Docset], name: &str) -> Option<&'a Docset> {
    catalog
        .iter()
        .filter(|d| d.name.eq_ignore_ascii_case(name))
        .max_by_key(|d| {
            d.version
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|v| v.parse::<u64>().ok())
                .collect::<Vec<_>>()
        })
}

impl Reader {
    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn preview_choices(&mut self) {
        self.library.discovery.choices.extend(["Python", "Rust"]);
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.library.discovery.choices.len()
    }

    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.library.discovery;
        let query = state.query(cx);
        let shown = POPULAR
            .iter()
            .copied()
            .filter(|(name, _)| name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        let count = self.selected_count();
        let can_install = count > 0 && !self.library.busy;
        let panel =
            div()
                .w_full()
                .max_w(px(840.))
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .child(
                    div()
                        .mt_4()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child("What do you work with?"),
                )
                .child(div().text_color(rgb(MUTED)).child(
                    "Choose documentation to use offline. You can add more later in Library.",
                ))
                .child(state.search_box())
                .child(
                    div()
                        .mt_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child("Popular docsets")
                        .child(
                            button("browse", "Browse full catalog →")
                                .text_color(rgb(BLUE))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.switch(Screen::Discover);
                                    cx.notify();
                                })),
                        ),
                )
                .when(shown.is_empty(), |d| {
                    d.child(label(
                        "No popular docsets match. Browse the full catalog for more.",
                    ))
                })
                .children(shown.chunks(3).enumerate().map(|(row, items)| {
                    div().flex().gap_3().children(items.iter().enumerate().map(
                        |(col, &(name, icon))| {
                            let selected = state.choices.contains(name);
                            div()
                                .id(("popular", row * 3 + col))
                                .debug_selector(|| format!("popular-{name}"))
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .items_center()
                                .h(px(72.))
                                .p_3()
                                .rounded_lg()
                                .border_1()
                                .border_color(rgb(if selected { BLUE } else { RULE }))
                                .bg(rgb(if selected { ACTIVE } else { SIDEBAR }))
                                .child(badge(icon))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(name),
                                        )
                                        .child(label("DevDocs")),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(18.))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(rgb(if selected { BLUE } else { MUTED }))
                                        .when(selected, |d| {
                                            d.bg(rgb(BLUE)).text_color(rgb(BG)).child("✓")
                                        }),
                                )
                                .when(!self.library.busy, |d| {
                                    d.cursor_pointer()
                                        .hover(|d| d.border_color(rgb(BLUE)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let choices = &mut this.library.discovery.choices;
                                            if !choices.insert(name) {
                                                choices.remove(name);
                                            }
                                            cx.notify();
                                        }))
                                })
                        },
                    ))
                }))
                .child(
                    div()
                        .mt_4()
                        .pt_4()
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .child(format!("{count} selected"))
                                .child(label("Downloads start only when you confirm.")),
                        )
                        .child(
                            div()
                                .id("install-selection")
                                .px_3()
                                .rounded_md()
                                .text_sm()
                                .bg(rgb(PANEL))
                                .child(format!("Download & install ({count})"))
                                .py_2()
                                .when(can_install, |d| {
                                    d.cursor_pointer()
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(BG))
                                        .hover(|d| d.bg(rgb(CYAN)))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let jobs = this
                                                .library
                                                .discovery
                                                .choices
                                                .iter()
                                                .copied()
                                                .map(Request::Popular)
                                                .collect();
                                            this.install(jobs, cx);
                                        }))
                                })
                                .when(!can_install, |d| d.opacity(0.5).cursor_default()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(button("local", "Import local files…").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.switch(Screen::Import);
                                cx.notify();
                            },
                        )))
                        .child(
                            button(
                                "continue-reader",
                                if self.library.discovery.batch.ready.is_empty() {
                                    "Skip for now →"
                                } else {
                                    "Continue to reader →"
                                },
                            )
                            .debug_selector(|| "continue-reader".into())
                            .text_color(rgb(BLUE))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch(Screen::Reader);
                                if let Some(source) = this.library.discovery.batch.ready.first() {
                                    this.error = this
                                        .session
                                        .search_in(Some(source.clone()), String::new())
                                        .err()
                                        .map(|e| e.to_string());
                                }
                                cx.notify();
                            })),
                        ),
                )
                .child(label(self.library.status.clone()));
        div().flex_1().min_h_0().child(
            div()
                .id("welcome-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(div().flex().justify_center().child(panel)),
        )
    }

    fn installed_versions(&self, provider: &str, id: &str, name: &str) -> Vec<&str> {
        installed_sources(&self.session.sources, provider, id, name)
            .map(|s| s.version.as_str())
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn preview_catalog(&mut self) {
        self.library.discovery.started = true;
        self.library.discovery.entries = self
            .session
            .sources
            .iter()
            .map(|s| Docset {
                provider: if s.id == "survey" { DASH } else { DEVDOCS }.into(),
                id: s.id.clone(),
                name: s.name.clone(),
                version: s.version.clone(),
                size: 0,
                icon: None,
                home: None,
                attribution: None,
            })
            .collect();
        for doc in &self.library.discovery.entries {
            assert!(
                self.installed_versions(&doc.provider, &doc.id, &doc.name)
                    .contains(&doc.version.as_str())
            );
        }
        self.library.discovery.entries.push(Docset {
            provider: DEVDOCS.into(),
            id: "python".into(),
            name: "Python".into(),
            version: "3.13".into(),
            size: 0,
            icon: None,
            home: None,
            attribution: None,
        });
    }

    pub(super) fn discover(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.library.discovery;
        let query = state.query(cx);
        let entries = state
            .entries
            .iter()
            .filter(|d| state.provider == "all" || d.provider == state.provider)
            .filter(|d| {
                format!("{} {} {}", d.name, d.id, d.version)
                    .to_lowercase()
                    .contains(&query)
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_3()
            .p_8()
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Discover"),
            )
            .child(
                div().text_sm().text_color(rgb(MUTED)).child(
                    "Search both catalogs or choose a source. Installed copies work offline.",
                ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .children(
                        [("all", "All"), (DEVDOCS, "DevDocs"), (DASH, "Dash / Zeal")]
                            .into_iter()
                            .map(|(provider, title)| {
                                button(provider, title)
                                    .when(state.provider == provider, |d| d.bg(rgb(ACTIVE)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.library.discovery.provider = provider;
                                        this.library.discovery.versions = None;
                                        cx.notify();
                                    }))
                            }),
                    )
                    .child(
                        button("refresh-catalogs", "Refresh")
                            .on_click(cx.listener(|this, _, _, cx| this.load_catalogs(true, cx))),
                    )
                    .child(button("popular-sets", "Popular").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.switch(Screen::Welcome);
                            cx.notify();
                        },
                    ))),
            )
            .child(state.search_box())
            .child(div().text_sm().text_color(rgb(CYAN)).child(format!(
                "{} available   {}   {}",
                entries.len(),
                if state.loading.is_empty() {
                    String::new()
                } else {
                    format!(
                        "Loading {}…",
                        state.loading.iter().copied().collect::<Vec<_>>().join(", ")
                    )
                },
                self.library.status
            )))
            .children(
                state
                    .errors
                    .iter()
                    .map(|e| label(e.clone()).text_color(rgb(ERROR))),
            )
            .when_some(state.versions.as_ref(), |d, (id, name, versions)| {
                let installed = self.installed_versions(DASH, id, name);
                d.child(
                    div()
                        .bg(rgb(PANEL))
                        .p_3()
                        .rounded_md()
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(format!("{name} · Choose a version"))
                                .child(button("close-versions", "Close").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.library.discovery.versions = None;
                                        cx.notify();
                                    },
                                ))),
                        )
                        .child(
                            div()
                                .id("versions")
                                .max_h(px(120.))
                                .overflow_y_scroll()
                                .child(div().flex().gap_2().flex_wrap().children(
                                    versions.iter().enumerate().map(|(i, v)| {
                                        let request = Request::Exact {
                                            provider: DASH.into(),
                                            id: id.clone(),
                                            name: name.clone(),
                                            version: Some(v.id.clone()),
                                        };
                                        let present = installed.contains(&v.id.as_str());
                                        button(
                                            ("version", i),
                                            format!(
                                                "{} {}",
                                                if present { "Installed" } else { "Install" },
                                                v.label
                                            ),
                                        )
                                        .when(present, |d| d.text_color(rgb(CYAN)))
                                        .when(
                                            !present && !self.library.busy,
                                            |d| {
                                                d.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.install(vec![request.clone()], cx)
                                                }))
                                            },
                                        )
                                    }),
                                )),
                        ),
                )
            })
            .when(entries.is_empty() && !state.entries.is_empty(), |d| {
                d.child(label("No matches. Try a different name or provider."))
            })
            .child(
                div()
                    .id("catalog")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(entries.into_iter().enumerate().map(|(i, doc)| {
                        let versions = self.installed_versions(&doc.provider, &doc.id, &doc.name);
                        let installed = versions.contains(&doc.version.as_str());
                        let request = Request::catalog(doc);
                        div()
                            .flex()
                            .gap_3()
                            .items_center()
                            .py_2()
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .child(badge(&doc.name))
                            .child(div().flex_1().truncate().text_sm().child(doc.name.clone()))
                            .when(!installed && !versions.is_empty(), |d| {
                                d.child(
                                    label(format!("Installed: {}", versions.join(", ")))
                                        .max_w(px(150.))
                                        .truncate()
                                        .text_color(rgb(CYAN)),
                                )
                            })
                            .child(label(if doc.provider == DASH {
                                "Dash / Zeal"
                            } else {
                                "DevDocs"
                            }))
                            .child(label(doc.version.clone()).truncate().max_w(px(130.)))
                            .when(doc.size > 0, |d| {
                                d.child(label(format!("{:.1} MB", doc.size as f64 / 1e6)))
                            })
                            .when(doc.provider == DASH, |d| {
                                let id = doc.id.clone();
                                let name = doc.name.clone();
                                d.child(button(("versions", i), "Versions").on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.load_versions(id.clone(), name.clone(), cx)
                                    },
                                )))
                            })
                            .child(
                                button(
                                    ("download", i),
                                    if installed { "Installed" } else { "Install" },
                                )
                                .when(installed, |d| d.text_color(rgb(CYAN)))
                                .when(!installed && !self.library.busy, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        this.install(vec![request.clone()], cx)
                                    }))
                                })
                                .when(self.library.busy, |d| d.opacity(0.5)),
                            )
                    })),
            )
    }

    fn load_versions(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        if self.library.busy {
            return;
        }
        self.library.discovery.versions = None;
        self.library.busy = true;
        self.library.status = format!("Checking versions of {name}…");
        self.error = None;
        cx.notify();
        let root = self.session.root.clone();
        let slug = id.clone();
        let task = cx.background_spawn(async move {
            Library::open(&root).and_then(|db| db.versions(DASH, &slug))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.library.busy = false;
                this.library.status.clear();
                match result {
                    Ok(v) if v.is_empty() => {
                        this.library.status = format!("No alternate versions published for {name}.")
                    }
                    Ok(v) => this.library.discovery.versions = Some((id, name, v)),
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_catalogs(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let state = &mut self.library.discovery;
        if self.session.offline_fixture()
            || !state.loading.is_empty()
            || (state.started && !refresh)
        {
            return;
        }
        state.started = true;
        state.errors.clear();
        for provider in [DEVDOCS, DASH] {
            state.loading.insert(provider);
            let root = self.session.root.clone();
            let task = cx.background_spawn(async move {
                Library::open(&root).and_then(|db| db.catalog(provider, refresh))
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, cx| {
                    let state = &mut this.library.discovery;
                    state.loading.remove(provider);
                    match result {
                        Ok(entries) => {
                            state.entries.retain(|d| d.provider != provider);
                            state.entries.extend(entries);
                            state.entries.sort_by_cached_key(|d| {
                                (d.name.to_lowercase(), d.provider.clone())
                            });
                        }
                        Err(e) => state
                            .errors
                            .push(format!("{provider}: {e}. Use Refresh to retry.")),
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn install(&mut self, jobs: Vec<Request>, cx: &mut Context<Self>) {
        if self.library.busy || jobs.is_empty() {
            return;
        }
        self.library.busy = true;
        self.library.status = "Preparing downloads…".into();
        self.error = None;
        cx.notify();
        self.library.discovery.batch = Batch {
            queued: jobs.into(),
            ..Default::default()
        };
        // Cap simultaneous archive decompression and page indexing.
        for _ in 0..2 {
            self.start_next(cx);
        }
    }

    fn start_next(&mut self, cx: &mut Context<Self>) {
        let batch = &mut self.library.discovery.batch;
        let Some(job) = batch.queued.pop_front() else {
            return;
        };
        batch.active += 1;
        // Offline GPUI fixtures complete the same job explicitly, without a network request.
        #[cfg(all(test, feature = "ui-tests"))]
        if self.session.offline_fixture() {
            return;
        }
        let root = self.session.root.clone();
        let (tx, mut rx) = mpsc::channel::<String>(1);
        let task = cx.background_spawn(async move {
            let mut db = Library::open(&root).map_err(|e| e.to_string())?;
            let mut tx = tx;
            let (provider, id, name, version) = match job {
                Request::Popular(name) => {
                    let catalog = db.catalog(DEVDOCS, false).map_err(|e| e.to_string())?;
                    let Some(entry) = resolve(&catalog, name) else {
                        return Err(format!("{name} unavailable in DevDocs"));
                    };
                    (DEVDOCS.into(), entry.id.clone(), name.to_string(), None)
                }
                Request::Exact {
                    provider,
                    id,
                    name,
                    version,
                } => (provider, id, name, version),
            };
            let result =
                db.install_docset_with_progress(&provider, &id, version.as_deref(), |progress| {
                    let stage = match progress {
                        InstallProgress::Downloading {
                            received, total, ..
                        } => format!(
                            "{:.1} MB{}",
                            received as f64 / 1e6,
                            total
                                .map(|n| format!(" of {:.1} MB", n as f64 / 1e6))
                                .unwrap_or_default()
                        ),
                        stage => format!("{stage:?}"),
                    };
                    let _ = tx.try_send(format!("{name} · {stage}"));
                });
            result
                .map(|source| (name.clone(), source))
                .map_err(|e| format!("{name}: {e}"))
        });
        cx.spawn(async move |this, cx| {
            while let Some(status) = rx.next().await {
                if this
                    .update(cx, |this, cx| {
                        this.library.status = format!(
                            "{} ready · {status}",
                            this.library.discovery.batch.ready.len()
                        );
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.finish_install(result, cx));
        })
        .detach();
    }

    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn finish_preview_install(
        &mut self,
        result: Result<Source, String>,
        cx: &mut Context<Self>,
    ) {
        assert!(self.session.offline_fixture());
        self.finish_install(result.map(|source| (source.name.clone(), source)), cx);
    }

    fn finish_install(&mut self, result: Result<(String, Source), String>, cx: &mut Context<Self>) {
        let state = &mut self.library.discovery;
        let batch = &mut state.batch;
        batch.active -= 1;
        match result {
            Ok((name, source)) => {
                state.choices.remove(name.as_str());
                batch.ready.push(source);
                self.docset_menu = None;
                if let Err(e) = self.session.refresh() {
                    batch.failures.push(e.to_string());
                }
                if self.session.welcome
                    && let Err(e) = self.session.finish_welcome()
                {
                    batch.failures.push(e.to_string());
                }
            }
            Err(e) => batch.failures.push(e),
        }
        self.library.busy = batch.active > 0 || !batch.queued.is_empty();
        self.library.status = format!(
            "{} ready · {} remaining",
            batch.ready.len(),
            batch.active + batch.queued.len()
        );
        if std::mem::take(&mut self.library.palette.open_after_install) && self.command.is_some() {
            if !batch.failures.is_empty() {
                self.library.palette.error = Some(format!(
                    "{} · Choose Install again to retry.",
                    batch.failures.join(" · ")
                ));
            } else if let Some(source) = batch.ready.first().cloned() {
                self.open_from_palette(&source);
            }
        } else if !batch.failures.is_empty() {
            self.error = Some(batch.failures.join(" · "));
        }
        self.start_next(cx);
        cx.notify();
    }
}
