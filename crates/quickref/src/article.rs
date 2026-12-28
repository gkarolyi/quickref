mod book;

use super::fonts::Fonts;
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

// GPUI applies font overrides to whole highlight runs, so split runs at
// inline-code boundaries even when a find match or link crosses them.
pub(super) fn styled_prose(
    text: &str,
    spans: Spans,
    inline: &[std::ops::Range<usize>],
    code_font: &SharedString,
) -> StyledText {
    let styled = StyledText::new(text.to_owned());
    if inline.is_empty() {
        return styled.with_highlights(spans);
    }
    let mut edges: Vec<_> = spans
        .iter()
        .map(|(span, _)| span)
        .chain(inline)
        .flat_map(|range| [range.start, range.end])
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let mut spans = spans.into_iter().peekable();
    let runs = edges.windows(2).map(|edge| {
        let (start, end) = (edge[0], edge[1]);
        while spans.peek().is_some_and(|(r, _)| r.end <= start) {
            spans.next();
        }
        let style = spans
            .peek()
            .filter(|(r, _)| r.start <= start)
            .map_or_else(HighlightStyle::default, |(_, style)| *style);
        (start..end, style)
    });
    styled.with_highlights(runs).with_font_family_overrides(
        inline
            .iter()
            .cloned()
            .map(|range| (range, code_font.clone())),
    )
}

fn heading(scale: f32) -> StyleRefinement {
    StyleRefinement::default()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(21. * scale))
        .line_height(px(30. * scale))
}

fn code_style(scale: f32, family: SharedString) -> StyleRefinement {
    StyleRefinement::default()
        .font_family(family)
        .text_size(px(13. * scale))
        .line_height(px(21. * scale))
}

fn code_actions(
    i: usize,
    source: String,
    label: String,
    copied: bool,
    view: WeakEntity<super::Reader>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .line_height(px(21.))
        .text_color(rgb(MUTED))
        .child(div().max_w(px(72.)).truncate().child(label))
        .child(
            div()
                .id(("copy", i))
                .debug_selector(|| format!("copy-{i}"))
                .cursor_pointer()
                .rounded_sm()
                .px_2()
                .hover(|d| d.bg(rgb(ACTIVE)))
                .when(copied, |d| d.text_color(rgb(CYAN)))
                .child(if copied { "Copied" } else { "Copy" })
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(source.clone()));
                    let _ = view.update(cx, |reader, cx| {
                        reader.copied = reader
                            .session
                            .current
                            .as_ref()
                            .map(|p| (std::rc::Rc::downgrade(&p.blocks), i));
                        reader.copy_timer = Some(cx.spawn(async move |view, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(1500))
                                .await;
                            let _ = view.update(cx, |reader, cx| {
                                reader.copied = None;
                                cx.notify();
                            });
                        }));
                        cx.notify();
                    });
                }),
        )
}

pub fn article(
    page: &Page,
    find: Option<&super::find::Find>,
    size: i32,
    fonts: &Fonts,
    width: Pixels,
    copied: Option<usize>,
    cx: &mut Context<super::Reader>,
) -> impl IntoElement {
    let view = cx.weak_entity();
    let scale = size as f32 / 16.;
    let default_language = super::syntax::source_language(&page.source.name, &page.source.id);
    let references = page.references.clone();
    let blocks = page.blocks.clone();
    let target = page.target;
    let attribution = page.attribution.clone();
    let find = find.cloned();
    let scroll = page.scroll.clone();
    let (body_font, code_font) = fonts.families();
    let style = TextViewStyle::default()
        .with_dark(true)
        .with_heading(move |_| heading(scale))
        .with_code_block(code_style(scale, code_font.clone()))
        .with_inline_code_style(code_style(scale, code_font.clone()))
        .with_table(StyleRefinement::default().bg(rgb(PANEL)))
        .with_table_head(
            StyleRefinement::default()
                .bg(rgb(ACTIVE))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .with_table_cell(
            StyleRefinement::default()
                .px_3()
                .py_2()
                .text_size(px(15. * scale))
                .line_height(px(23. * scale)),
        )
        .with_table_row_hover(rgb(ACTIVE).into())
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
        statements: page.book.as_ref().map(|_| {
            page.outline
                .iter()
                .zip(&page.outline_blocks)
                .filter_map(|(hit, &index)| {
                    let accent = match hit.kind.as_str() {
                        "Definition" => CYAN,
                        "Lemma" | "Theorem" | "Proposition" | "Corollary" => VIOLET,
                        "Problem" => GREEN,
                        _ => return None,
                    };
                    Some((index?, accent))
                })
                .collect()
        }),
        width: (width - px(64.)).max(px(1.)),
        stack_actions: width < px(200. + 460. * scale),
        scale,
        body_font,
        code_font,
        copied,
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
        .debug_selector(|| "article-body".into())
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
        .child(ArticleList {
            blocks,
            target,
            attribution,
            default_language,
            context,
        })
}

#[derive(IntoElement)]
struct ArticleList {
    blocks: std::rc::Rc<[Block]>,
    target: usize,
    attribution: String,
    default_language: Option<&'static str>,
    context: BlockContext,
}

impl RenderOnce for ArticleList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            blocks,
            target,
            attribution,
            default_language,
            context,
        } = self;
        // Attach interactions to the page, not individual recycled list rows.
        let book = window.use_keyed_state(("book", blocks.as_ptr() as usize), cx, |_, _| {
            book::State::default()
        });
        list(context.scroll.clone(), move |i, _, cx| {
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
            let content = book::render(&book, i, b, &context, cx);
            div()
                .w_full()
                .pb_3()
                .child(render_block(i, b, lang, i == target, &context, content))
                .into_any_element()
        })
        .flex_1()
        .min_h_0()
        .w_full()
    }
}

struct BlockContext {
    statements: Option<std::collections::HashMap<usize, u32>>,
    width: Pixels,
    stack_actions: bool,
    scale: f32,
    body_font: SharedString,
    code_font: SharedString,
    copied: Option<usize>,
    style: TextViewStyle,
    references: std::rc::Rc<References>,
    find: Option<super::find::Find>,
    scroll: ListState,
    view: WeakEntity<super::Reader>,
}

impl BlockContext {
    fn rich(&self, id: impl Into<ElementId>, html: &str) -> TextView {
        let view = self.view.clone();
        TextView::html(id, quickref::math::rich(html, self.scale))
            .style(self.style.clone())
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
    }
}

fn render_block(
    i: usize,
    b: &Block,
    lang: Option<&'static str>,
    active: bool,
    context: &BlockContext,
    book: Option<AnyElement>,
) -> Div {
    let BlockContext {
        stack_actions,
        scale,
        copied,
        references,
        find,
        scroll,
        view,
        ..
    } = context;
    let find = find.as_ref();
    let view = view.clone();
    let scale = *scale;
    let copied = *copied == Some(i);
    let label = lang.or(b.language.as_deref()).unwrap_or("text").to_owned();
    let copy_view = view.clone();
    let marks = find.map(|f| f.marks(i)).unwrap_or_default();
    let marked = !marks.is_empty();
    let text = || styled_prose(&b.text, marks.clone(), &b.inline_code, &context.code_font);
    let pattern = find.and_then(|f| f.pattern.clone());
    let block = div()
        .w_full()
        .font_family(context.body_font.clone())
        .text_size(px(16. * scale))
        .line_height(px(25. * scale))
        .when(
            matches!(b.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6"),
            |d| d.refine_style(&heading(scale)),
        )
        .when(b.tag == "dt", |d| d.font_weight(FontWeight::SEMIBOLD))
        .when(b.tag == "figcaption", |d| {
            d.text_sm().text_color(rgb(MUTED))
        })
        .when_some(
            context.statements.as_ref().and_then(|s| s.get(&i)),
            |d, &accent| {
                d.bg(rgb(PANEL))
                    .border_l_2()
                    .border_color(rgb(accent))
                    .p_3()
            },
        )
        .when(active, |d| d.border_l_2().border_color(rgb(BLUE)).pl_3());
    if let Some(content) = book {
        return block.when(marked, |d| d.bg(rgb(ACTIVE))).child(content);
    }
    let rich_media = b.html.contains("<img") || b.html.contains("data-formula=");
    // TextView has no HTML range reveal API. Measure the same styled text we
    // paint, including soft wraps, then adjust the list once after layout.
    let code = matches!(b.tag.as_str(), "pre" | "code");
    let links = references.get(&i);
    let reveal = marked && (b.text.lines().count() > 6 || b.text.len() > 400);
    if (code || links.is_some() || reveal) && !rich_media {
        let mut spans = if code {
            highlights(lang, &b.text)
        } else {
            b.inline_code
                .iter()
                .cloned()
                .map(|range| {
                    (
                        range,
                        HighlightStyle {
                            color: Some(rgb(CYAN).into()),
                            ..Default::default()
                        },
                    )
                })
                .collect()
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
        let spans = with_matches(spans, marks.clone());
        let content = if code {
            StyledText::new(b.text.clone()).with_highlights(spans)
        } else {
            styled_prose(&b.text, spans, &b.inline_code, &context.code_font)
        };
        let layout = content.layout().clone();
        let block = block.when(code, |d| {
            d.relative()
                .refine_style(&code_style(scale, context.code_font.clone()))
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(RULE))
                .p_4()
                .when(*stack_actions, |d| d.pt(px(36.)))
                .when(!*stack_actions, |d| d.pr(px(160.)))
                .child(
                    code_actions(i, b.text.clone(), label, copied, copy_view)
                        .absolute()
                        .top_2()
                        .right_2(),
                )
        });
        let content = if ranges.is_empty() {
            content.into_any_element()
        } else {
            let hover = view.clone();
            let refs = references.clone();
            InteractiveText::new(("reference", i), content)
                .tooltip(move |index, _, cx| {
                    let row = refs.get(&i)?;
                    let (range, reference) =
                        row.get(row.partition_point(|(r, _)| r.end <= index))?;
                    if !range.contains(&index) {
                        return None;
                    }
                    let view = hover.upgrade()?;
                    let reader = view.read(cx);
                    let preview = reader.session.preview(reference)?;
                    Some(super::chrome::preview_hint(
                        preview,
                        reader.fonts.families(),
                        cx,
                    ))
                })
                .on_click(ranges, move |ix, _, cx| {
                    let _ = view.update(cx, |reader, cx| {
                        let result = match &targets[ix] {
                            Reference::Symbol(hit) => {
                                reader.session.open(hit.clone()).map(|_| None)
                            }
                            Reference::Index(number) => {
                                reader.session.turn_index(*number).map(|_| None)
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
            if b.has_links && !code {
                d.debug_selector(|| format!("html-links-{i}"))
            } else {
                d.debug_selector(|| format!("linked-{i}"))
            }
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
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "dt" | "figcaption"
            if !b.has_links && !rich_media =>
        {
            block.child(text())
        }
        "text" => block.child(text()),
        "p" if marked && !rich_media => block.child(text()),
        _ => block
            .when(marked && b.tag != "pre", |d| d.bg(rgb(ACTIVE)))
            .when(b.has_links, |d| {
                d.debug_selector(|| format!("html-links-{i}"))
            })
            .child(
                context
                    .rich(("rich", i), &b.html)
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
                        code_actions(
                            i,
                            code.code().to_string(),
                            label.clone(),
                            copied,
                            copy_view.clone(),
                        )
                    }),
            ),
    }
}
