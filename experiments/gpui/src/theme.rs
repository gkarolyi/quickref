//! Tokyo Night roles shared by the shell and document surface.
pub const BG: u32 = 0x1a1b26;
pub const SIDEBAR: u32 = 0x1f2030;
pub const PANEL: u32 = 0x24283b;
pub const RULE: u32 = 0x394056;
pub const ACTIVE: u32 = 0x283b63;
pub const TEXT: u32 = 0xc0caf5;
pub const MUTED: u32 = 0xa0accd;
pub const BLUE: u32 = 0x7aa2f7;
pub const CYAN: u32 = 0x7dcfff;
pub const VIOLET: u32 = 0xbb9af7;
pub const GREEN: u32 = 0x9ece6a;
pub const ORANGE: u32 = 0xff9e64;
pub const ERROR: u32 = 0xf7768e;
pub const MONO: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};
pub const SEARCH_KEY: &str = if cfg!(target_os = "macos") {
    "⌘ L"
} else {
    "Ctrl L"
};
pub const SYMBOL_KEY: &str = if cfg!(target_os = "macos") {
    "⌘ K"
} else {
    "Ctrl K"
};

// QuickRef has a single window; like GPUI Base's theme this is shared by
// every view, including lazy list rows created after the parent renders.
thread_local! {static SCHEME:std::cell::Cell<usize>=const {std::cell::Cell::new(0)};}
pub const SCHEMES: [&str; 3] = ["Tokyo Night", "Nord", "Catppuccin Mocha"];
const ROLES: [u32; 13] = [
    BG, SIDEBAR, PANEL, RULE, ACTIVE, TEXT, MUTED, BLUE, CYAN, VIOLET, GREEN, ORANGE, ERROR,
];
const COLORS: [[u32; 13]; 3] = [
    ROLES,
    [
        0x2e3440, 0x333b49, 0x3b4252, 0x4c566a, 0x465875, 0xeceff4, 0xc1cce0, 0x88c0d0, 0x8fbcbb,
        0xb48ead, 0xa3be8c, 0xd08770, 0xbf616a,
    ],
    [
        0x1e1e2e, 0x181825, 0x313244, 0x45475a, 0x454568, 0xcdd6f4, 0xa6adc8, 0x89b4fa, 0x94e2d5,
        0xcba6f7, 0xa6e3a1, 0xfab387, 0xf38ba8,
    ],
];
pub fn scheme() -> usize {
    SCHEME.get()
}
pub fn rgb(role: u32) -> gpui::Rgba {
    gpui::rgb(
        ROLES
            .iter()
            .position(|r| *r == role)
            .map_or(role, |i| COLORS[scheme()][i]),
    )
}
pub fn apply(index: usize, cx: &mut gpui::App) {
    SCHEME.set(index);
    let colors = &mut gpui_base::Theme::global_mut(cx).tokens.colors;
    colors.foreground = rgb(TEXT).into();
    colors.muted_foreground = rgb(MUTED).into();
    colors.selection = rgb(ACTIVE).into();
}
pub fn preview(index: usize) -> impl Iterator<Item = gpui::Rgba> {
    [0, 7, 9, 10, 11]
        .into_iter()
        .map(move |i| gpui::rgb(COLORS[index][i]))
}
