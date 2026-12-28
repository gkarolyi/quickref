use super::theme::rgb;
use super::{Reader, theme::*};
use gpui::{prelude::*, *};
use quickref_core::Hit;

pub(super) const BAR_HEIGHT: f32 = 44.;

// A shared 16px grid keeps toolbar icons aligned across platform fonts.
macro_rules! icon {
    ($path:literal) => {
        svg().size(px(16.)).flex_none().text_color(rgb(MUTED)).data(concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d=""#,
            $path, r#""/></svg>"#
        ).as_bytes())
    };
}

mod sidebar;
pub(super) use sidebar::Sidebar;

struct Hint(
    SharedString,
    Vec<quickref::Snippet>,
    Option<&'static str>,
    Option<(SharedString, SharedString)>,
);

pub(super) fn preview_hint(
    preview: quickref::Preview,
    families: (SharedString, SharedString),
    cx: &mut App,
) -> AnyView {
    cx.new(|_| Hint::preview(preview, families)).into()
}

impl Hint {
    fn preview(preview: quickref::Preview, families: (SharedString, SharedString)) -> Self {
        let lang = super::syntax::source_language(&preview.source, &preview.source_id);
        Self(preview.title.into(), preview.snippets, lang, Some(families))
    }
}

#[cfg(all(test, feature = "ui-tests"))]
pub(super) fn capture_preview(cx: &mut HeadlessAppContext, output: &std::path::Path) {
    use super::fonts::Kind;
    let session = quickref::Session::reference_fixture().unwrap();
    let hit = session.current.as_ref().unwrap().hit.clone();
    let preview = session.preview(&quickref::Reference::Symbol(hit)).unwrap();
    let window = cx
        .open_window(size(px(440.), px(150.)), move |_, cx| {
            super::init_theme(cx);
            cx.new(|_| {
                Hint::preview(
                    preview,
                    (
                        Kind::Text.default_family().into(),
                        Kind::Code.default_family().into(),
                    ),
                )
            })
        })
        .unwrap();
    cx.run_until_parked();
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(output.join("quick-preview.png"))
        .unwrap();
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .shadow_md()
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(PANEL))
            .text_color(rgb(TEXT))
            .text_xs()
            .px_2()
            .py_1()
            .max_w(px(440.))
            .when_some(self.3.as_ref(), |d, (text, _)| d.font_family(text.clone()))
            .child(self.0.clone())
            .children(self.1.iter().map(|snippet| match snippet {
                quickref::Snippet::Code(text, label) => {
                    let lang = label.as_deref().map_or(self.2, super::syntax::language);
                    let spans = super::syntax::highlights(lang, text);
                    div()
                        .when_some(self.3.as_ref(), |d, (_, code)| d.font_family(code.clone()))
                        .my_1()
                        .p_1()
                        .rounded_sm()
                        .bg(rgb(SIDEBAR))
                        .child(StyledText::new(text.clone()).with_highlights(spans))
                }
                quickref::Snippet::Prose(text, inline) => {
                    let spans = inline.iter().cloned().map(|range| {
                        (
                            range,
                            HighlightStyle {
                                color: Some(rgb(CYAN).into()),
                                ..Default::default()
                            },
                        )
                    });
                    let code = &self.3.as_ref().expect("preview uses reader fonts").1;
                    div().child(super::article::styled_prose(
                        text,
                        spans.collect(),
                        inline,
                        code,
                    ))
                }
            }))
    }
}

pub(super) fn hint(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| {
        cx.new(|_| Hint(text.clone(), Vec::new(), None, None))
            .into()
    }
}

fn tool(id: &'static str, label: &'static str, icon: Svg) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .tooltip(hint(label))
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded_md()
        .text_color(rgb(MUTED))
        .child(icon)
}

fn shortcut(label: &'static str, key: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(32.))
        .px_2()
        .rounded_sm()
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(PANEL)))
        .child(label)
        .child(keycap(key))
}

fn keycap(text: &'static str) -> Div {
    div()
        .flex_none()
        .px_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(RULE))
        .bg(rgb(SIDEBAR))
        .text_size(px(11.))
        .text_color(rgb(MUTED))
        .child(text)
}

fn field_width() -> Div {
    div().w_full().max_w(px(490.))
}

fn symbol(hit: &Hit, ranges: &[std::ops::Range<usize>]) -> Div {
    let (glyph, color) = match hit.kind.to_ascii_lowercase().as_str() {
        "function" | "method" => ("ƒ", CYAN),
        "class" | "type" | "struct" | "interface" => ("T", VIOLET),
        "section" => ("#", BLUE),
        "constant" | "enum" => ("#", ORANGE),
        "property" | "field" => ("·", GREEN),
        _ => ("·", MUTED),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .flex_1()
        .font_family(MONO)
        .text_size(px(13.))
        .child(
            div()
                .flex_none()
                .w(px(12.))
                .text_center()
                .text_color(rgb(color))
                .child(glyph),
        )
        .child(div().min_w_0().flex_1().truncate().when_else(
            ranges.is_empty(),
            |d| d.child(hit.name.clone()),
            |d| {
                d.child(StyledText::new(hit.name.clone()).with_highlights(
                    ranges.iter().cloned().map(|range| {
                        (
                            range,
                            HighlightStyle {
                                color: Some(rgb(CYAN).into()),
                                font_weight: Some(FontWeight::SEMIBOLD),
                                ..Default::default()
                            },
                        )
                    }),
                ))
            },
        ))
}

impl Reader {
    fn back_left(&self) -> f32 {
        if self.unified_titlebar { 88. } else { 12. }
    }

    // Equal gutters keep search and the overlay centered on the whole window.
    fn search_gutter(&self) -> Pixels {
        px(self.back_left() + 104.)
    }

    fn scope(&mut self, scoped: bool, cx: &mut Context<Self>) {
        self.error = self.change_scope(scoped, cx).err().map(|e| e.to_string());
        cx.notify();
    }

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let picker = self.session.picker.as_ref();
        let reading = self.library.screen == super::Screen::Reader;
        let has_page = reading && self.session.current.is_some();
        let outline_visible = has_page && self.show_outline;
        let outline_icon =
            icon!("M2 2.5H14V13.5H2Z M6 3V13").when(outline_visible, |d| d.text_color(rgb(BLUE)));
        let commands = if cfg!(target_os = "macos") {
            "Command palette   ⇧⌘P"
        } else {
            "Command palette   Ctrl Shift P"
        };
        let library = if reading {
            tool(
                "library",
                "Settings",
                icon!(
                    "M2 5H4 M8 5H14 M2 11H8 M12 11H14 M4 5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0 M8 11a2 2 0 1 0 4 0a2 2 0 1 0 -4 0"
                ),
            )
        } else {
            tool(
                "library",
                "Back to reader",
                icon!("M8 4Q5 2 1.5 3V12Q5 11 8 13Q11 11 14.5 12V3Q11 2 8 4V13"),
            )
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .px(self.search_gutter())
            .flex_none()
            .h(px(BAR_HEIGHT))
            .bg(rgb(SIDEBAR))
            .border_b_1()
            .border_color(rgb(RULE))
            .when(self.unified_titlebar, |bar| {
                bar.on_mouse_down(MouseButton::Left, |event, window, _| {
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    } else if event.click_count == 1 && !window.is_fullscreen() {
                        window.start_window_move();
                    }
                })
            })
            .child(
                div()
                    .absolute()
                    .left(px(self.back_left()))
                    .flex()
                    .items_center()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        tool("outline-toggle", "Toggle outline", outline_icon)
                            .when(outline_visible, |d| d.bg(rgb(PANEL)))
                            .when_else(
                                has_page,
                                |d| {
                                    d.cursor_pointer().hover(|d| d.bg(rgb(ACTIVE))).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.show_outline = !this.show_outline;
                                            cx.notify();
                                        }),
                                    )
                                },
                                |d| d.opacity(0.4),
                            ),
                    )
                    .children(
                        [
                            (
                                tool("back", "Back", icon!("M10 3L5 8L10 13")),
                                self.session.can_go_back(),
                                false,
                            ),
                            (
                                tool("forward", "Forward", icon!("M6 3L11 8L6 13")),
                                self.session.can_go_forward(),
                                true,
                            ),
                        ]
                        .into_iter()
                        .map(|(button, enabled, forward)| {
                            button.when_else(
                                enabled,
                                |d| {
                                    d.cursor_pointer().hover(|d| d.bg(rgb(ACTIVE))).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.history(forward);
                                            cx.notify();
                                        }),
                                    )
                                },
                                |d| d.opacity(0.4),
                            )
                        }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right(px(12.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        tool("palette", commands, icon!("M2 4L6 8L2 12 M8 12H14"))
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .on_click(cx.listener(|this, _, w, cx| this.toggle_commands(w, cx))),
                    )
                    .child(
                        library
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.switch(if reading {
                                    super::Screen::Installed
                                } else {
                                    super::Screen::Reader
                                });
                                cx.notify();
                            })),
                    ),
            )
            .child(
                field_width()
                    .id("search")
                    .debug_selector(|| "search".into())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.session.picker.is_none() {
                            this.scope(false, cx);
                        }
                    }))
                    .flex()
                    .items_center()
                    .px_2()
                    .gap_2()
                    .h(px(30.))
                    .rounded_md()
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(if picker.is_some() { BLUE } else { RULE }))
                    .when(picker.is_none(), |d| {
                        d.hover(|d| d.border_color(rgb(MUTED)))
                    })
                    .child(
                        icon!("M11 6.5a4.5 4.5 0 1 0 -9 0a4.5 4.5 0 1 0 9 0 M10 10L14 14")
                            .text_color(rgb(MUTED)),
                    )
                    .when_some(picker, |d, p| {
                        d.child(
                            div()
                                .px_2()
                                .rounded_sm()
                                .bg(rgb(ACTIVE))
                                .text_color(rgb(CYAN))
                                .text_xs()
                                .max_w(relative(0.55))
                                .truncate()
                                .child(if let Some(source) = &p.source {
                                    format!("{} {}", source.name, source.version)
                                } else {
                                    if p.choices.is_some() {
                                        "Installed docsets"
                                    } else {
                                        "All docs"
                                    }
                                    .into()
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_sm()
                            .when(picker.is_none(), |d| {
                                d.truncate().text_color(rgb(MUTED)).child("Search all docs")
                            })
                            .when(picker.is_some(), |d| {
                                d.child(gpui_base::input::Input::new(&self.input))
                            }),
                    )
                    .when(picker.is_none(), |d| d.child(keycap(SEARCH_KEY)))
                    .when(picker.is_some(), |d| {
                        d.child(keycap("Esc").id("cancel").on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.stop_propagation();
                                this.session.cancel();
                                cx.notify();
                            },
                        )))
                    }),
            )
    }

    pub(super) fn show_docsets(&mut self) {
        self.stop_find();
        self.session.cancel();
        self.library.reset_focus = true;
        self.docset_menu = self.session.current.as_ref().and_then(|page| {
            self.session
                .sources
                .iter()
                .position(|s| s.id == page.source.id && s.version == page.source.version)
        });
        if let Some(i) = self.docset_menu {
            self.docset_scroll.scroll_to_item(i);
        }
    }

    pub(super) fn select_docset(&mut self, i: usize) {
        self.docset_menu = None;
        if let Some(source) = self.session.sources.get(i).cloned() {
            self.error = self.session.open_home(&source).err().map(|e| e.to_string());
            self.library.reset_focus = true;
        }
    }

    pub(super) fn docsets(&self, selected: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let top = px(BAR_HEIGHT + 49.);
        let available = (window.viewport_size().height - top - px(47.)).clamp(px(32.), px(320.));
        let current = self.session.current.as_ref().map(|p| &p.source);
        div()
            .absolute()
            .inset_0()
            .child(div().absolute().inset_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.docset_menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(top)
                    .w(px(318.))
                    .max_w(relative(0.95))
                    .occlude()
                    .rounded_lg()
                    .shadow_lg()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(RULE))
                    .p(px(5.))
                    .child(
                        div()
                            .px_2()
                            .py_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child("Installed docsets"),
                    )
                    .child(
                        div()
                            .id("installed-menu")
                            .debug_selector(|| "installed-menu".into())
                            .max_h(available)
                            .overflow_y_scroll()
                            .track_scroll(&self.docset_scroll)
                            .children(self.session.sources.iter().enumerate().map(
                                |(i, source)| {
                                    let checked = current.is_some_and(|s| {
                                        s.id == source.id && s.version == source.version
                                    });
                                    div()
                                        .id(("docset-home", i))
                                        .debug_selector(|| format!("docset-home-{i}"))
                                        .cursor_pointer()
                                        .rounded_md()
                                        .h(px(32.))
                                        .px_2()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_size(px(13.))
                                        .when(i == selected && !checked, |d| d.bg(rgb(ACTIVE)))
                                        .hover(|d| d.bg(rgb(ACTIVE)))
                                        .child(
                                            div()
                                                .flex_none()
                                                .w(px(14.))
                                                .text_color(rgb(BLUE))
                                                .child(if checked { "✓" } else { "" }),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(source.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .max_w(relative(0.35))
                                                .truncate()
                                                .text_xs()
                                                .text_color(rgb(MUTED))
                                                .child(source.version.clone()),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.select_docset(i);
                                            cx.notify();
                                        }))
                                },
                            )),
                    ),
            )
    }

    pub(super) fn outline(&self, page: &quickref::Page, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .relative()
            .w(px(self.outline_width as f32))
            .max_w(relative(0.45))
            .flex_none()
            .p_2()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .id("source")
                    .debug_selector(|| "source".into())
                    .tooltip(hint(format!("{} {}", page.hit.source, page.hit.version)))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(PANEL)))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(38.))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(page.hit.source.clone()),
                    )
                    .when(!page.hit.version.starts_with("snapshot-"), |d| {
                        d.child(
                            div()
                                .flex_none()
                                .max_w(relative(0.35))
                                .truncate()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(page.hit.version.clone()),
                        )
                    })
                    .when_else(
                        self.docset_menu.is_some(),
                        |d| {
                            d.bg(rgb(PANEL))
                                .child(icon!("M4 10L8 6L12 10").text_color(rgb(MUTED)))
                        },
                        |d| d.child(icon!("M4 6L8 10L12 6").text_color(rgb(MUTED))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_docsets();
                        cx.notify();
                    })),
            )
            .child(self.sidebar_view(page, cx))
            .child(
                div().border_t_1().border_color(rgb(RULE)).pt_1().child(
                    shortcut("Help", "?")
                        .id("reader-help")
                        .debug_selector(|| "reader-help".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.switch(super::Screen::Help);
                            cx.notify();
                        })),
                ),
            )
            .child(
                div()
                    .id("resize-outline")
                    .debug_selector(|| "resize-outline".into())
                    .absolute()
                    .right_0()
                    .top_0()
                    .h_full()
                    .w(px(6.))
                    .cursor_col_resize()
                    .hover(|d| d.bg(rgb(BLUE)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.resizing = true;
                            cx.stop_propagation();
                        }),
                    ),
            )
    }

    pub(super) fn dropdown(&self, cx: &mut Context<Self>) -> Div {
        let p = self
            .session
            .picker
            .as_ref()
            .expect("dropdown only when open");
        let suggestions = self.session.suggested_scopes();
        div()
            .absolute()
            .top(px(BAR_HEIGHT - 3.))
            .px(self.search_gutter())
            .w_full()
            .flex()
            .justify_center()
            .child(
                field_width()
                    .occlude()
                    .bg(rgb(PANEL))
                    .rounded_md()
                    .shadow_lg()
                    .border_1()
                    .border_color(rgb(RULE))
                    .p_1()
                    .when_some(p.choices.as_ref(), |d, choices| {
                        d.child(
                            div()
                                .id("docsets")
                                .max_h(px(256.))
                                .overflow_y_scroll()
                                .track_scroll(&p.scroll)
                                .when(choices.is_empty(), |d| d.child("No matching docsets"))
                                .children(choices.iter().enumerate().map(|(i, s)| {
                                    div()
                                        .id(("choice", i))
                                        .debug_selector(|| format!("choice-{i}"))
                                        .cursor_pointer()
                                        .flex()
                                        .justify_between()
                                        .p_2()
                                        .text_sm()
                                        .rounded_sm()
                                        .when(i == p.selected, |d| d.bg(rgb(ACTIVE)))
                                        .hover(|d| d.bg(rgb(RULE)))
                                        .child(s.name.clone())
                                        .child(div().text_color(rgb(CYAN)).child(s.version.clone()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(p) = &mut this.session.picker {
                                                p.selected = i;
                                            }
                                            this.error =
                                                this.commit_search().err().map(|e| e.to_string());
                                            cx.notify();
                                        }))
                                })),
                        )
                    })
                    .when_some(suggestions.first(), |d, s| {
                        d.child(
                            div()
                                .id("scope-suggestion")
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .p_2()
                                .text_sm()
                                .text_color(rgb(BLUE))
                                .hover(|d| d.bg(rgb(ACTIVE)))
                                .child(if suggestions.len() > 1 {
                                    format!("Choose docset or version ({})", suggestions.len())
                                } else {
                                    format!("Search in {} {}", s.name, s.version)
                                })
                                .child(keycap("Tab"))
                                .on_click(cx.listener(|this, _, _, cx| this.accept_scope(cx))),
                        )
                    })
                    .when(p.choices.is_none() && p.results.is_empty(), |d| {
                        d.child(div().p_3().text_sm().child(if p.lookup.is_some() {
                            "Searching…"
                        } else if self.session.sources.is_empty() {
                            "No documentation installed"
                        } else {
                            "No matching symbols"
                        }))
                    })
                    .when(p.choices.is_none(), |d| {
                        d.child(
                            div()
                                .id("candidates")
                                .max_h(px(256.))
                                .overflow_y_scroll()
                                .track_scroll(&p.scroll)
                                .children(p.results.iter().enumerate().map(|(i, m)| {
                                    let h = &m.hit;
                                    let hit = h.clone();
                                    let active = i == p.selected;
                                    let row = div()
                                        .id(("result", i))
                                        .debug_selector(|| format!("result-{i}"))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .tooltip(hint(hit.name.clone()))
                                        .px_2()
                                        .h(px(32.))
                                        .rounded_sm()
                                        .border_l_2()
                                        .border_color(rgb(if active { BLUE } else { PANEL }))
                                        .when(active, |d| d.bg(rgb(ACTIVE)))
                                        .when(!active, |d| d.hover(|d| d.bg(rgb(RULE))))
                                        .child(symbol(h, &m.ranges))
                                        .child(
                                            div()
                                                .flex_none()
                                                .max_w(relative(0.42))
                                                .truncate()
                                                .text_xs()
                                                .text_color(rgb(MUTED))
                                                .child(if p.scoped {
                                                    h.kind.clone()
                                                } else {
                                                    format!("{} {}", h.source, h.version)
                                                }),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.error = this
                                                .session
                                                .open(hit.clone())
                                                .err()
                                                .map(|e| e.to_string());
                                            if this.error.is_none() {
                                                this.switch(super::Screen::Reader);
                                            }
                                            cx.notify();
                                        }));
                                    // Keep one scroll child per result so arrow navigation
                                    // doesn't need to count section labels.
                                    let label = match i {
                                        0 if p.recent_count > 0 => Some("Recent"),
                                        n if n > 0 && n == p.recent_count => Some("Symbols"),
                                        _ => None,
                                    };
                                    div()
                                        .when_some(label, |d, label| {
                                            d.child(
                                                div()
                                                    .px_2()
                                                    .pt_1()
                                                    .pb_0p5()
                                                    .text_xs()
                                                    .text_color(rgb(MUTED))
                                                    .child(label),
                                            )
                                        })
                                        .child(row)
                                })),
                        )
                    })
                    .child(
                        div()
                            .mt_1()
                            .px_2()
                            .h(px(30.))
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(keycap("↑ ↓"))
                                    .child("Select")
                                    .child(keycap("↵"))
                                    .child("Open"),
                            )
                            .when(p.scoped, |d| {
                                d.child(
                                    div()
                                        .id("widen")
                                        .debug_selector(|| "widen".into())
                                        .cursor_pointer()
                                        .text_color(rgb(BLUE))
                                        .child("All docs →")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.scope(false, cx)),
                                        ),
                                )
                            }),
                    ),
            )
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    #[gpui::test]
    async fn sidebar_filter_modes_and_keyboard(cx: &mut gpui::TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, cx| {
                    crate::open_reader(quickref::Session::book_fixture().unwrap(), w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        let click = |cx: &mut gpui::VisualTestContext, label: &'static str| {
            let point = cx.debug_bounds(label).expect(label).center();
            cx.simulate_click(point, Default::default());
            cx.run_until_parked();
        };
        click(&mut cx, "Collapse all");
        assert!(cx.debug_bounds("book-chapter-1").is_none());
        click(&mut cx, "Reveal current");
        assert!(cx.debug_bounds("book-chapter-2").is_some());
        click(&mut cx, "Symbols");
        assert!(cx.debug_bounds("outline-1").is_some());
        assert!(cx.debug_bounds("book-chapter-2").is_none());
        click(&mut cx, "Contents");
        cx.simulate_keystrokes("home left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("book-chapter-1").is_none());
        cx.simulate_keystrokes("right down right");
        cx.run_until_parked();
        assert!(cx.debug_bounds("book-chapter-2").is_some());
        cx.simulate_keystrokes("f6 t r e e");
        cx.run_until_parked();
        assert!(cx.debug_bounds("book-chapter-0").is_some());
        assert!(cx.debug_bounds("book-chapter-1").is_none());
        assert!(cx.debug_bounds("book-chapter-3").is_some());
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.as_ref().unwrap().blocks[0].text, "Trees")
        });
    }

    #[gpui::test]
    async fn book_disclosure_is_separate_from_chapter_navigation(cx: &mut gpui::TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, cx| {
                    crate::open_reader(quickref::Session::book_fixture().unwrap(), w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        let toggle = cx.debug_bounds("book-toggle-1").unwrap().center();
        assert!(cx.debug_bounds("book-chapter-2").is_some());
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("book-chapter-2").is_none());
        assert!(cx.debug_bounds("outline-1").is_none());
        view.read_with(&cx, |r, _| assert!(!r.session.can_go_back()));
        let trees = cx.debug_bounds("book-chapter-3").unwrap().center();
        cx.simulate_click(trees, Default::default());
        cx.run_until_parked();
        view.read_with(&cx, |r, _| {
            let page = r.session.current.as_ref().unwrap();
            assert_eq!(page.blocks[0].text, "Trees");
            assert!(r.session.can_go_back());
        });
    }
}
