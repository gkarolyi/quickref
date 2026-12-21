use super::theme::rgb;
use super::{Reader, theme::*};
use gpui::{prelude::*, *};
use quickref_core::Hit;

pub(super) const BAR_HEIGHT: f32 = 52.;

fn keycap(text: &'static str) -> Div {
    div()
        .px_1()
        .rounded_sm()
        .bg(rgb(PANEL))
        .text_xs()
        .text_color(rgb(MUTED))
        .child(text)
}

fn field_width() -> Div {
    div().w_full().max_w(px(490.))
}

fn symbol(hit: &Hit, ranges: &[std::ops::Range<usize>]) -> Div {
    let glyph = match hit.kind.to_ascii_lowercase().as_str() {
        "function" | "method" => "ƒ",
        "class" | "type" => "T",
        _ => "·",
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .font_family(MONO)
        .text_sm()
        .child(div().text_color(rgb(CYAN)).child(glyph))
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
        let query = self
            .session
            .picker
            .as_ref()
            .map(|p| p.query.clone())
            .unwrap_or_default();
        self.error = self
            .session
            .search(scoped, query)
            .err()
            .map(|e| e.to_string());
        cx.notify();
    }

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let picker = self.session.picker.as_ref();
        let reading = self.library.screen == super::Screen::Reader;
        div()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .px(self.search_gutter())
            .flex_none()
            .h(px(BAR_HEIGHT))
            .bg(rgb(PANEL))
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
                    .children(
                        [("outline-toggle", "◫"), ("back", "‹"), ("forward", "›")]
                            .into_iter()
                            .map(|(id, label)| {
                                let enabled = match id {
                                    "back" => self.session.can_go_back(),
                                    "forward" => self.session.can_go_forward(),
                                    _ => reading && self.session.current.is_some(),
                                };
                                div()
                                    .id(id)
                                    .debug_selector(|| id.into())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(28.))
                                    .rounded_md()
                                    .text_xl()
                                    .text_color(rgb(if enabled { TEXT } else { MUTED }))
                                    .child(label)
                                    .when(enabled, |d| {
                                        d.cursor_pointer().hover(|d| d.bg(rgb(ACTIVE))).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                match id {
                                                    "back" => this.history(false),
                                                    "forward" => this.history(true),
                                                    _ => this.show_outline = !this.show_outline,
                                                }
                                                cx.notify();
                                            }),
                                        )
                                    })
                            }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right(px(16.))
                    .id("library")
                    .debug_selector(|| "library".into())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .cursor_pointer()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .text_color(rgb(BLUE))
                    .hover(|d| d.bg(rgb(ACTIVE)))
                    .child(if reading { "Settings" } else { "← Reader" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch(if reading {
                            super::Screen::Installed
                        } else {
                            super::Screen::Reader
                        });
                        cx.notify();
                    })),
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
                    .h(px(34.))
                    .rounded_md()
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(if picker.is_some() { BLUE } else { RULE }))
                    .child(div().text_color(rgb(MUTED)).child("⌕"))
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
                                    "All docs".into()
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
                                d.truncate()
                                    .text_color(rgb(MUTED))
                                    .child("Search all documentation")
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

    pub(super) fn outline(&self, page: &quickref_gpui::Page, cx: &mut Context<Self>) -> Div {
        let rows: Vec<_> = page
            .outline
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                self.find
                    .as_ref()
                    .and_then(|f| f.pattern.as_ref())
                    .is_none_or(|p| p.is_match(&h.name))
            })
            .map(|(i, _)| i)
            .collect();
        div()
            .flex()
            .flex_col()
            .w(px(238.))
            .flex_none()
            .p_2()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .id("source")
                    .debug_selector(|| "source".into())
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(PANEL)))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(52.))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(page.hit.source.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(page.hit.version.clone()),
                    )
                    .child(div().text_color(rgb(BLUE)).child("⌄"))
                    .on_click(cx.listener(|this, _, _, cx| this.scope(true, cx))),
            )
            .child(
                div()
                    .mt_4()
                    .mb_2()
                    .px_2()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("ON THIS PAGE"),
            )
            .child(
                uniform_list(
                    "outline-list",
                    rows.len(),
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        let Some(page) = &this.session.current else {
                            return Vec::new();
                        };
                        rows[range]
                            .iter()
                            .map(|&i| {
                                let h = &page.outline[i];
                                let hit = h.clone();
                                let active = page.indexed && hit.id == page.hit.id;
                                div()
                                    .id(("outline", i))
                                    .debug_selector(|| format!("outline-{i}"))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .pl_2()
                                    .h(px(32.))
                                    .rounded_sm()
                                    .border_l_2()
                                    .border_color(rgb(if active { BLUE } else { SIDEBAR }))
                                    .when(active, |d| d.bg(rgb(ACTIVE)))
                                    .when(!active, |d| d.hover(|d| d.bg(rgb(PANEL))))
                                    .child(symbol(h, &[]))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.error = this
                                            .session
                                            .open(hit.clone())
                                            .err()
                                            .map(|e| e.to_string());
                                        cx.notify();
                                    }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0(),
            )
            .child(
                div()
                    .id("find-page")
                    .cursor_pointer()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .p_2()
                    .hover(|d| d.bg(rgb(ACTIVE)))
                    .child("Find on page")
                    .on_click(cx.listener(|this, _, window, cx| this.start_find(cx, window))),
            )
            .child(
                div()
                    .id("jump")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.scope(true, cx)))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .p_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_sm()
                    .child("Jump to symbol")
                    .child(keycap(SYMBOL_KEY)),
            )
    }

    pub(super) fn dropdown(&self, cx: &mut Context<Self>) -> Div {
        let p = self
            .session
            .picker
            .as_ref()
            .expect("dropdown only when open");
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
                    .when_some(self.session.suggested_scope(), |d, s| {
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
                                .child(format!("Search in {} {}", s.name, s.version))
                                .child(keycap("Tab"))
                                .on_click(cx.listener(|this, _, _, cx| this.accept_scope(cx))),
                        )
                    })
                    .when(p.results.is_empty(), |d| {
                        d.child(
                            div()
                                .p_3()
                                .text_sm()
                                .child(if self.session.sources.is_empty() {
                                    "No documentation installed"
                                } else {
                                    "No matching symbols"
                                }),
                        )
                    })
                    .child(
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
                                    .justify_between()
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
                            .child("↑ ↓  Select     ↵  Open")
                            .when(p.scoped, |d| {
                                d.child(
                                    div()
                                        .id("widen")
                                        .debug_selector(|| "widen".into())
                                        .cursor_pointer()
                                        .text_color(rgb(BLUE))
                                        .child("Search all docs →")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.scope(false, cx)),
                                        ),
                                )
                            }),
                    ),
            )
    }
}
