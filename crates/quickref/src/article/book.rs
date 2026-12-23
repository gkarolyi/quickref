//! Interactive blocks whose structure cannot be represented by a single TextView.
use super::{BlockContext, rgb};
use crate::theme::{ACTIVE, BLUE, MUTED, PANEL, RULE};
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::{prelude::*, *};
use quickref::Block;
use scraper::{ElementRef, Html};
use std::{collections::HashMap, sync::Arc};

const IMAGE_BACKING: u32 = 0xf8fafc;

#[derive(Default)]
pub(super) struct State(HashMap<usize, Option<Content>>);

enum Content {
    Figure {
        panels: Vec<Panel>,
        caption: Option<String>,
        enlarged: Option<usize>,
    },
    Disclosure {
        summary: String,
        answer: String,
        open: bool,
    },
    Table(Table),
}

pub(super) fn render(
    state: &Entity<State>,
    i: usize,
    block: &Block,
    context: &BlockContext,
    cx: &mut App,
) -> Option<AnyElement> {
    if !matches!(block.tag.as_str(), "figure" | "details" | "table") {
        return None;
    }
    // Parse and decode only on the first visit to a row, not on every scroll frame.
    state.update(cx, |state, cx| {
        let content = state
            .0
            .entry(i)
            .or_insert_with(|| parse(&block.html))
            .as_ref()?;
        let handle = cx.entity();
        let scroll = context.scroll.clone();
        let toggle = move |panel: usize, cx: &mut App| {
            handle.update(cx, |state, cx| {
                match state.0.get_mut(&i).and_then(Option::as_mut) {
                    Some(Content::Disclosure { open, .. }) => *open = !*open,
                    Some(Content::Figure { enlarged, .. }) => {
                        *enlarged = (*enlarged != Some(panel)).then_some(panel)
                    }
                    _ => return,
                }
                scroll.remeasure_items(i..i + 1);
                cx.notify();
            });
        };
        let body = match content {
            Content::Figure {
                panels,
                caption,
                enlarged,
            } => {
                let width = f32::from(context.width);
                let normal = panel_width(width, panels.len(), context.scale);
                let mut row = div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .justify_center()
                    .gap(px(12.));
                for (j, panel) in panels.iter().enumerate() {
                    let zoom = *enlarged == Some(j);
                    let toggle = toggle.clone();
                    let panel = panel.render(j, if zoom { width } else { normal }, zoom, context);
                    row = row.child(
                        panel
                            .debug_selector(|| format!("figure-{i}-{j}"))
                            .on_click(move |_, _, cx| toggle(j, cx)),
                    );
                }
                div()
                    .w_full()
                    .text_center()
                    .text_color(rgb(MUTED))
                    .text_size(px(14. * context.scale))
                    .line_height(px(22. * context.scale))
                    .child(row)
                    .when_some(caption.as_ref(), |d, html| {
                        d.child(div().pt_2().child(context.rich("caption", html)))
                    })
            }
            Content::Disclosure {
                summary,
                answer,
                open,
            } => {
                let expanded = *open
                    || context
                        .find
                        .as_ref()
                        .is_some_and(|find| !find.marks(i).is_empty());
                div()
                    .rounded_md()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .id("summary")
                            .debug_selector(|| format!("disclosure-{i}"))
                            .flex()
                            .items_start()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(ACTIVE)))
                            .child(div().text_color(rgb(BLUE)).child(if expanded {
                                "▾"
                            } else {
                                "▸"
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(context.rich("question", summary).selectable(false)),
                            )
                            .on_click(move |_, _, cx| toggle(0, cx)),
                    )
                    .when(expanded, |d| {
                        d.child(
                            div()
                                .border_t_1()
                                .border_color(rgb(RULE))
                                .p_3()
                                .child(context.rich("answer", answer)),
                        )
                    })
            }
            Content::Table(table) => table.render(i, context),
        };
        Some(
            div()
                .id(("book-block", i))
                .w_full()
                .child(body)
                .into_any_element(),
        )
    })
}

fn parse(html: &str) -> Option<Content> {
    let mut tree = Html::parse_fragment(html);
    let root = tree.root_element().child_elements().next()?;
    match root.value().name() {
        "figure" => {
            let mut panels = Vec::new();
            collect_panels(root, &mut panels);
            (!panels.is_empty()).then(|| Content::Figure {
                panels,
                caption: caption(root),
                enlarged: None,
            })
        }
        "details" => {
            let open = root.attr("open").is_some();
            let summary = root
                .child_elements()
                .find(|el| el.value().name() == "summary")
                .map(|el| (el.id(), el.inner_html()));
            let summary = if let Some((id, summary)) = summary {
                tree.tree.get_mut(id)?.detach();
                summary
            } else {
                "Details".to_owned()
            };
            let answer = tree.root_element().child_elements().next()?.inner_html();
            Some(Content::Disclosure {
                summary,
                answer,
                open,
            })
        }
        "table" => Table::parse(root).map(Content::Table),
        _ => None,
    }
}

fn collect_panels(node: ElementRef<'_>, panels: &mut Vec<Panel>) {
    for el in node.child_elements() {
        match el.value().name() {
            "figcaption" => (),
            "img" => panels.push(Panel {
                image: el.attr("src").and_then(image),
                alt: el
                    .attr("alt")
                    .filter(|alt| !alt.is_empty())
                    .unwrap_or("Image unavailable")
                    .into(),
                caption: None,
            }),
            "figure" => {
                let start = panels.len();
                collect_panels(el, panels);
                let caption = caption(el);
                if let Some(panel) = panels[start..].last_mut() {
                    panel.caption = caption;
                } else {
                    panels.push(Panel {
                        image: None,
                        alt: "Image unavailable".into(),
                        caption,
                    });
                }
            }
            _ => collect_panels(el, panels),
        }
    }
}

fn caption(figure: ElementRef<'_>) -> Option<String> {
    figure
        .child_elements()
        .find(|el| matches!(el.value().name(), "caption" | "figcaption"))
        .map(|el| el.inner_html())
}

// Only data URLs emitted by core, never filesystem paths or remote image URLs.
fn image(src: &str) -> Option<Arc<Image>> {
    let (mime, payload) = src.strip_prefix("data:")?.split_once(";base64,")?;
    let format = ImageFormat::from_mime_type(mime)?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::Webp
    ) {
        return None;
    }
    Some(Arc::new(Image::from_bytes(
        format,
        STANDARD.decode(payload).ok()?,
    )))
}

fn panel_width(width: f32, count: usize, scale: f32) -> f32 {
    let columns = ((width + 12.) / (148. * scale + 12.))
        .floor()
        .clamp(1., count as f32);
    ((width + 12.) / columns - 12.).min(if count == 1 { 420. } else { 232. } * scale)
}

struct Panel {
    image: Option<Arc<Image>>,
    alt: String,
    caption: Option<String>,
}

impl Panel {
    fn render(&self, j: usize, width: f32, zoom: bool, context: &BlockContext) -> Stateful<Div> {
        let alt = self.alt.clone();
        let mut backing = div()
            .id("backing")
            .when(zoom, |d| d.overflow_x_scroll())
            .w_full()
            .rounded_md()
            .p_2()
            .bg(rgb(IMAGE_BACKING))
            .text_color(rgb(0x283044));
        if let Some(image) = &self.image {
            // In a narrow viewport the panel can already fill the entire row.
            let size = if zoom {
                width.max(600. * context.scale)
            } else {
                width
            };
            let height = if zoom { 620. } else { 290. } * context.scale;
            backing = backing.child(
                img(image.clone())
                    .w(px((size - 16.).max(1.)))
                    .max_h(px(height))
                    .with_fallback(move || div().child(alt.clone()).into_any_element()),
            );
        } else {
            backing = backing.child(alt);
        }
        div()
            .id(("panel", j))
            .flex_none()
            .w(px(width))
            .cursor_pointer()
            .child(backing)
            .when_some(self.caption.as_ref(), |d, html| {
                d.child(div().pt_1().child(context.rich("subcaption", html)))
            })
    }
}

struct Table {
    caption: Option<String>,
    columns: u16,
    cells: Vec<Cell>,
}

struct Cell {
    header: bool,
    row: i16,
    rows: i16,
    columns: u16,
    html: String,
    text: String,
    icon: Option<Arc<Image>>,
}

impl Table {
    fn parse(table: ElementRef<'_>) -> Option<Self> {
        let mut columns = 0;
        let mut cells = Vec::new();
        let rows = table
            .child_elements()
            .filter(|el| matches!(el.value().name(), "thead" | "tbody" | "tfoot"))
            .flat_map(|section| section.child_elements())
            .filter(|el| el.value().name() == "tr");
        for (index, row) in rows.enumerate() {
            let row_number = i16::try_from(index + 1).ok()?;
            let heading = row.parent()?.value().as_element()?.name() == "thead";
            let mut count = 0;
            for cell in row
                .child_elements()
                .filter(|el| matches!(el.value().name(), "th" | "td"))
            {
                // Avoid expanding arbitrary imported span attributes into huge grids.
                let span = |name| {
                    cell.attr(name)
                        .and_then(|n| n.parse::<u16>().ok())
                        .unwrap_or(1)
                        .clamp(1, 128)
                };
                let across = span("colspan");
                let down = span("rowspan") as i16;
                count += u32::from(across);
                if count > 512 || row_number.checked_add(down).is_none() {
                    return None;
                }
                let text: String = cell.text().collect();
                // A trailing shape next to a value is a small inline legend, not a block image.
                let icon = cell
                    .last_child()
                    .and_then(ElementRef::wrap)
                    .filter(|el| {
                        el.value().name() == "img"
                            && !text.trim().is_empty()
                            && cell.child_elements().count() == 1
                    })
                    .and_then(|el| image(el.attr("src")?));
                cells.push(Cell {
                    header: heading || cell.value().name() == "th",
                    row: row_number,
                    rows: down,
                    columns: across,
                    html: cell.inner_html(),
                    text,
                    icon,
                });
            }
            columns = columns.max(count as u16);
        }
        (columns > 0).then(|| Self {
            caption: caption(table),
            columns,
            cells,
        })
    }

    fn render(&self, i: usize, context: &BlockContext) -> Div {
        let scale = context.scale;
        let mut grid = div()
            .grid()
            .grid_cols_min_content(self.columns)
            .min_w_full()
            .debug_selector(|| format!("table-grid-{i}"))
            .flex_none()
            .bg(rgb(RULE))
            .gap(px(1.))
            .p(px(1.))
            .text_size(px(15. * scale))
            .line_height(px(23. * scale));
        for (index, cell) in self.cells.iter().enumerate() {
            let mut item = div()
                .row_start(cell.row)
                .row_end(cell.row + cell.rows)
                .col_span(cell.columns)
                .min_w(px(56. * scale))
                .px_3()
                .py_2()
                .bg(rgb(PANEL))
                .when(cell.header, |d| {
                    d.bg(rgb(ACTIVE)).font_weight(FontWeight::SEMIBOLD)
                });
            if cell.icon.is_none() && cell.html.contains('<') {
                item = item.child(context.rich(("cell", index), &cell.html));
            } else {
                item = item.child(cell.text.split_whitespace().collect::<Vec<_>>().join(" "));
                if let Some(icon) = &cell.icon {
                    item = item.flex().items_center().gap_2().child(
                        div()
                            .flex_none()
                            .rounded_sm()
                            .p(px(3. * scale))
                            .bg(rgb(IMAGE_BACKING))
                            .child(img(icon.clone()).size(px(18. * scale))),
                    );
                }
            }
            grid = grid.child(item);
        }
        div()
            .w_full()
            .when_some(self.caption.as_ref(), |d, html| {
                d.child(
                    div()
                        .pb_2()
                        .text_color(rgb(MUTED))
                        .child(context.rich("caption", html)),
                )
            })
            .child(
                div()
                    .id("table-scroll")
                    .flex()
                    .w_full()
                    .overflow_x_scroll()
                    .child(grid),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Content, image, panel_width, parse};

    #[test]
    fn figure_groups_wrap_and_keep_distinct_captions() {
        let Content::Figure { panels, caption, enlarged } = parse(
            r#"<figure><div><figure><img src="data:image/png;base64,iVBORw0KGgo="><figcaption>(a) Q₂</figcaption></figure>
            <figure><img alt="missing"><figcaption>(b) Q₃</figcaption></figure></div>
            <figcaption>Figure 4.1: <a href="chapter.html">Hypercubes</a></figcaption></figure>"#,
        ).unwrap() else { panic!() };
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[0].caption.as_deref(), Some("(a) Q₂"));
        assert!(panels[0].image.is_some());
        assert_eq!(panels[1].alt, "missing");
        assert!(panels[1].image.is_none());
        assert!(caption.unwrap().contains("chapter.html"));
        assert_eq!(enlarged, None);
        assert!(panel_width(280., 2, 1.) * 2. > 280.);
        assert!(panel_width(838., 5, 1.) * 5. + 48. <= 838.);
        assert!(panel_width(640., 3, 1.) * 3. + 24. <= 640.);
        assert!(image("https://example.org/image.png").is_none());
        assert!(image("data:image/svg+xml;base64,PHN2Zz4=").is_none());
    }

    #[test]
    fn disclosure_preserves_rich_answer_without_repeating_question() {
        let Content::Disclosure { summary, answer, open } = parse(
            r#"<details><summary><em>Why?</em></summary><p><span data-formula="inline:Q_3">Q₃</span></p><p>More</p></details>"#,
        ).unwrap() else { panic!() };
        assert!(!open);
        assert_eq!(summary, "<em>Why?</em>");
        assert!(answer.contains("data-formula=") && answer.contains("More"));
        assert!(!answer.contains("Why?"));
    }

    #[test]
    fn table_keeps_empty_corner_row_headers_and_math() {
        let Content::Table(table) = parse(
            r#"<table><caption>Results</caption><thead><tr><th></th><td colspan="2">Values</td></tr></thead>
            <tr><th>Graph</th><td><span data-formula="inline:Q_3">Q₃</span></td><td>8<img src="data:image/png;base64,iVBORw0KGgo="></td></tr></table>"#,
        ).unwrap() else { panic!() };
        assert_eq!(table.caption.as_deref(), Some("Results"));
        assert_eq!(table.columns, 3);
        assert_eq!(table.cells.len(), 5);
        assert!(table.cells[..3].iter().all(|cell| cell.header));
        assert_eq!(table.cells[1].columns, 2);
        assert_eq!(table.cells[3].text, "Q₃");
        assert!(table.cells[3].html.contains("data-formula="));
        assert!(table.cells[4].icon.is_some());
    }

    #[cfg(feature = "ui-tests")]
    #[gpui::test]
    async fn book_controls_reflow_the_article(cx: &mut gpui::TestAppContext) {
        use gpui::{ListOffset, ScrollDelta, ScrollEvent, point, px};
        let mut session = quickref::Session::fixtures().unwrap();
        let page = session.current.as_mut().unwrap();
        let blocks = std::rc::Rc::get_mut(&mut page.blocks).unwrap();
        let figure = blocks.iter().position(|b| b.tag == "figure").unwrap();
        blocks.swap(2, figure);
        blocks[0].tag = "details".into();
        blocks[0].html = "<details><summary>Why?</summary><p>Answer</p></details>".into();
        blocks[1].tag = "table".into();
        blocks[1].html = format!("<table><tr>{}</tr></table>", "<th>Graph</th>".repeat(32));
        page.scroll.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
        let scroll = page.scroll.clone();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |w, cx| {
                    crate::open_reader(session, w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let toggle = cx.debug_bounds("disclosure-0").unwrap().center();
        let closed = scroll.bounds_for_item(0).unwrap().size.height;
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert!(scroll.bounds_for_item(0).unwrap().size.height > closed);
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert_eq!(scroll.bounds_for_item(0).unwrap().size.height, closed);
        let grid = cx.debug_bounds("table-grid-1").unwrap();
        let row = scroll.bounds_for_item(1).unwrap();
        assert!(grid.size.width > row.size.width);
        cx.simulate_event(ScrollEvent {
            position: row.center(),
            delta: ScrollDelta::Pixels(point(px(-140.), px(0.))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("table-grid-1").unwrap().left() < grid.left());
        let panel = cx.debug_bounds("figure-2-0").unwrap();
        cx.simulate_click(panel.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("figure-2-0").unwrap().size.width > panel.size.width);
    }
}
