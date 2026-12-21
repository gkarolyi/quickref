use super::theme::*;
use gpui::{prelude::*, *};
use gpui_base::text::{TextView, TextViewStyle};
use quickref_gpui::{Block, Page};

use super::theme::rgb;
// The passive core strips class names. Use conservative token colors without
// guessing a language or changing the copied source.
fn highlights(code: &str) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    static TOKENS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"//[^\n]*|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|\b(?:let|mut|const|fn|def|pub|struct|class|function|import|from|return|if|else|for|in|async|await|var|true|false)\b|\b[A-Z]\w*|\b\d+(?:\.\d+)?\b|\b[a-z_]\w*\("#).unwrap()
    });
    TOKENS
        .find_iter(code)
        .map(|m| {
            let mut range = m.range();
            let color = match m.as_str().as_bytes()[0] {
                b'/' => MUTED,
                b'"' | b'\'' => GREEN,
                b'0'..=b'9' => ORANGE,
                b'A'..=b'Z' => CYAN,
                _ if m.as_str().ends_with('(') => {
                    range.end -= 1;
                    BLUE
                }
                _ => VIOLET,
            };
            (
                range,
                HighlightStyle {
                    color: Some(rgb(color).into()),
                    ..Default::default()
                },
            )
        })
        .collect()
}

pub fn article(
    page: &Page,
    find: Option<&super::find::Find>,
    view: WeakEntity<super::Reader>,
) -> impl IntoElement {
    let references = page.references.clone();
    let blocks = page.blocks.clone();
    let target = page.target;
    let attribution = page.attribution.clone();
    let find = find.cloned();
    let scroll = page.scroll.clone();
    let style = TextViewStyle::default()
        .with_dark(true)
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
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .px_8()
        .pb_6()
        .child(
            div()
                .py_4()
                .flex_none()
                .text_sm()
                .text_color(rgb(MUTED))
                .truncate()
                .child(format!(
                    "{} {}   /   {}",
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
                if let Some(links) = references.get(&i)
                    && find.as_ref().is_none_or(|f| f.pattern.is_none())
                {
                    let view = view.clone();
                    let (ranges, hits): (Vec<_>, Vec<_>) = links.iter().cloned().unzip();
                    let mut spans = if b.tag == "pre" {
                        highlights(&b.text)
                    } else {
                        vec![]
                    };
                    spans.retain(|(r, _)| {
                        let next = ranges.partition_point(|m| m.end <= r.start);
                        ranges.get(next).is_none_or(|m| m.start >= r.end)
                    });
                    spans.extend(ranges.iter().cloned().map(|r| {
                        (
                            r,
                            HighlightStyle {
                                color: Some(rgb(BLUE).into()),
                                underline: Some(UnderlineStyle {
                                    thickness: px(1.),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            },
                        )
                    }));
                    spans.sort_by_key(|(r, _)| r.start);
                    let text = StyledText::new(b.text.clone()).with_highlights(spans);
                    let link = InteractiveText::new(("reference", i), text).on_click(
                        ranges,
                        move |ix, _, cx| {
                            let _ = view.update(cx, |reader, cx| {
                                reader.error = reader
                                    .session
                                    .open(hits[ix].clone())
                                    .err()
                                    .map(|e| e.to_string());
                                cx.notify();
                            });
                        },
                    );
                    return div()
                        .w_full()
                        .pb_4()
                        .child(
                            div()
                                .id(("linked", i))
                                .debug_selector(|| format!("linked-{i}"))
                                .when(i == target, |d| {
                                    d.border_l_2().border_color(rgb(BLUE)).pl_3()
                                })
                                .when(b.tag == "pre", |d| {
                                    let code = b.text.clone();
                                    d.font_family(MONO).p_3().bg(rgb(PANEL)).child(
                                        div()
                                            .id(("copy", i))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child("Copy")
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    code.clone(),
                                                ))
                                            }),
                                    )
                                })
                                .child(link),
                        )
                        .into_any_element();
                }
                div()
                    .w_full()
                    .pb_4()
                    .child(render_block(
                        i,
                        b,
                        i == target,
                        &style,
                        find.as_ref(),
                        &scroll,
                        view.clone(),
                    ))
                    .into_any_element()
            })
            .flex_1()
            .min_h_0()
            .w_full(),
        )
}

fn render_block(
    i: usize,
    b: &Block,
    active: bool,
    style: &TextViewStyle,
    find: Option<&super::find::Find>,
    scroll: &ListState,
    view: WeakEntity<super::Reader>,
) -> Div {
    let marks = find.map(|f| f.marks(i)).unwrap_or_default();
    let marked = !marks.is_empty();
    let text = || StyledText::new(b.text.clone()).with_highlights(marks.clone());
    let pattern = find.and_then(|f| f.pattern.clone());
    let block = div()
        .w_full()
        .when(active, |d| d.border_l_2().border_color(rgb(BLUE)).pl_3());
    // TextView has no HTML range reveal API. Measure the same styled text we
    // paint, including soft wraps, then adjust the list once after layout.
    if marked && (b.text.lines().count() > 6 || b.text.len() > 400) && !b.html.contains("<img") {
        let content = text();
        let layout = content.layout().clone();
        let pending = find.unwrap().pending.clone();
        let scroll = scroll.clone();
        let mut block = block;
        if b.tag == "pre" {
            let source = b.text.clone();
            block = block.font_family(MONO).bg(rgb(PANEL)).p_3().child(
                div()
                    .id(("copy", i))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("Copy")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(source.clone()))
                    }),
            );
        }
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
        "h1" | "h2" if !b.has_links => block
            .font_family(MONO)
            .font_weight(FontWeight::SEMIBOLD)
            .text_2xl()
            .child(text()),
        "h3" | "h4" | "h5" | "h6" | "dt" if !b.has_links => block
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .child(text()),
        "figcaption" if !b.has_links => block.text_sm().text_color(rgb(MUTED)).child(text()),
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
                        let mut spans = highlights(&source);
                        if marked && let Some(pattern) = &pattern {
                            let matches: Vec<_> = pattern
                                .find_iter(&source)
                                .zip(&marks)
                                .map(|(m, (_, style))| (m.range(), *style))
                                .collect();
                            spans.retain(|(r, _)| {
                                let next = matches.partition_point(|(m, _)| m.end <= r.start);
                                matches.get(next).is_none_or(|(m, _)| m.start >= r.end)
                            });
                            spans.extend(matches);
                            spans.sort_by_key(|(range, _)| range.start);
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
