use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use quickref_gpui::{Result, Session};

mod chrome;
mod theme;
use theme::*;

struct Reader {
    unified_titlebar: bool,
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
        let source = format!("{} {}", page.hit.source, page.hit.version);
        let toolbar = self.toolbar(cx);
        let outline = self.outline(cx);
        let article = div()
            .flex_1()
            .min_w_0()
            .id(gpui::SharedString::from(page.hit.id.clone()))
            .overflow_y_scroll()
            .p_8()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(format!("{source}   /   {}", page.hit.kind)),
            )
            .children(page.blocks.iter().map(|(tag, text)| {
                let block = div().w_full().mt_4().child(text.clone());
                match tag.as_str() {
                    "h1" | "h2" => block
                        .font_family(MONO)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_2xl()
                        .border_l_2()
                        .border_color(rgb(BLUE))
                        .pl_3(),
                    "h3" => block.text_lg().font_weight(gpui::FontWeight::SEMIBOLD),
                    "pre" => block
                        .p_4()
                        .bg(rgb(PANEL))
                        .rounded_md()
                        .font_family(MONO)
                        .text_sm()
                        .text_color(rgb(CYAN)),
                    "figcaption" | "img" => block.text_sm().text_color(rgb(MUTED)),
                    _ => block,
                }
            }))
            .child(
                div()
                    .mt_6()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(page.attribution.clone()),
            );
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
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
                d.child(div().text_color(rgb(ERROR)).child(e))
            })
            .when(self.session.picker.is_some(), |d| {
                d.child(self.dropdown(cx))
            })
    }
}

fn open_reader(session: Session, window: &mut Window, cx: &mut App) -> gpui::Entity<Reader> {
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    cx.new(|_| Reader {
        unified_titlebar: cfg!(target_os = "macos"),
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
                #[cfg(target_os = "macos")]
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("QuickRef".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(gpui::point(
                        px(14.),
                        px((chrome::BAR_HEIGHT - 14.) / 2.),
                    )),
                }),
                #[cfg(target_os = "macos")]
                window_min_size: Some(size(px(680.), px(400.))),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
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
        // Opening the overlay must not move or repaint the lower document.
        assert!(
            reader
                .rows()
                .zip(picker.rows())
                .skip(reader.height() as usize / 2)
                .all(|(a, b)| a.eq(b)),
            "Picker moved or repainted the lower document"
        );
        assert!(reader != picker && reader != anchor && picker != anchor);
        assert!(reader == back, "Back should restore the original frame");

        // Exercise the macOS content inset without drawing fake native controls.
        let mut session = Session::fixtures().unwrap();
        session.search(true, "axis".into()).unwrap();
        session.commit().unwrap();
        let window = cx
            .open_window(size(px(760.), px(724.)), move |window, cx| {
                let view = open_reader(session, window, cx);
                view.update(cx, |reader, _| reader.unified_titlebar = true);
                view
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let narrow = cx.capture_screenshot(window.into()).unwrap();
        // No code background or paragraph should bleed into the reader's right padding.
        let margin = narrow.width() - 8;
        let paper = narrow.get_pixel(margin, narrow.height() - 8);
        assert!(
            (narrow.height() / 5..narrow.height()).all(|y| narrow.get_pixel(margin, y) == paper)
        );
        narrow.save(output.join("unified.png")).unwrap();
    }

    #[gpui::test]
    async fn click_navigation(cx: &mut TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, c| {
                    let reader = open_reader(Session::fixtures().unwrap(), w, c);
                    reader.update(c, |r, _| r.unified_titlebar = true);
                    reader
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        fn click(cx: &mut VisualTestContext, name: &'static str) {
            cx.run_until_parked();
            let bounds = cx.debug_bounds(name).expect(name);
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.run_until_parked();
        let back = cx.debug_bounds("back").unwrap();
        let search = cx.debug_bounds("search").unwrap();
        assert!(back.left() >= px(84.) && back.right() < search.left());
        assert!((back.center().y - search.center().y).abs() < px(1.));
        click(&mut cx, "source");
        cx.simulate_keystrokes("b e a r i n g");
        view.read_with(&cx, |r, _| {
            assert!(r.session.picker.as_ref().unwrap().results.is_empty())
        });
        click(&mut cx, "widen");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.hit.name, "rotate");
            assert_eq!(r.session.picker.as_ref().unwrap().query, "bearing");
        });
        click(&mut cx, "result-0");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.hit.name, "bearing")
        });
        click(&mut cx, "back");
        view.read_with(&cx, |r, _| assert_eq!(r.session.current.hit.name, "rotate"));
        click(&mut cx, "outline-1");
        view.read_with(&cx, |r, _| {
            assert_eq!(r.session.current.hit.name, "rotateAxis")
        });
        click(&mut cx, "search");
        view.read_with(&cx, |r, _| {
            assert!(!r.session.picker.as_ref().unwrap().scoped)
        });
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
