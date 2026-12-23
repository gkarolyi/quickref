//! Offscreen captures from an already imported test profile (navigation updates recents).
//! Use the `mise run render` environment, filtering for `capture_book` instead of `capture_frames`.
//! QUICKREF_HOME=/absolute/profile QUICKREF_CAPTURES=$'figure|123|Figure 1|-1\nhint|Degrees|Hint|0|0|open'
//! Each line: filename stem | installed ID or exact name | text | block delta | pixels | open | filter.
//! Trailing fields are optional. Without text the symbol's anchor is the starting block.
use super::*;
use gpui::{ListOffset, MouseDownEvent, MouseUpEvent, PlatformInput};
use quickref_core::{Hit, Library};

fn symbol(db: &Library, key: &str) -> Result<Hit> {
    if let Ok(id) = key.strip_prefix("installed-").unwrap_or(key).parse() {
        return db
            .symbol(id)?
            .ok_or_else(|| format!("Unknown symbol {key}").into());
    }
    let mut matches = db
        .search(key, None)?
        .into_iter()
        .filter(|hit| hit.name == key);
    let hit = matches
        .next()
        .ok_or_else(|| format!("No exact symbol {key:?}"))?;
    assert!(
        matches.next().is_none(),
        "Ambiguous symbol {key:?}; use an installed ID"
    );
    Ok(hit)
}

#[test]
#[ignore = "requires QUICKREF_HOME, QUICKREF_CAPTURES and a headless graphics adapter"]
fn capture_book() -> Result<()> {
    let home =
        std::env::var_os("QUICKREF_HOME").expect("Set QUICKREF_HOME to an imported test profile");
    let db = Library::open_read_only(std::path::Path::new(&home))?.ok_or("Missing test library")?;
    let captures = std::env::var("QUICKREF_CAPTURES")?;
    assert!(!captures.trim().is_empty(), "No captures requested");
    let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/gpui");
    std::fs::create_dir_all(&output)?;
    let mut cx = gpui::HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    for line in captures.lines().filter(|line| !line.trim().is_empty()) {
        println!("Capturing {line}");
        let mut fields = line.split('|').map(str::trim);
        let name = fields.next().unwrap();
        assert!(
            !name.is_empty() && !name.contains(['/', '\\']),
            "Invalid filename"
        );
        let hit = symbol(&db, fields.next().ok_or("Missing symbol")?)?;
        let text = fields.next().unwrap_or_default().to_lowercase();
        let mut number = || fields.next().filter(|s| !s.is_empty()).unwrap_or("0");
        let delta: isize = number().parse()?;
        let pixels: u32 = number().parse()?;
        let action = fields.next().unwrap_or_default();
        let filter = fields.next().unwrap_or_default();
        assert!(
            matches!(action, "" | "open") && fields.next().is_none(),
            "Invalid capture: {line}"
        );

        // Isolate widget state between captures, even on repeated visits to the same chapter.
        let mut session = Session::desktop()?;
        session.current = None; // Do not carry the resumed page into Back history.
        session.open(hit)?;
        let page = session.current.as_ref().unwrap();
        let anchor = if text.is_empty() {
            page.target
        } else {
            page.blocks
                .iter()
                .position(|b| b.text.to_lowercase().contains(&text))
                .ok_or_else(|| format!("Text not found: {text:?}"))?
        };
        let item_ix = anchor
            .checked_add_signed(delta)
            .filter(|i| *i < page.blocks.len())
            .ok_or("Block delta outside page")?;
        println!(
            "{}: block {anchor} → {item_ix} <{}>",
            page.hit.name, page.blocks[item_ix].tag
        );
        let scroll = page.scroll.clone();
        let offset = ListOffset {
            item_ix,
            offset_in_item: px(pixels as f32),
        };
        let disclosure = if page.blocks[anchor].tag == "details" {
            anchor
        } else {
            item_ix
        };
        if action == "open" {
            assert_eq!(
                page.blocks[disclosure].tag, "details",
                "Expected a disclosure at block {disclosure}"
            );
            scroll.scroll_to(ListOffset {
                item_ix: disclosure,
                ..Default::default()
            });
        } else {
            scroll.scroll_to(offset);
        }
        let window = cx.open_window(size(px(1140.), px(724.)), move |w, cx| {
            open_reader(session, w, cx)
        })?;
        if action == "open" {
            open_disclosure(&mut cx, window, &scroll, disclosure)?;
            scroll.scroll_to(offset);
        }
        // Settle the sidebar and any images loaded by the first draw.
        draw_after_keys(&mut cx, window, "");
        if !filter.is_empty() {
            draw_after_keys(&mut cx, window, "f6");
            for ch in filter.chars() {
                cx.update_window(window.into(), |_, w, cx| {
                    w.dispatch_keystroke(
                        gpui::Keystroke {
                            key: ch.to_string(),
                            key_char: Some(ch.to_string()),
                            ..Default::default()
                        },
                        cx,
                    )
                })?;
                cx.run_until_parked();
            }
        }
        draw_after_keys(&mut cx, window, "");
        cx.capture_screenshot(window.into())?
            .save(output.join(format!("{name}.png")))?;
        cx.update_window(window.into(), |_, w, _| w.remove_window())?;
    }
    Ok(())
}

fn open_disclosure(
    cx: &mut gpui::HeadlessAppContext,
    window: gpui::WindowHandle<Reader>,
    scroll: &gpui::ListState,
    i: usize,
) -> Result<()> {
    // HeadlessAppContext doesn't expose debug selectors. Click the rendered summary row.
    draw_after_keys(cx, window, "");
    let row = scroll.bounds_for_item(i).expect("Missing disclosure row");
    let position = row.center();
    for event in [
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            click_count: 1,
            ..Default::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            click_count: 1,
            ..Default::default()
        }),
    ] {
        cx.update_window(window.into(), |_, w, cx| w.dispatch_event(event, cx))?;
    }
    cx.update_window(window.into(), |_, w, cx| {
        w.simulate_mouse_move(Default::default(), cx)
    })?;
    draw_after_keys(cx, window, "");
    assert!(
        scroll.bounds_for_item(i).unwrap().size.height > row.size.height,
        "Disclosure did not expand"
    );
    Ok(())
}
