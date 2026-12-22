use super::theme::*;
use gpui::{prelude::*, *};
use gpui_base::StyledExt;
use gpui_base::text::{TextView, TextViewStyle};
use quickref::{Block, Page, Reference, References};

use super::syntax::{Spans, highlights, language};
use super::theme::rgb;

fn with_matches(mut spans: Spans, matches: Spans) -> Spans {
    spans.retain(|(r, _)| {
        let next = matches.partition_point(|(m, _)| m.end <= r.start);
        matches.get(next).is_none_or(|(m, _)| m.start >= r.end)
    });
    spans.extend(matches);
    spans.sort_by_key(|(range, _)| range.start);
    spans
}

fn heading() -> StyleRefinement {
    StyleRefinement::default()
        .font_family(MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(21.))
        .line_height(px(30.))
}

fn code_style() -> StyleRefinement {
    StyleRefinement::default()
        .font_family(MONO)
        .text_size(px(13.))
        .line_height(px(21.))
}

// Reserve the same action gutter even when long signatures wrap.
fn code_panel<T: Styled + ParentElement>(block: T, i: usize, source: String) -> T {
    block
        .relative()
        .refine_style(&code_style())
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(RULE))
        .p_4()
        .pr(px(68.))
        .child(
            div()
                .absolute()
                .top_2()
                .right_2()
                .id(("copy", i))
                .debug_selector(|| format!("copy-{i}"))
                .cursor_pointer()
                .rounded_sm()
                .px_2()
                .text_xs()
                .text_color(rgb(MUTED))
                .hover(|d| d.bg(rgb(ACTIVE)))
                .child("Copy")
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(source.clone()))
                }),
        )
}

pub fn article(
    page: &Page,
    find: Option<&super::find::Find>,
    view: WeakEntity<super::Reader>,
) -> impl IntoElement {
    let default_language = page
        .source
        .name
        .split_whitespace()
        .next()
        .and_then(language)
        .or_else(|| {
            page.source
                .id
                .split(['-', '~', ':'])
                .next()
                .and_then(language)
        });
    let references = page.references.clone();
    let blocks = page.blocks.clone();
    let target = page.target;
    let attribution = page.attribution.clone();
    let find = find.cloned();
    let scroll = page.scroll.clone();
    let style = TextViewStyle::default()
        .with_dark(true)
        .with_heading(|_| heading())
        .with_code_block(code_style())
        .with_inline_code_style(code_style())
        .with_foreground(rgb(TEXT).into())
        .with_muted_foreground(rgb(MUTED).into())
        .with_link(rgb(BLUE).into())
        .with_selection(rgb(ACTIVE).into())
        .with_border(rgb(RULE).into())
        .with_code_background(rgb(PANEL).into())
        .with_inline_code(HighlightStyle {
            color: Some(rgb(CYAN).into()),
            ..Default::default()
        });
    let context = BlockContext {
        style,
        references,
        find,
        scroll: scroll.clone(),
        view,
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .px_6()
        .child(
            div()
                .py_3()
                .flex_none()
                .text_xs()
                .text_color(rgb(MUTED))
                .truncate()
                .child(format!(
                    "{} {}   ›   {}",
                    page.hit.source,
                    page.hit.version,
                    page.blocks
                        .iter()
                        .find(|b| b.tag == "h1")
                        .map_or(page.hit.kind.as_str(), |b| b.text.as_str())
                )),
        )
        .child(
            list(scroll.clone(), move |i, _, _| {
                let Some(b) = blocks.get(i) else {
                    return div()
                        .h(px(340.))
                        .pt_3()
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(attribution.clone())
                        .into_any_element();
                };
                let lang = b.language.as_deref().map_or(default_language, language);
                div()
                    .w_full()
                    .pb_3()
                    .child(render_block(i, b, lang, i == target, &context))
                    .into_any_element()
            })
            .flex_1()
            .min_h_0()
            .w_full(),
        )
}

struct BlockContext {
    style: TextViewStyle,
    references: std::rc::Rc<References>,
    find: Option<super::find::Find>,
    scroll: ListState,
    view: WeakEntity<super::Reader>,
}

fn render_block(
    i: usize,
    b: &Block,
    lang: Option<&'static str>,
    active: bool,
    context: &BlockContext,
) -> Div {
    let BlockContext {
        style,
        references,
        find,
        scroll,
        view,
    } = context;
    let find = find.as_ref();
    let view = view.clone();
    let marks = find.map(|f| f.marks(i)).unwrap_or_default();
    let marked = !marks.is_empty();
    let text = || StyledText::new(b.text.clone()).with_highlights(marks.clone());
    let pattern = find.and_then(|f| f.pattern.clone());
    let block = div()
        .w_full()
        .text_size(px(16.))
        .line_height(px(25.))
        .when(
            matches!(b.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6"),
            |d| d.refine_style(&heading()),
        )
        .when(b.tag == "dt", |d| d.font_weight(FontWeight::SEMIBOLD))
        .when(b.tag == "figcaption", |d| {
            d.text_sm().text_color(rgb(MUTED))
        })
        .when(active, |d| d.border_l_2().border_color(rgb(BLUE)).pl_3());
    // TextView has no HTML range reveal API. Measure the same styled text we
    // paint, including soft wraps, then adjust the list once after layout.
    let code = matches!(b.tag.as_str(), "pre" | "code");
    let links = references.get(&i);
    let reveal = marked && (b.text.lines().count() > 6 || b.text.len() > 400);
    if (code || links.is_some() || reveal) && !b.html.contains("<img") {
        let mut spans = if code {
            highlights(lang, &b.text)
        } else {
            vec![]
        };
        let (ranges, targets): (Vec<_>, Vec<_>) = links.into_iter().flatten().cloned().unzip();
        let link_style = HighlightStyle {
            color: Some(rgb(BLUE).into()),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        };
        spans = with_matches(
            spans,
            ranges.iter().cloned().map(|r| (r, link_style)).collect(),
        );
        let content =
            StyledText::new(b.text.clone()).with_highlights(with_matches(spans, marks.clone()));
        let layout = content.layout().clone();
        let block = block.when(code, |d| code_panel(d, i, b.text.clone()));
        let content = if ranges.is_empty() {
            content.into_any_element()
        } else {
            InteractiveText::new(("reference", i), content)
                .on_click(ranges, move |ix, _, cx| {
                    let _ = view.update(cx, |reader, cx| {
                        let result = match &targets[ix] {
                            Reference::Symbol(hit) => {
                                reader.session.open(hit.clone()).map(|_| None)
                            }
                            Reference::Url(url) => reader.session.follow_link(url),
                        };
                        match result {
                            Ok(Some(url)) => cx.open_url(&url),
                            Ok(None) => {
                                reader.stop_find();
                                reader.library.reset_focus = true;
                                reader.error = None;
                            }
                            Err(e) => reader.error = Some(e.to_string()),
                        }
                        cx.notify();
                    });
                })
                .into_any_element()
        };
        let block = block.when(links.is_some(), |d| {
            d.debug_selector(|| format!("linked-{i}"))
        });
        if !reveal {
            return block.child(content);
        }
        let pending = find.unwrap().pending.clone();
        let scroll = scroll.clone();
        return block
            .child(content)
            .on_children_prepainted(move |_, window, cx| {
                if let Some((row, index)) = pending.get()
                    && row == i
                    && let Some(pos) = layout.position_for_index(index)
                {
                    pending.set(None);
                    let offset = (pos.y - layout.bounds().origin.y - px(64.)).max(px(0.));
                    if offset > px(0.) {
                        let scroll = scroll.clone();
                        window.defer(cx, move |w, _| {
                            scroll.scroll_to(ListOffset {
                                item_ix: i,
                                offset_in_item: offset,
                            });
                            w.refresh();
                        });
                    }
                }
            });
    }
    match b.tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "dt" | "figcaption" if !b.has_links => {
            block.child(text())
        }
        "text" => block.child(text()),
        "p" if marked && !b.html.contains("<img") => block.child(text()),
        _ => block
            .when(marked && b.tag != "pre", |d| d.bg(rgb(ACTIVE)))
            .when(b.has_links, |d| {
                d.debug_selector(|| format!("html-links-{i}"))
            })
            .child(
                TextView::html(("rich", i), b.html.clone())
                    .style(style.clone())
                    .scrollable(false)
                    .selectable(true)
                    .on_link_click(move |url, event, _, cx| {
                        if !match event {
                            ClickEvent::Mouse(click) => click.up.button == MouseButton::Left,
                            ClickEvent::Keyboard(_) => true,
                            ClickEvent::Touch(click) => !click.long_press,
                        } {
                            return;
                        }
                        let _ = view.update(cx, |reader, cx| {
                            match reader.session.follow_link(url) {
                                Ok(Some(url)) => {
                                    reader.error = None;
                                    cx.open_url(&url);
                                }
                                Ok(None) => {
                                    reader.error = None;
                                    reader.stop_find();
                                    reader.library.reset_focus = true;
                                }
                                Err(e) => reader.error = Some(e.to_string()),
                            }
                            cx.notify();
                        });
                    })
                    .code_block_highlighter(move |code| {
                        let source = code.code();
                        let spans = highlights(lang, &source);
                        if marked && let Some(pattern) = &pattern {
                            let matches: Vec<_> = pattern
                                .find_iter(&source)
                                .zip(&marks)
                                .map(|(m, (_, style))| (m.range(), *style))
                                .collect();
                            return with_matches(spans, matches);
                        }
                        spans
                    })
                    .code_block_actions(move |code, _, _| {
                        let text = code.code();
                        div()
                            .id(("copy", i))
                            .debug_selector(|| format!("copy-{i}"))
                            .cursor_pointer()
                            .rounded_sm()
                            .px_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .child("Copy")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()))
                            })
                    }),
            ),
    }
}
