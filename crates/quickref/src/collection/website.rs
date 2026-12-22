use super::*;
use futures::{StreamExt, channel::mpsc};
use quickref_core::website::{self, Plan, Progress, Report};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct Website {
    url: Entity<InputState>,
    form: Option<Form>,
    job: Option<Job>,
    installed: Option<Report>,
    show_warnings: bool,
    message: Option<String>,
}

struct Form {
    url: String,
    mode: String,
    scope: Entity<InputState>,
    name: Entity<InputState>,
    version: Entity<InputState>,
    id: Entity<InputState>,
}

struct Job {
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum Outcome {
    Preview(Plan),
    Installed(Report),
}

impl Website {
    pub(super) fn running(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let url = cx.new(|cx| InputState::new(window, cx).placeholder("https://example.org/docs/"));
        cx.subscribe(&url, |reader, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. })
                && reader.library.website.form.is_none()
            {
                reader.start_website(cx);
            }
        })
        .detach();
        Self {
            url,
            form: None,
            job: None,
            installed: None,
            show_warnings: false,
            message: None,
        }
    }
}

impl Form {
    fn new(plan: Plan, window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let mut field = |value| cx.new(|cx| InputState::new(window, cx).default_value(value));
        Self {
            url: plan.url,
            mode: plan.mode,
            scope: field(plan.scope),
            name: field(plan.name),
            version: field(plan.version),
            id: field(plan.id),
        }
    }

    fn plan(&self, cx: &App) -> Plan {
        let value = |field: &Entity<InputState>| field.read(cx).value().trim().to_owned();
        Plan {
            url: self.url.clone(),
            mode: self.mode.clone(),
            scope: value(&self.scope),
            name: value(&self.name),
            version: value(&self.version),
            id: value(&self.id),
        }
    }
}

impl Reader {
    fn begin_website(&mut self, cx: &mut Context<Self>) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.library.website.job = Some(Job {
            cancel: cancel.clone(),
            progress: None,
        });
        self.library.website.message = None;
        self.library.reset_focus = true;
        if !self.library.discovery.running() {
            self.library.status.clear();
            self.error = None;
        }
        cx.notify();
        cancel
    }

    fn start_website(&mut self, cx: &mut Context<Self>) {
        let site = &self.library.website;
        if self.library.local_busy || site.running() || site.installed.is_some() {
            return;
        }
        let url = site.url.read(cx).value().trim().to_owned();
        let plan = site.form.as_ref().map(|form| form.plan(cx));
        let root = self.session.root.clone();
        let cancel = self.begin_website(cx);
        let (mut tx, mut rx) = mpsc::channel(1);
        let task = cx.background_spawn(async move {
            let cancelled = || cancel.load(Ordering::Relaxed);
            if let Some(plan) = plan {
                let mut library = Library::open(&root)?;
                website::install(
                    &mut library,
                    &plan,
                    &mut |p| {
                        let _ = tx.try_send(p);
                    },
                    &cancelled,
                )
                .map(Outcome::Installed)
            } else {
                website::preview(&url, &cancelled).map(Outcome::Preview)
            }
        });
        cx.spawn(async move |this, cx| {
            while let Some(progress) = rx.next().await {
                if this
                    .update(cx, |this, cx| this.website_progress(progress, cx))
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_website(result, window, cx)
            });
        })
        .detach();
    }

    fn website_progress(&mut self, progress: Progress, cx: &mut Context<Self>) {
        if let Some(job) = &mut self.library.website.job {
            job.progress = Some(progress);
            cx.notify();
        }
    }

    fn finish_website(
        &mut self,
        result: Result<Outcome, quickref_core::Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let site = &mut self.library.website;
        let job = site.job.take().unwrap();
        match result {
            // A successful commit wins a cancellation race; never hide installed documentation.
            Ok(Outcome::Installed(report)) => {
                if let Err(error) = self.session.refresh().and_then(|()| {
                    if self.session.welcome {
                        self.session.finish_welcome()?;
                    }
                    Ok(())
                }) {
                    self.error = Some(error.to_string());
                }
                site.installed = Some(report);
                site.show_warnings = false;
                site.form = None;
            }
            _ if job.cancel.load(Ordering::Relaxed) => site.message = Some("Cancelled.".into()),
            Ok(Outcome::Preview(plan)) => site.form = Some(Form::new(plan, window, cx)),
            Err(e) => site.message = Some(e.to_string()),
        }
        cx.notify();
    }

    fn open_website(&mut self, cx: &mut Context<Self>) {
        let report = self.library.website.installed.as_ref().unwrap();
        match self.session.open_home(&report.source) {
            Ok(()) => {
                self.library.website.installed = None;
                self.last_row.set(None);
                self.switch(Screen::Reader);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }

    pub(super) fn website_panel(&self, cx: &mut Context<Self>) -> Div {
        let site = &self.library.website;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_none()
            .min_w_0()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Website"));
        if let Some(job) = &site.job {
            let cancelling = job.cancel.load(Ordering::Relaxed);
            let title = if cancelling {
                "Cancelling…"
            } else if site.form.is_some() {
                "Importing website…"
            } else {
                "Loading preview…"
            };
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(rgb(CYAN)).child(title))
                    .when(!cancelling, |d| {
                        d.child(
                            button("cancel-website", "Cancel")
                                .debug_selector(|| "cancel-website".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(job) = &this.library.website.job {
                                        job.cancel.store(true, Ordering::Relaxed);
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            );
            if let Some(p) = &job.progress {
                panel = panel
                    .child(div().text_sm().child(format!(
                        "Pages: {}   ·   Pending: {}   ·   Assets: {}",
                        p.pages, p.pending, p.assets
                    )))
                    .child(label(p.url.clone()).truncate());
            } else {
                panel = panel.child(label(site.url.read(cx).value()).truncate());
            }
        } else if let Some(report) = &site.installed {
            panel = panel
                .child(div().text_color(rgb(GREEN)).child(format!(
                    "Installed {} {}",
                    report.source.name, report.source.version
                )))
                .child(label(format!(
                    "Pages: {}   ·   Assets: {}   ·   Symbols: {}",
                    report.pages, report.assets, report.symbols
                )))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            primary("open-website", "Open documentation")
                                .on_click(cx.listener(|this, _, _, cx| this.open_website(cx))),
                        )
                        .child(self.change_url("Import another", cx)),
                )
                .when(!report.warnings.is_empty(), |d| {
                    let action = if site.show_warnings { "Hide" } else { "Show" };
                    d.child(
                        div().flex().child(
                            button(
                                "website-warnings",
                                format!("{action} import warnings ({})", report.warnings.len()),
                            )
                            .debug_selector(|| "website-warnings".into())
                            .text_color(rgb(ORANGE))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let site = &mut this.library.website;
                                site.show_warnings = !site.show_warnings;
                                cx.notify();
                            })),
                        ),
                    )
                })
                .when(site.show_warnings, |d| {
                    d.children(report.warnings.iter().map(|warning| label(warning.clone())))
                });
        } else if let Some(form) = &site.form {
            panel = panel
                .child(label(form.url.clone()).truncate())
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(field("Name", &form.name))
                        .child(field("Snapshot version", &form.version)),
                )
                .child(field("Source ID", &form.id));
            let scope = form.scope.read(cx).value();
            panel = match form.mode.as_str() {
                "site" => panel.child(field(
                    "Scope · Only follow links under this URL",
                    &form.scope,
                )),
                "std" => panel.child(label("Scope · Go standard library")),
                "package" if scope.starts_with("https://pkg.go.dev/std@") => {
                    panel.child(label("Scope · This Go standard library package"))
                }
                _ => panel
                    .child(label(format!("Go module · {scope}")).truncate())
                    .child(div().flex().gap_2().children(
                        [("package", "This package"), ("module", "Entire module")].map(
                            |(mode, title)| {
                                button(mode, title)
                                    .debug_selector(|| mode.into())
                                    .when(form.mode == mode, |d| {
                                        d.bg(rgb(ACTIVE))
                                            .text_color(rgb(BLUE))
                                            .border_color(rgb(BLUE))
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let site = &mut this.library.website;
                                        if let Some(form) = &mut site.form {
                                            let mut plan = form.plan(cx);
                                            if let Err(error) = plan.set_mode(mode) {
                                                site.message = Some(error.to_string());
                                            } else {
                                                form.mode = plan.mode;
                                                form.name.update(cx, |s, cx| {
                                                    s.set_value(plan.name, window, cx)
                                                });
                                                form.id.update(cx, |s, cx| {
                                                    s.set_value(plan.id, window, cx)
                                                });
                                                site.message = None;
                                            }
                                            cx.notify();
                                        }
                                    }))
                            },
                        ),
                    )),
            };
            panel = panel.child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.website_action("Install offline", cx))
                    .child(self.change_url("Change URL", cx)),
            );
        } else {
            panel = panel
                .child(label(
                    "Preview the documentation URL, then choose what to save offline.",
                ))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_3()
                        .child(field("Documentation URL", &site.url))
                        .child(self.website_action("Preview", cx)),
                );
        }
        panel.when_some(site.message.clone(), |d, message| {
            d.child(div().text_sm().text_color(rgb(ORANGE)).child(message))
        })
    }

    fn website_action(&self, title: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        primary("website-action", title)
            .when(self.library.local_busy, |d| d.opacity(0.5).cursor_default())
            .when(!self.library.local_busy, |d| {
                d.on_click(cx.listener(|this, _, _, cx| this.start_website(cx)))
            })
    }

    fn change_url(&self, title: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        button("change-url", title)
            .debug_selector(|| "change-url".into())
            .on_click(cx.listener(|this, _, window, cx| {
                let site = &mut this.library.website;
                site.form = None;
                site.installed = None;
                site.message = None;
                site.url.update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
            }))
    }
}

fn primary(id: &'static str, title: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px_3()
        .rounded_md()
        .text_sm()
        .child(title)
        .debug_selector(|| id.into())
        .flex_none()
        .py_2()
        .bg(rgb(BLUE))
        .text_color(rgb(BG))
        .hover(|d| d.bg(rgb(CYAN)))
}

fn field(title: &'static str, state: &Entity<InputState>) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap_1()
        .child(label(title))
        .child(
            div()
                .bg(rgb(SIDEBAR))
                .border_1()
                .border_color(rgb(RULE))
                .rounded_md()
                .p_2()
                .child(Input::new(state)),
        )
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests;
