use crate::{
    Reader, Screen,
    collection::{button, label},
    theme::{BLUE, RULE, TEXT, rgb},
};
use gpui::{prelude::*, *};
use gpui_base::input::{Input, InputEvent, InputState};
use std::{borrow::Cow, collections::BTreeMap, io::Write, path::Path};

const SOURCE_SANS: &str = "Source Sans 3";
const FIRA_CODE: &str = "Fira Code";
const PREFERENCES: &str = "reader-fonts.json";
const RESULT_LIMIT: usize = 8;

pub const LICENSES: &str = concat!(
    "Source Sans 3\n\n",
    include_str!("../../../assets/fonts/SourceSans3-LICENSE.md"),
    "\n\nFira Code\n\n",
    include_str!("../../../assets/fonts/FiraCode-LICENSE.txt"),
);

pub fn register(cx: &App) {
    let fonts: &[&[u8]] = &[
        include_bytes!("../../../assets/fonts/SourceSans3-Regular.otf"),
        include_bytes!("../../../assets/fonts/SourceSans3-It.otf"),
        include_bytes!("../../../assets/fonts/SourceSans3-Semibold.otf"),
        include_bytes!("../../../assets/fonts/SourceSans3-Bold.otf"),
        include_bytes!("../../../assets/fonts/SourceSans3-BoldIt.otf"),
        include_bytes!("../../../assets/fonts/FiraCode-Regular.ttf"),
        include_bytes!("../../../assets/fonts/FiraCode-Bold.ttf"),
    ];
    if let Err(e) = cx
        .text_system()
        .add_fonts(fonts.iter().copied().map(Cow::Borrowed).collect())
    {
        eprintln!("QuickRef: cannot load bundled reader fonts: {e}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Code,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Code => "code",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Text => "Text font",
            Self::Code => "Code font",
        }
    }

    pub(super) fn default_family(self) -> &'static str {
        match self {
            Self::Text => SOURCE_SANS,
            Self::Code => FIRA_CODE,
        }
    }

    fn sample(self) -> &'static str {
        match self {
            Self::Text => "Clear docs. Quick answers.",
            Self::Code => "count >= 2 && ready",
        }
    }
}

fn available(cx: &App) -> Vec<String> {
    let mut names = cx.text_system().all_font_names();
    names.extend([SOURCE_SANS.to_owned(), FIRA_CODE.to_owned()]);
    names.sort_unstable();
    names.dedup();
    names
}

pub(super) struct Fonts {
    selected: BTreeMap<String, String>,
    pub picking: Option<Kind>,
    query: Entity<InputState>,
    names: Vec<String>,
}

impl Fonts {
    pub fn new(root: &Path, window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search installed font families…"));
        cx.subscribe(&query, |reader, input, event: &InputEvent, cx| {
            let Some(kind) = reader.fonts.picking.filter(|_| {
                reader.library.screen == Screen::Appearance
                    && reader.command.is_none()
                    && reader.session.picker.is_none()
            }) else {
                return;
            };
            match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let query = input.read(cx).value();
                    if let Some(family) = reader.fonts.matches(kind, &query).first() {
                        let family = (*family).to_owned();
                        reader.choose_font(kind, &family, cx);
                    }
                }
                _ => (),
            }
        })
        .detach();
        let mut selected: BTreeMap<String, String> = std::fs::read(root.join(PREFERENCES))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        if !selected.is_empty() {
            let names = available(cx);
            selected.retain(|_, family| names.binary_search(family).is_ok());
        }
        Self {
            selected,
            picking: None,
            query,
            names: Vec::new(),
        }
    }

    pub fn families(&self) -> (SharedString, SharedString) {
        (self.family(Kind::Text), self.family(Kind::Code))
    }

    pub fn family(&self, kind: Kind) -> SharedString {
        self.selected
            .get(kind.key())
            .cloned()
            .map_or_else(|| kind.default_family().into(), Into::into)
    }

    fn matches(&self, kind: Kind, query: &str) -> Vec<&str> {
        let q = query.trim().to_lowercase();
        let default = kind.default_family();
        let mut matches: Vec<_> = self
            .names
            .iter()
            .filter_map(|name| {
                let lower = name.to_lowercase();
                let rank = if q.is_empty() && name == default || lower == q {
                    0
                } else if lower.starts_with(&q) {
                    1
                } else if lower.contains(&q) {
                    2
                } else {
                    return None;
                };
                Some((rank, name.as_str()))
            })
            .collect();
        matches.sort_unstable();
        matches.into_iter().map(|(_, name)| name).collect()
    }

    fn save(&mut self, root: &Path, kind: Kind, family: &str) -> std::io::Result<()> {
        let mut selected = self.selected.clone();
        if family == kind.default_family() {
            selected.remove(kind.key());
        } else {
            selected.insert(kind.key().into(), family.into());
        }
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut file, &selected)?;
        file.write_all(b"\n")?;
        file.persist(root.join(PREFERENCES))?;
        self.selected = selected;
        Ok(())
    }
}

impl Reader {
    pub(super) fn open_font_picker(
        &mut self,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fonts.names = available(cx);
        self.fonts.picking = Some(kind);
        self.library.reset_focus = false;
        self.error = None;
        self.fonts.query.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_font_picker(&mut self) {
        if self.fonts.picking.take().is_some() {
            self.library.reset_focus = true;
        }
    }

    fn choose_font(&mut self, kind: Kind, family: &str, cx: &mut Context<Self>) {
        match self.fonts.save(&self.session.root, kind, family) {
            Ok(()) => {
                self.error = None;
                self.close_font_picker();
            }
            Err(e) => self.error = Some(format!("Could not save reader font: {e}")),
        }
        cx.notify();
    }

    pub(super) fn font_settings(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .children([Kind::Text, Kind::Code].map(|kind| {
                let family = self.fonts.family(kind);
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(RULE))
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label(kind.title()))
                    .child(
                        div()
                            .text_color(rgb(TEXT))
                            .font_family(family.clone())
                            .truncate()
                            .child(kind.sample()),
                    )
                    .child(
                        button(kind.key(), family)
                            .role(Role::Button)
                            .tab_stop(true)
                            .focus(|d| d.border_color(rgb(BLUE)))
                            .debug_selector(|| format!("reader-font-{}", kind.key()))
                            .truncate()
                            .on_click(cx.listener(move |reader, _, window, cx| {
                                reader.open_font_picker(kind, window, cx)
                            })),
                    )
            }))
    }

    pub(super) fn font_picker(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let query = self.fonts.query.read(cx).value();
        let matches = self.fonts.matches(kind, &query);
        let current = self.fonts.family(kind);
        let default = kind.default_family();
        div().flex().flex_col().gap_3()
            .child(div().flex().items_center().justify_between().gap_2()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(kind.title()))
                .child(button("close-font-picker", "Done").on_click(cx.listener(|reader, _, _, cx| {
                    reader.close_font_picker();
                    cx.notify();
                }))))
            .child(div().border_1().rounded_md().border_color(rgb(BLUE)).px_2().child(Input::new(&self.fonts.query)))
            .child(label("Type a family name, then press Enter or click a match. Install your own fonts in your operating system first."))
            .when(matches.is_empty(), |d| d.child(label("No matching installed fonts.")))
            .children(matches.iter().take(RESULT_LIMIT).enumerate().map(|(i, &family)| {
                let name = family.to_owned();
                let caption = match (current.as_ref() == family, family == default) {
                    (true, true) => "Current · Default",
                    (true, false) => "Current",
                    (false, true) => "Default",
                    _ => "",
                };
                button(("font-option", i), name.clone())
                    .role(Role::Button)
                    .tab_stop(true)
                    .focus(|d| d.border_color(rgb(BLUE)))
                    .debug_selector(|| format!("font-option-{i}"))
                    .flex().items_center().justify_between().gap_2()
                    .font_family(name.clone()).when(i == 0, |d| d.border_color(rgb(BLUE)))
                    .child(label(caption))
                    .on_click(cx.listener(move |reader, _, _, cx| reader.choose_font(kind, &name, cx)))
            }))
            .when(matches.len() > RESULT_LIMIT, |d| d.child(label(format!("{} more · refine your search", matches.len() - RESULT_LIMIT))))
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::{FIRA_CODE, Fonts, Kind, PREFERENCES, SOURCE_SANS, Screen};
    use crate::{Session, open_reader};
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    async fn font_picker_saves_independent_families_and_resets(cx: &mut TestAppContext) {
        let window = cx
            .update(|cx| {
                cx.open_window(Default::default(), |w, cx| {
                    open_reader(Session::reference_fixture().unwrap(), w, cx)
                })
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let view = window.root(&mut cx).unwrap();
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-shift-p a p p e a r enter");
        let click = |cx: &mut VisualTestContext, name| {
            let bounds = cx.debug_bounds(name).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
        };
        click(&mut cx, "reader-font-text");
        cx.simulate_keystrokes("z z z enter");
        assert!(cx.debug_bounds("font-option-0").is_none());
        cx.simulate_keystrokes("escape");
        view.read_with(&cx, |reader, _| {
            assert_eq!(reader.library.screen, Screen::Appearance);
            assert!(reader.fonts.picking.is_none());
            assert_eq!(reader.fonts.family(Kind::Text).as_ref(), SOURCE_SANS);
        });
        click(&mut cx, "reader-font-text");
        cx.simulate_keystrokes("f i r a enter");
        click(&mut cx, "reader-font-code");
        cx.simulate_keystrokes("s o u r c e");
        click(&mut cx, "font-option-0");
        window
            .update(&mut cx, |reader, w, cx| {
                reader.fonts = Fonts::new(&reader.session.root, w, cx);
                assert_eq!(reader.fonts.family(Kind::Text).as_ref(), FIRA_CODE);
                assert_eq!(reader.fonts.family(Kind::Code).as_ref(), SOURCE_SANS);
            })
            .unwrap();
        click(&mut cx, "reader-font-text");
        cx.simulate_keystrokes("enter"); // Default is the first result with an empty query.
        view.read_with(&cx, |reader, _| {
            assert_eq!(reader.fonts.family(Kind::Text).as_ref(), SOURCE_SANS);
            assert_eq!(reader.fonts.family(Kind::Code).as_ref(), SOURCE_SANS);
        });
        window
            .update(&mut cx, |reader, w, cx| {
                std::fs::write(
                    reader.session.root.join(PREFERENCES),
                    r#"{"code":"No Such Font"}"#,
                )
                .unwrap();
                reader.fonts = Fonts::new(&reader.session.root, w, cx);
                assert_eq!(reader.fonts.family(Kind::Code).as_ref(), FIRA_CODE);
            })
            .unwrap();
    }
}

#[cfg(all(test, feature = "ui-tests"))]
pub(super) fn capture(cx: &mut HeadlessAppContext, output: &Path) {
    use crate::{Session, open_reader, tests::draw_after_keys};
    let window = cx
        .open_window(size(px(1140.), px(724.)), |w, cx| {
            open_reader(Session::reference_fixture().unwrap(), w, cx)
        })
        .unwrap();
    window
        .update(cx, |_, _, cx| {
            let registered = cx.text_system().all_font_names();
            assert!(registered.iter().any(|name| name == SOURCE_SANS));
            assert!(registered.iter().any(|name| name == FIRA_CODE));
        })
        .unwrap();
    draw_after_keys(cx, window, "");
    let baseline = cx.capture_screenshot(window.into()).unwrap();
    draw_after_keys(cx, window, "ctrl-shift-p a p p e a r enter");
    window
        .update(cx, |reader, w, cx| {
            reader.open_font_picker(Kind::Text, w, cx)
        })
        .unwrap();
    draw_after_keys(cx, window, "f i r a");
    cx.capture_screenshot(window.into())
        .unwrap()
        .save(output.join("font-picker.png"))
        .unwrap();
    draw_after_keys(cx, window, "enter escape");
    let customized = cx.capture_screenshot(window.into()).unwrap();
    assert_ne!(baseline, customized);
    customized
        .save(output.join("reader-custom-font.png"))
        .unwrap();
}
