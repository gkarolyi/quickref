use super::{
    Reader, Screen,
    theme::{rgb, *},
};
use gpui::{prelude::*, *};
use gpui_base::input::{self, Input, InputEvent, InputState};

#[derive(Clone, Copy)]
enum Command {
    Screen(Screen),
    Scheme(usize),
    Outline,
}
fn commands(query: &str) -> Vec<(String, Command)> {
    let q = query.trim().to_lowercase();
    [
        ("Manage installed docsets", Screen::Installed),
        ("Discover and install documentation", Screen::Discover),
        ("Import local documentation", Screen::Import),
        ("Settings: Appearance", Screen::Appearance),
        ("Help: Keyboard shortcuts", Screen::Help),
        ("Open reader", Screen::Reader),
        ("Choose popular docsets", Screen::Welcome),
    ]
    .into_iter()
    .map(|(name, s)| (name.to_string(), Command::Screen(s)))
    .chain([("Toggle reader outline".into(), Command::Outline)])
    .chain(
        SCHEMES
            .iter()
            .enumerate()
            .map(|(i, name)| (format!("Colour scheme: {name}"), Command::Scheme(i))),
    )
    .filter(|(name, _)| {
        q.split_whitespace()
            .all(|word| name.to_lowercase().contains(word))
    })
    .collect()
}
impl Reader {
    pub fn set_scheme(&mut self, index: usize, cx: &mut Context<Self>) {
        apply(index, cx);
        self.error = std::fs::write(self.session.root.join("scheme"), SCHEMES[index])
            .err()
            .map(|e| e.to_string());
        cx.notify();
    }
    pub fn command_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Type a command…"));
        cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.command.is_some() {
                this.command = Some(0);
                cx.notify();
            }
        })
        .detach();
        input
    }
    pub fn toggle_commands(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.command.take().is_some() {
            self.library.reset_focus = true;
        } else {
            self.session.cancel();
            self.editing = false;
            self.stop_find();
            self.library.reset_focus = false;
            self.command = Some(0);
            self.command_input.update(cx, |s, cx| {
                s.set_value("", w, cx);
                s.focus(w, cx);
            });
        }
        cx.notify();
    }
    fn run_command(&mut self, cmd: Command, cx: &mut Context<Self>) {
        self.command = None;
        self.library.reset_focus = true;
        match cmd {
            Command::Screen(s) => self.switch(s),
            Command::Scheme(i) => self.set_scheme(i, cx),
            Command::Outline => {
                self.switch(Screen::Reader);
                self.show_outline = !self.show_outline;
            }
        }
        cx.notify();
    }
    pub fn palette(&self, selected: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = commands(&self.command_input.read(cx).value());
        let count = rows.len();
        let active = rows.get(selected).map(|r| r.1);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x08091555))
            .flex()
            .justify_center()
            .pt(px(super::chrome::BAR_HEIGHT + 8.))
            .items_start()
            .child(
                div()
                    .id("commands")
                    .w_full()
                    .max_w(px(490.))
                    .rounded_md()
                    .shadow_lg()
                    .p_1()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(RULE))
                    .capture_action(cx.listener(|this, _: &input::Escape, w, cx| {
                        cx.stop_propagation();
                        this.toggle_commands(w, cx);
                    }))
                    .capture_action(cx.listener(move |this, _: &input::MoveDown, _, cx| {
                        cx.stop_propagation();
                        this.command = Some((selected + 1) % count.max(1));
                        cx.notify();
                    }))
                    .capture_action(cx.listener(move |this, _: &input::MoveUp, _, cx| {
                        cx.stop_propagation();
                        this.command =
                            Some(selected.checked_sub(1).unwrap_or(count.saturating_sub(1)));
                        cx.notify();
                    }))
                    .capture_action(cx.listener(move |this, _: &input::Enter, _, cx| {
                        cx.stop_propagation();
                        if let Some(cmd) = active {
                            this.run_command(cmd, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .px_2()
                            .h(px(36.))
                            .mb_1()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(Input::new(&self.command_input)),
                    )
                    .when(count == 0, |d| d.child("No matching commands"))
                    .children(rows.into_iter().enumerate().map(|(i, (name, cmd))| {
                        div()
                            .id(("command", i))
                            .cursor_pointer()
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .px_2()
                            .h(px(28.))
                            .border_l_2()
                            .border_color(rgb(if i == selected { BLUE } else { PANEL }))
                            .text_size(px(13.))
                            .when(i == selected, |d| d.bg(rgb(ACTIVE)))
                            .hover(|d| d.bg(rgb(RULE)))
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| this.run_command(cmd, cx)))
                    })),
            )
    }
}
