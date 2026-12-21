use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use quickref_gpui::{Result, Session};

const BG: u32 = 0x1a1b26;
const PANEL: u32 = 0x24283b;
const BLUE: u32 = 0x7aa2f7;
const ACTIVE: u32 = 0x283b63;

struct Reader {
    focus: FocusHandle,
    session: Session,
    error: Option<String>,
}

impl Reader {
    fn key(&mut self, event: &KeyDownEvent) -> Result<()> {
        let key = &event.keystroke;
        let s = &mut self.session;
        if key.modifiers.platform || key.modifiers.control {
            match key.key.as_str() {
                "k" | "l" => {
                    return s.search(
                        key.key == "k",
                        s.picker
                            .as_ref()
                            .map(|p| p.query.clone())
                            .unwrap_or_default(),
                    );
                }
                "[" => s.back(),
                _ => (),
            }
        } else if let Some(p) = &mut s.picker {
            match key.key.as_str() {
                "escape" => s.cancel(),
                "enter" => s.commit()?,
                "up" => p.selected = p.selected.saturating_sub(1),
                "down" => p.selected = (p.selected + 1).min(p.results.len().saturating_sub(1)),
                _ => {
                    let mut q = p.query.clone();
                    if key.key == "backspace" {
                        q.pop();
                    } else if let Some(ch) = &key.key_char {
                        q.push_str(ch);
                    } else if key.key.len() == 1 {
                        q.push_str(&key.key);
                    } else {
                        return Ok(());
                    }
                    let scoped = p.scoped;
                    s.search(scoped, q)?;
                }
            }
        } else if key.key == "backspace" {
            s.back();
        }
        Ok(())
    }
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = &self.session.current;
        let picker = self.session.picker.as_ref();
        let source = format!("{} {}", page.hit.source, page.hit.version);
        let field = picker.map_or_else(
            || "Search all docs   ·   Ctrl/⌘ L".to_owned(),
            |p| {
                format!(
                    "{}    {}│",
                    if p.scoped { &source } else { "All docs" },
                    p.query
                )
            },
        );
        let toolbar = div()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgb(PANEL))
            .h(px(54.))
            .flex_none()
            .child(
                div()
                    .w(px(490.))
                    .p_2()
                    .rounded_md()
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(if picker.is_some() { BLUE } else { 0x363b54 }))
                    .child(field),
            );
        let outline = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(238.))
            .bg(rgb(0x1f2030))
            .p_3()
            .gap_2()
            .child(div().text_color(rgb(BLUE)).child(source.clone()))
            .child(div().my_3().text_sm().child("ON THIS PAGE"))
            .children(page.outline.iter().map(|h| {
                div()
                    .p_2()
                    .rounded_md()
                    .when(h.id == page.hit.id, |d| d.bg(rgb(ACTIVE)))
                    .child(h.name.clone())
            }))
            .child(div().flex_1())
            .child(div().text_sm().child("Ctrl/⌘ K   Jump to symbol"))
            .child(div().text_sm().child("Backspace   Back"));
        let article = div()
            .flex_1()
            .id(gpui::SharedString::from(page.hit.id.clone()))
            .overflow_y_scroll()
            .p_8()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(BLUE))
                    .child(format!("{source}   /   {}", page.hit.kind)),
            )
            .children(page.blocks.iter().map(|(tag, text)| {
                let block = div().mt_4().child(text.clone());
                match tag.as_str() {
                    "h1" | "h2" => block.text_2xl().border_l_2().border_color(rgb(BLUE)).pl_3(),
                    "h3" => block.text_xl(),
                    "pre" => block
                        .p_4()
                        .bg(rgb(PANEL))
                        .rounded_md()
                        .font_family("monospace")
                        .text_color(rgb(0x7dcfff)),
                    _ => block,
                }
            }))
            .child(div().mt_6().text_sm().child(page.attribution.clone()));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(0xc0caf5))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, _, cx| {
                this.error = this.key(event).err().map(|e| e.to_string());
                cx.notify();
            }))
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(outline)
                    .child(article),
            )
            .when_some(self.error.clone(), |d, e| {
                d.child(div().text_color(rgb(0xf7768e)).child(e))
            })
            .when_some(picker, |d, p| {
                d.child(
                    div()
                        .absolute()
                        .top(px(50.))
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w(px(490.))
                                .bg(rgb(PANEL))
                                .shadow_lg()
                                .rounded_md()
                                .p_1()
                                .when(p.results.is_empty(), |d| {
                                    d.child(div().p_3().child("No matching symbols"))
                                })
                                .children(p.results.iter().enumerate().map(|(i, h)| {
                                    div()
                                        .flex()
                                        .justify_between()
                                        .p_2()
                                        .rounded_md()
                                        .when(i == p.selected, |d| d.bg(rgb(ACTIVE)))
                                        .child(h.name.clone())
                                        .child(div().text_sm().child(if p.scoped {
                                            h.kind.clone()
                                        } else {
                                            format!("{} {}", h.source, h.version)
                                        }))
                                })),
                        ),
                )
            })
    }
}

fn open_reader(session: Session, window: &mut Window, cx: &mut App) -> gpui::Entity<Reader> {
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    cx.new(|_| Reader {
        session,
        focus,
        error: None,
    })
}

fn main() -> Result<()> {
    let session = Session::fixtures()?;
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1140.), px(724.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| open_reader(session, window, cx),
        )
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
    Ok(())
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    #[test]
    #[ignore = "requires a headless graphics adapter and system fonts"]
    fn capture_frames() {
        let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/gpui");
        std::fs::create_dir_all(&output).unwrap();
        let mut cx = gpui::HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let session = Session::fixtures().unwrap();
        let window = cx
            .open_window(size(px(1140.), px(724.)), move |window, cx| {
                open_reader(session, window, cx)
            })
            .unwrap();
        let mut capture = |name: &str, keys: &'static str| {
            cx.update_window(window.into(), |_, window, cx| {
                for key in keys.split_whitespace() {
                    window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
                }
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            let image = cx.capture_screenshot(window.into()).unwrap();
            image.save(output.join(format!("{name}.png"))).unwrap();
            image
        };
        let reader = capture("reader", "");
        let picker = capture("picker", "ctrl-k r o t a t e down");
        let anchor = capture("anchor", "enter");
        let back = capture("back", "backspace");
        assert!(reader != picker && reader != anchor && picker != anchor);
        assert!(reader == back, "Back should restore the original frame");
    }

    #[gpui::test]
    async fn keyboard_navigation(cx: &mut TestAppContext) {
        let session = Session::fixtures().unwrap();
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), move |window, cx| {
                    open_reader(session, window, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let reader = window.root(&mut cx).unwrap();
        cx.simulate_keystrokes("ctrl-k r o t a t e down");
        reader.read_with(&cx, |r, _| {
            let p = r.session.picker.as_ref().unwrap();
            assert!(p.scoped);
            assert_eq!(p.query, "rotate");
            assert_eq!(p.results[p.selected].name, "rotateAxis");
            assert_eq!(r.session.current.hit.name, "rotate");
        });
        cx.simulate_keystrokes("escape");
        reader.read_with(&cx, |r, _| {
            assert!(r.session.picker.is_none());
            assert_eq!(r.session.current.hit.name, "rotate");
        });
        cx.simulate_keystrokes("ctrl-k a x i s enter");
        reader.read_with(&cx, |r, _| {
            assert!(r.session.picker.is_none());
            assert_eq!(r.session.current.blocks[0].1, "rotateAxis");
        });
        cx.simulate_keystrokes("backspace ctrl-l b e a r i n g");
        reader.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.blocks[0].1, "rotate");
            assert!(!r.session.picker.as_ref().unwrap().scoped);
        });
        cx.simulate_keystrokes("enter");
        reader.read_with(&cx, |r, _| {
            assert!(r.error.is_none());
            assert_eq!(r.session.current.blocks[0].1, "bearing");
        });
    }
}
