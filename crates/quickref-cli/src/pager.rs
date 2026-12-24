use std::{
    env,
    io::{self, IsTerminal, Write},
    process::{Command, Stdio},
};
use textwrap::core::display_width;

fn exceeds_screen(text: &str, columns: usize, rows: usize) -> bool {
    // Leave a line for the prompt. A single line may wrap many times.
    let mut remaining = rows;
    for line in text.lines() {
        let height = display_width(line).div_ceil(columns).max(1);
        if height >= remaining {
            return true;
        }
        remaining -= height;
    }
    false
}

pub fn size() -> (usize, usize) {
    #[cfg(unix)]
    let size = rustix::termios::tcgetwinsize(io::stdout())
        .ok()
        .map(|s| (usize::from(s.ws_col), usize::from(s.ws_row)))
        .filter(|&(w, h)| w > 0 && h > 0);
    #[cfg(not(unix))]
    let size = None;
    size.unwrap_or((80, 24))
}

pub fn interactive() -> bool {
    io::stdout().is_terminal() && env::var("TERM").as_deref() != Ok("dumb")
}

/// Return false to print directly, including when a configured pager won't start.
pub fn display(text: &str) -> bool {
    if !interactive() {
        return false;
    }
    let (width, height) = size();
    if !exceeds_screen(text, width, height) {
        return false;
    }

    // Support quoted arguments, but never evaluate PAGER as shell code.
    let pager = env::var("PAGER").unwrap_or_else(|_| "less -RFX".into());
    let Some(words) = shlex::split(&pager) else {
        return false;
    };
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
    else {
        return false;
    };
    let result = child.stdin.take().unwrap().write_all(text.as_bytes());
    // Closing the pager early is normal; don't dump the rest of the page on quit.
    let exited = child.wait();
    exited.is_ok_and(|status| status.success() || status.code().is_none())
        && (result.is_ok() || result.is_err_and(|e| e.kind() == io::ErrorKind::BrokenPipe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_blank_and_wrapped_rows_in_terminal_columns() {
        assert!(!exceeds_screen("1234\n\n", 4, 3));
        assert!(exceeds_screen("1234\n\n5\n", 4, 3));
        assert!(exceeds_screen("1234文\nx", 4, 3));
        assert!(!exceeds_screen("文文\nx", 4, 3));
        assert!(!exceeds_screen("\x1b[1;36m文文\x1b[0m\nx", 4, 3));
    }
}
