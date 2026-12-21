use super::theme::*;
use gpui::{prelude::*, *};
use gpui_base::text::{TextView, TextViewStyle};
use quickref_gpui::{Block, Page};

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

pub fn article(page: &Page, find: Option<&super::find::Find>) -> impl IntoElement {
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
            div()
                .id(SharedString::from(page.hit.id.clone()))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&page.scroll)
                .children(page.blocks.iter().enumerate().map(|(i, b)| {
                    div()
                        .w_full()
                        .pb_4()
                        .child(render_block(i, b, i == page.target, &style, find))
                }))
                .child(
                    div()
                        .mt_4()
                        .pt_3()
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(page.attribution.clone()),
                )
                .child(div().h(px(300.))),
        )
}

fn render_block(
    i: usize,
    b: &Block,
    active: bool,
    style: &TextViewStyle,
    find: Option<&super::find::Find>,
) -> Div {
    let marks = find.map(|f| f.marks(i)).unwrap_or_default();
    let marked = !marks.is_empty();
    let text = || StyledText::new(b.text.clone()).with_highlights(marks.clone());
    let pattern = find.and_then(|f| f.pattern.clone());
    let block = div()
        .w_full()
        .when(active, |d| d.border_l_2().border_color(rgb(BLUE)).pl_3());
    match b.tag.as_str() {
        "h1" | "h2" => block
            .font_family(MONO)
            .font_weight(FontWeight::SEMIBOLD)
            .text_2xl()
            .child(text()),
        "h3" | "h4" | "h5" | "h6" | "dt" => block
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .child(text()),
        "figcaption" => block.text_sm().text_color(rgb(MUTED)).child(text()),
        "text" => block.child(text()),
        "p" if marked && !b.html.contains("<img") => block.child(text()),
        _ => block
            .when(marked && b.tag != "pre", |d| d.bg(rgb(ACTIVE)))
            .child(
                TextView::html(("rich", i), b.html.clone())
                    .style(style.clone())
                    .scrollable(false)
                    .selectable(true)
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
