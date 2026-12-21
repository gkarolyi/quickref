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

fn symbol(hit: &Hit) -> Div {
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
        .child(div().truncate().child(hit.name.clone()))
}

impl Reader {
    fn back_left(&self) -> f32 {
        if self.unified_titlebar { 88. } else { 12. }
    }

    // Equal gutters keep search and the overlay centered on the whole window.
    fn search_gutter(&self) -> Pixels {
        px(self.back_left() + 68.)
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
        let hit = &self.session.current.hit;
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
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .id("back")
                    .debug_selector(|| "back".into())
                    .text_sm()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .text_color(rgb(RULE))
                    .when(self.session.can_go_back(), |d| {
                        d.cursor_pointer()
                            .text_color(rgb(TEXT))
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.session.back();
                                cx.notify();
                            }))
                    })
                    .child("‹ Back"),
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
                                .child(if p.scoped {
                                    format!("{} {}", hit.source, hit.version)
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

    pub(super) fn outline(&self, cx: &mut Context<Self>) -> Div {
        let page = &self.session.current;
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
            .children(page.outline.iter().enumerate().map(|(i, h)| {
                let hit = h.clone();
                let active = hit.id == page.hit.id;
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
                    .child(symbol(h))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.error = this.session.open(hit.clone()).err().map(|e| e.to_string());
                        cx.notify();
                    }))
            }))
            .child(div().flex_1())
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
                    .when(p.results.is_empty(), |d| {
                        d.child(div().p_3().text_sm().child("No matching symbols"))
                    })
                    .children(p.results.iter().enumerate().map(|(i, h)| {
                        let hit = h.clone();
                        let active = i == p.selected;
                        div()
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
                            .child(symbol(h))
                            .when(!p.scoped, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(MUTED))
                                        .child(format!("{} {}", h.source, h.version)),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.error =
                                    this.session.open(hit.clone()).err().map(|e| e.to_string());
                                cx.notify();
                            }))
                    }))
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
