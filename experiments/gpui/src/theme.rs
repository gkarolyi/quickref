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
