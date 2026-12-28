//! One virtual list for the publisher hierarchy and the page symbol index.
use super::*;
use gpui_base::input::{self, Input, InputEvent, InputState};
use quickref::{Page, book::Row};
use std::rc::{Rc, Weak};

pub(crate) struct Sidebar {
    input: Entity<InputState>,
    focus: FocusHandle,
    scroll: ListState,
    rows: Vec<Row>,
    page: Option<Weak<[quickref::Block]>>,
    tree_key: Option<(usize, u64)>,
    pub(crate) active: Option<usize>,
    cursor: usize,
    query: String,
    reveal: bool,
}

fn top(page: &Page) -> usize {
    let top = page.scroll.logical_scroll_top().item_ix;
    // GPUI pulls up the last blocks if the destination can't fill the viewport.
    if top < page.target
        && page.scroll.is_scrolled_to_end() != Some(false)
        && page
            .scroll
            .bounds_for_item(page.target)
            .is_some_and(|b| b.top() < page.scroll.viewport_bounds().bottom())
    {
        page.target
    } else {
        top
    }
}

impl Sidebar {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter…"));
        cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.sidebar.query = input.read(cx).value().trim().to_lowercase();
                this.sidebar.reveal = true;
                cx.notify();
            }
        })
        .detach();
        Self {
            input,
            focus: cx.focus_handle(),
            scroll: ListState::new(0, ListAlignment::Top, px(100.)),
            rows: vec![],
            page: None,
            tree_key: None,
            active: None,
            cursor: 0,
            query: String::new(),
            reveal: false,
        }
    }
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Reader>) {
        self.query.clear();
        self.reveal = true;
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
    }
    fn ensure_visible(&self, i: usize) {
        if let Some(b) = self.scroll.bounds_for_item(i) {
            let viewport = self.scroll.viewport_bounds();
            if b.top() < viewport.top() || b.bottom() > viewport.bottom() {
                self.scroll.scroll_to_reveal_item(i);
            }
        } else {
            // Unmeasured variable-height rows have no pixel offset yet.
            self.scroll.scroll_to(ListOffset {
                item_ix: i.saturating_sub(8),
                ..Default::default()
            });
        }
    }
}

impl Reader {
    pub(crate) fn prepare_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.session.current.as_ref() else {
            return;
        };
        let s = &mut self.sidebar;
        let identity = Rc::downgrade(&page.blocks);
        let changed = !s.page.as_ref().is_some_and(|p| p.ptr_eq(&identity));
        if changed {
            s.page = Some(identity);
            if !s.query.is_empty() {
                s.clear(window, cx);
            }
        }
        let top = top(page);
        let (rows, selected) = if let Some(book) = &page.book
            && !book.symbols()
        {
            // Cursor moves, hover, caret blinks and pixel scrolls within a block
            // don't invalidate the flattened tree. Edits to the filter set `reveal`.
            let key = (top, book.revision());
            if !changed && !s.reveal && s.tree_key == Some(key) {
                return;
            }
            s.tree_key = Some(key);
            book.rows(page, top, &s.query)
        } else {
            s.tree_key = None;
            let rows = page
                .outline
                .iter()
                .enumerate()
                .filter(|(_, h)| {
                    (s.query.is_empty() || h.name.to_lowercase().contains(&s.query))
                        && self
                            .find
                            .as_ref()
                            .and_then(|f| f.pattern.as_ref())
                            .is_none_or(|p| p.is_match(&h.name))
                })
                .map(|(i, _)| Row::Symbol(i, None))
                .collect();
            (rows, page.active_row(top).map(|i| Row::Symbol(i, None)))
        };
        let active = selected.and_then(|r| rows.iter().position(|v| *v == r));
        if changed || rows != s.rows {
            let old = s.scroll.logical_scroll_top();
            s.scroll.reset(rows.len());
            if !changed && old.item_ix < rows.len() {
                s.scroll.scroll_to(old);
            }
            s.rows = rows;
            s.cursor = s.cursor.min(s.rows.len().saturating_sub(1));
        }
        let force = std::mem::take(&mut s.reveal);
        if force && !s.query.is_empty() {
            // Retained ancestors provide context, not the default Enter target.
            s.cursor = s
                .rows
                .iter()
                .position(|row| match *row {
                    Row::Chapter(i) => page
                        .book
                        .as_ref()
                        .unwrap()
                        .chapter(i)
                        .title
                        .to_lowercase()
                        .contains(&s.query),
                    Row::Symbol(..) => true,
                })
                .unwrap_or(0);
            s.scroll.scroll_to(ListOffset {
                item_ix: s.cursor.saturating_sub(5),
                ..Default::default()
            });
        } else if (force || changed || (active != s.active && !s.focus.is_focused(window)))
            && s.query.is_empty()
        {
            s.cursor = active.unwrap_or(0);
            if !s.rows.is_empty() {
                s.ensure_visible(s.cursor);
            }
        }
        s.active = active;
    }

    fn activate_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.session.current else {
            return;
        };
        let result = match row {
            Row::Chapter(i) => self.session.open_chapter(i),
            Row::Symbol(i, _) if page.section_outline => {
                if let Some(item_ix) = page.outline_blocks[i] {
                    page.scroll.scroll_to(ListOffset {
                        item_ix,
                        ..Default::default()
                    });
                }
                Ok(())
            }
            Row::Symbol(i, _) => self.session.open(page.outline[i].clone()),
        };
        self.error = result.err().map(|e| e.to_string());
        window.focus(&self.sidebar.focus, cx);
        cx.notify();
    }

    pub(crate) fn sidebar_key(
        &mut self,
        k: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let s = &mut self.sidebar;
        if k.key == "f6" {
            s.input.update(cx, |v, cx| {
                v.focus(window, cx);
                v.select_all(window, cx)
            });
            return true;
        }
        if !s.focus.is_focused(window)
            || k.modifiers.control
            || k.modifiers.platform
            || k.modifiers.alt
        {
            return false;
        }
        if k.key == "escape" {
            s.clear(window, cx);
            window.focus(&self.focus, cx);
            return true;
        }
        let Some(&row) = s.rows.get(s.cursor) else {
            return false;
        };
        let book = self.session.current.as_ref().and_then(|p| p.book.as_ref());
        match k.key.as_str() {
            "up" => s.cursor = s.cursor.saturating_sub(1),
            "down" => s.cursor = (s.cursor + 1).min(s.rows.len() - 1),
            "home" => s.cursor = 0,
            "end" => s.cursor = s.rows.len() - 1,
            "enter" | "space" => {
                self.activate_row(row, window, cx);
                return true;
            }
            "left" | "right" => {
                let Some(book) = book else { return false };
                let right = k.key == "right";
                let parent = |r: Row| match r {
                    Row::Chapter(i) => book.chapter(i).parent,
                    Row::Symbol(_, p) => p,
                };
                if let Row::Chapter(i) = row
                    && book.branch(i)
                    && s.query.is_empty()
                    && book.chapter(i).expanded() != right
                {
                    book.toggle(i);
                } else if right {
                    if let Some(next) = s.rows.get(s.cursor + 1)
                        && parent(*next).map(Row::Chapter) == Some(row)
                    {
                        s.cursor += 1;
                    }
                } else if let Some(p) = parent(row)
                    && let Some(i) = s.rows.iter().position(|r| *r == Row::Chapter(p))
                {
                    s.cursor = i;
                }
            }
            _ => return false,
        }
        s.ensure_visible(s.cursor);
        true
    }

    fn tree_row(&self, index: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(page) = &self.session.current else {
            return div().into_any_element();
        };
        let s = &self.sidebar;
        let row = s.rows[index];
        let active = s.active == Some(index);
        let focused = (s.focus.is_focused(window)
            || (!s.query.is_empty() && s.input.focus_handle(cx).is_focused(window)))
            && s.cursor == index;
        let line = div()
            .flex()
            .items_center()
            .w_full()
            .min_h(px(29.))
            .py(px(4.))
            .pr_1()
            .rounded_sm()
            .border_l_2()
            .border_color(rgb(if active { BLUE } else { SIDEBAR }))
            .when(active, |d| d.bg(rgb(ACTIVE)))
            .when(!active, |d| d.hover(|d| d.bg(rgb(PANEL))))
            .when(focused, |d| d.border_1().border_color(rgb(BLUE)));
        let click = cx.listener(move |this, _: &ClickEvent, w, cx| {
            this.sidebar.cursor = index;
            this.activate_row(row, w, cx);
        });
        let indent = |depth: usize| px(2. + (depth.min(7) * 14) as f32);
        match row {
            Row::Chapter(i) => {
                let book = page.book.as_ref().unwrap();
                let c = book.chapter(i);
                let disclosure = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(21.))
                    .id(("book-toggle", i))
                    .when(book.branch(i) && s.query.is_empty(), |d| {
                        d.debug_selector(|| format!("book-toggle-{i}"))
                            .cursor_pointer()
                            .rounded_sm()
                            .hover(|d| d.bg(rgb(RULE)))
                            .child(if c.expanded() {
                                icon!("M4 6L8 10L12 6")
                            } else {
                                icon!("M6 4L10 8L6 12")
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if let Some(book) =
                                    this.session.current.as_ref().and_then(|p| p.book.as_ref())
                                {
                                    book.toggle(i);
                                }
                                this.sidebar.cursor = index;
                                w.focus(&this.sidebar.focus, cx);
                                cx.notify();
                            }))
                    });
                line.pl(indent(c.depth))
                    .child(disclosure)
                    .child(
                        div()
                            .id(("book-chapter", i))
                            .debug_selector(|| format!("book-chapter-{i}"))
                            .cursor_pointer()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .line_clamp(2)
                            .text_ellipsis()
                            .overflow_hidden()
                            .when(c.depth == 0 || active || c.group(), |d| {
                                d.font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(c.depth > 1 && !active, |d| d.text_color(rgb(MUTED)))
                            .tooltip(hint(c.title.clone()))
                            .child(c.title.clone())
                            .on_click(click),
                    )
                    .into_any_element()
            }
            Row::Symbol(i, parent) => {
                let hit = &page.outline[i];
                let view = cx.weak_entity();
                let reference = quickref::Reference::Symbol(hit.clone());
                let fallback = hit.name.clone();
                let section = page.section_outline;
                let line = line
                    .id(("outline", i))
                    .debug_selector(|| format!("outline-{i}"))
                    .cursor_pointer()
                    .on_click(click)
                    .tooltip(move |w, cx| {
                        if !section
                            && let Some(view) = view.upgrade()
                            && let reader = view.read(cx)
                            && let Some(p) = reader.session.preview(&reference)
                        {
                            return preview_hint(p, reader.fonts.families(), cx);
                        }
                        hint(fallback.clone())(w, cx)
                    });
                if let Some(parent) = parent {
                    line.pl(indent(
                        page.book.as_ref().unwrap().chapter(parent).depth + 1,
                    ))
                    .child(
                        div()
                            .w(px(21.))
                            .flex_none()
                            .text_center()
                            .text_color(rgb(BLUE))
                            .child("·"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .line_clamp(2)
                            .text_ellipsis()
                            .overflow_hidden()
                            .child(hit.name.clone()),
                    )
                    .into_any_element()
                } else {
                    line.pl_2().child(symbol(hit, &[])).into_any_element()
                }
            }
        }
    }

    pub(super) fn sidebar_view(&self, page: &Page, cx: &mut Context<Self>) -> Div {
        let s = &self.sidebar;
        let symbols = page.book.as_ref().is_none_or(|b| b.symbols());
        let tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .my_1()
            .text_size(px(13.))
            .children(
                [("Contents", false), ("Symbols", true)]
                    .into_iter()
                    .filter(|(_, v)| *v || page.book.is_some())
                    .map(|(label, value)| {
                        div()
                            .id(label)
                            .debug_selector(move || label.into())
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .text_color(rgb(if symbols == value { TEXT } else { MUTED }))
                            .when(symbols == value, |d| d.bg(rgb(PANEL)))
                            .hover(|d| d.bg(rgb(RULE)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if let Some(book) =
                                    this.session.current.as_ref().and_then(|p| p.book.as_ref())
                                {
                                    book.set_symbols(value);
                                }
                                this.sidebar.clear(w, cx);
                                this.sidebar.reveal = true;
                                w.focus(&this.sidebar.focus, cx);
                                cx.notify();
                            }))
                    }),
            )
            .child(div().flex_1())
            .when(symbols, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(s.rows.len().to_string()),
                )
            });
        let controls = div()
            .flex()
            .items_center()
            .gap_1()
            .mb_1()
            .child(
                div()
                    .id("filter")
                    .debug_selector(|| "filter".into())
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .px_1()
                    .h(px(28.))
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(RULE))
                    .rounded_md()
                    .child(icon!("M11 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0m-1 3 4 4"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .child(Input::new(&s.input)),
                    )
                    .when(!s.query.is_empty(), |d| {
                        d.child(
                            div()
                                .id("clear-filter")
                                .cursor_pointer()
                                .child("×")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.sidebar.clear(w, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .capture_action(cx.listener(|this, _: &input::Escape, w, cx| {
                        this.sidebar.clear(w, cx);
                        w.focus(&this.focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .capture_action(cx.listener(|this, _: &input::MoveDown, w, cx| {
                        w.focus(&this.sidebar.focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .capture_action(cx.listener(|this, _: &input::Enter, w, cx| {
                        if let Some(&row) = this.sidebar.rows.get(this.sidebar.cursor) {
                            this.activate_row(row, w, cx);
                        }
                        cx.stop_propagation();
                    })),
            )
            .children(
                [
                    (
                        "Reveal current",
                        icon!("M13 8a5 5 0 1 1-10 0 5 5 0 0 1 10 0M8 1v4m0 6v4M1 8h4m6 0h4"),
                    ),
                    ("Collapse all", icon!("M4 2l4 4 4-4M4 14l4-4 4 4")),
                ]
                .into_iter()
                .take(if symbols { 1 } else { 2 })
                .enumerate()
                .map(|(i, (label, icon))| {
                    div()
                        .id(label)
                        .debug_selector(move || label.into())
                        .size(px(25.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(RULE)))
                        .tooltip(hint(label))
                        .child(icon)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.sidebar.clear(w, cx);
                            if let Some(page) = &this.session.current
                                && let Some(book) = &page.book
                                && !book.symbols()
                            {
                                if i == 0 {
                                    book.reveal(top(page), true);
                                } else {
                                    book.collapse();
                                }
                            }
                            this.sidebar.reveal = true;
                            w.focus(&this.sidebar.focus, cx);
                            cx.notify();
                        }))
                }),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(tabs)
            .child(controls)
            .child(
                div()
                    .track_focus(&s.focus)
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when_else(
                        s.rows.is_empty(),
                        |d| {
                            d.child(div().p_2().text_xs().text_color(rgb(MUTED)).child(
                                if s.query.is_empty() {
                                    "No symbols on this page"
                                } else {
                                    "No matches"
                                },
                            ))
                        },
                        |d| {
                            d.child(
                                list(
                                    s.scroll.clone(),
                                    cx.processor(|this, i, w, cx| this.tree_row(i, w, cx)),
                                )
                                .size_full(),
                            )
                        },
                    ),
            )
    }
}
