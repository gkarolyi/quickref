use super::theme::rgb;
use super::{Reader, theme::*};
use gpui::{prelude::*, *};
use gpui_base::input::{Input, InputEvent, InputState};
use quickref_gpui::Page;
use regex::Regex;
use std::ops::Range;

#[derive(Default, Clone)]
pub(super) struct Find {
    pub page: String,
    pub pattern: Option<Regex>,
    hits: std::rc::Rc<[(usize, Range<usize>)]>,
    pub pending: std::rc::Rc<std::cell::Cell<Option<(usize, usize)>>>,
    pub selected: usize,
}

impl Find {
    fn update(&mut self, query: &str, page: &Page) {
        self.selected = 0;
        self.hits = Default::default();
        self.pending.set(None);
        self.pattern = None;
        if query.is_empty() || query.len() > 4096 {
            return;
        }
        let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        self.hits = page
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(i, b)| pattern.find_iter(&b.text).map(move |m| (i, m.range())))
            .take(10000)
            .collect();
        self.pattern = Some(pattern);
        self.reveal(page);
    }
    fn reveal(&self, page: &Page) {
        if let Some((block, range)) = self.hits.get(self.selected) {
            self.pending.set(Some((*block, range.start)));
            page.scroll.scroll_to(ListOffset {
                item_ix: *block,
                offset_in_item: px(0.),
            });
        }
    }
    pub fn advance(&mut self, reverse: bool, page: &Page) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.selected = if reverse {
            (self.selected + n - 1) % n
        } else {
            (self.selected + 1) % n
        };
        self.reveal(page);
    }
    pub fn marks(&self, index: usize) -> Vec<(Range<usize>, HighlightStyle)> {
        let start = self.hits.partition_point(|(i, _)| *i < index);
        self.hits[start..]
            .iter()
            .take_while(|(i, _)| *i == index)
            .enumerate()
            .map(|(offset, (_, range))| {
                (
                    range.clone(),
                    HighlightStyle {
                        background_color: Some(
                            rgb(if start + offset == self.selected {
                                ORANGE
                            } else {
                                ACTIVE
                            })
                            .into(),
                        ),
                        color: Some(
                            rgb(if start + offset == self.selected {
                                BG
                            } else {
                                TEXT
                            })
                            .into(),
                        ),
                        ..Default::default()
                    },
                )
            })
            .collect()
    }
}

impl Reader {
    pub(super) fn start_find(&mut self, cx: &mut Context<Self>, window: &mut Window) {
        let Some(id) = self
            .session
            .current
            .as_ref()
            .map(|page| page.hit.id.clone())
        else {
            return;
        };
        self.session.cancel();
        self.editing = false;
        if self.find.is_none() {
            self.find = Some(Find {
                page: id,
                ..Default::default()
            });
            self.find_input
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.find_input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }
    pub(super) fn stop_find(&mut self) {
        if self.find.take().is_some() {
            self.library.reset_focus = true;
        }
    }
    pub(super) fn make_find_input(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find on this page"));
        cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            let (Some(find), Some(page)) = (&mut this.find, &this.session.current) else {
                return;
            };
            match event {
                InputEvent::Change => find.update(input.read(cx).value().as_ref(), page),
                InputEvent::PressEnter { shift, .. } => find.advance(*shift, page),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        input
    }
    pub(super) fn find_field(&self, find: &Find, cx: &mut Context<Self>) -> impl IntoElement {
        let count = find.hits.len();
        div()
            .w_full()
            .max_w(px(490.))
            .h(px(34.))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(BLUE))
            .bg(rgb(BG))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .child(Input::new(&self.find_input)),
            )
            .child(div().text_xs().text_color(rgb(MUTED)).child(if count == 0 {
                "0 matches".to_string()
            } else {
                format!("{} / {count}", find.selected + 1)
            }))
            .children(
                [("previous", "↑"), ("next", "↓"), ("close-find", "×")]
                    .into_iter()
                    .map(|(id, glyph)| {
                        div()
                            .id(id)
                            .debug_selector(|| id.into())
                            .cursor_pointer()
                            .px_1()
                            .rounded_sm()
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .child(glyph)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if id == "close-find" {
                                    this.stop_find();
                                } else if let (Some(find), Some(page)) =
                                    (&mut this.find, &this.session.current)
                                {
                                    find.advance(id == "previous", page);
                                }
                                cx.notify();
                            }))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn literal_matches_and_wraparound() {
        let session = quickref_gpui::Session::fixtures().unwrap();
        let mut find = super::Find::default();
        let page = session.current.as_ref().unwrap();
        find.update("Vec2(", page);
        assert_eq!(find.hits.len(), 2);
        find.advance(true, page);
        assert_eq!(find.selected, 1);
        find.update("π", page);
        let (index, range) = &find.hits[0];
        assert_eq!(&page.blocks[*index].text[range.clone()], "π");
        find.update("", page);
        assert!(find.pattern.is_none());
    }
}
