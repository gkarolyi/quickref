//! Interactive output only. Strip controls from library data before adding our own SGR.
use crate::{Symbol, pager, text};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{fmt::Write, sync::LazyLock};
use syntect::{
    easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet, util::LinesWithEndings,
};
use textwrap::core::display_width;

const RESET: &str = "\x1b[0m";
const MUTED: &str = "\x1b[2m";
const TITLE: &str = "\x1b[1;36m";
const BOLD: &str = "\x1b[1m";
const CODE: &str = "\x1b[33m";

pub fn enabled() -> bool {
    pager::interactive() && std::env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())
}

fn field(s: &str) -> String {
    text::terminal(s.to_owned()).replace(['\n', '\t'], " ")
}

pub fn sources(sources: &[quickref_core::Source]) -> String {
    columns(
        ["Source ID", "Version", "Docset"],
        sources.iter().map(|s| {
            [
                format!("{TITLE}{}{RESET}", field(&s.id)),
                format!("{MUTED}{}{RESET}", field(&s.version)),
                field(&s.name),
            ]
        }),
        pager::size().0,
    )
}

pub fn hits(hits: &[Symbol]) -> String {
    columns(
        ["Reference", "Kind", "Source", "ID"],
        hits.iter().map(|s| {
            let h = &s.hit;
            let prefix = s.reference.strip_suffix(&h.name).unwrap_or_default();
            [
                format!(
                    "{MUTED}{}{RESET}{TITLE}{}{RESET}",
                    field(prefix),
                    field(&h.name)
                ),
                field(&h.kind),
                format!("{} {}", field(&h.source), field(&h.version)),
                format!("{MUTED}{}{RESET}", field(&h.id)),
            ]
        }),
        pager::size().0,
    )
}

fn columns<const N: usize>(
    head: [&str; N],
    rows: impl Iterator<Item = [String; N]>,
    width: usize,
) -> String {
    let mut widths = head.map(display_width);
    let rows: Vec<_> = rows
        .inspect(|row| {
            for (w, value) in widths.iter_mut().zip(row) {
                *w = (*w).max(display_width(value));
            }
        })
        .collect();
    let mut out = String::new();
    if widths.iter().sum::<usize>() + 2 * (N - 1) > width {
        // Keep long references intact for copying instead of truncating them.
        for row in rows {
            let _ = writeln!(out, "{}\n  {}", row[0], row[1..].join(" · "));
        }
    } else {
        let header = head.map(|s| format!("{BOLD}{s}{RESET}"));
        for row in std::iter::once(header).chain(rows) {
            for (i, value) in row.iter().enumerate() {
                out.push_str(value);
                if i + 1 < N {
                    out.push_str(&" ".repeat(widths[i] + 2 - display_width(value)));
                }
            }
            out.push('\n');
        }
    }
    out
}

pub fn page(symbol: &Symbol, location: &str, attribution: &str, markdown: &str) -> String {
    let width = pager::size().0.min(100);
    let mut out = format!(
        "{TITLE}{}{RESET}  {MUTED}{} · {} · {}{RESET}\n{MUTED}{}{RESET}\n\n",
        field(&symbol.reference),
        field(&symbol.hit.kind),
        field(&symbol.hit.source),
        field(&symbol.hit.id),
        field(location)
    );
    out.push_str(&render(markdown, width));
    let _ = writeln!(
        out,
        "\n{MUTED}{}{RESET}",
        textwrap::fill(&field(attribution), width)
    );
    out
}

fn render(markdown: &str, width: usize) -> String {
    let mut events = Parser::new_ext(markdown, Options::ENABLE_TABLES);
    let mut out = String::new();
    let mut line = String::new();
    let mut lists = Vec::new();
    let mut quotes = 0usize;
    let mut styles = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                let mut code = String::new();
                for e in events.by_ref() {
                    match e {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(s) => code.push_str(&s),
                        _ => {}
                    }
                }
                flush(&mut out, &mut line, width);
                code_block(&mut out, &field(lang), &text::terminal(code));
            }
            Event::Start(Tag::Table(_)) => table(&mut out, &mut events, width),
            Event::Start(Tag::List(n)) => lists.push(n),
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                if lists.is_empty() {
                    out.push('\n');
                }
            }
            Event::Start(Tag::Item) => {
                if !line.is_empty() {
                    flush(&mut out, &mut line, width);
                }
                line.push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                if let Some(Some(n)) = lists.last_mut() {
                    let _ = write!(line, "{TITLE}{n}.{RESET} ");
                    *n = n.saturating_add(1);
                } else {
                    let _ = write!(line, "{TITLE}•{RESET} ");
                }
            }
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes = quotes.saturating_sub(1),
            Event::Start(Tag::Paragraph) if quotes > 0 => line.push_str("│ "),
            Event::Start(tag) => {
                let style = match tag {
                    Tag::Heading {
                        level: HeadingLevel::H1,
                        ..
                    } => "\x1b[1;4;36m",
                    Tag::Heading {
                        level: HeadingLevel::H2,
                        ..
                    } => TITLE,
                    Tag::Heading { .. } | Tag::Strong => BOLD,
                    Tag::Emphasis => "\x1b[3m",
                    Tag::Link { .. } => "\x1b[4;34m",
                    _ => continue,
                };
                styles.push(style);
                line.push_str(style);
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Link) => {
                styles.pop();
                line.push_str(RESET);
                line.push_str(&styles.concat());
            }
            Event::End(end @ (TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::Item)) => {
                if matches!(end, TagEnd::Heading(_)) {
                    styles.clear();
                    line.push_str(RESET);
                }
                flush(&mut out, &mut line, width);
                if lists.is_empty() {
                    out.push('\n');
                }
            }
            Event::Code(s) => {
                let _ = write!(line, "{CODE}{}{RESET}{}", field(&s), styles.concat());
            }
            // Markdown character references can decode to controls after HTML sanitization.
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => line.push_str(&field(&s)),
            Event::SoftBreak => line.push(' '),
            Event::HardBreak => flush(&mut out, &mut line, width),
            Event::Rule => {
                let _ = writeln!(out, "{MUTED}{}{RESET}\n", "─".repeat(width));
            }
            _ => {}
        }
    }
    flush(&mut out, &mut line, width);
    out
}

fn flush(out: &mut String, line: &mut String, width: usize) {
    if !line.is_empty() {
        out.push_str(&textwrap::fill(&*line, width));
        out.push('\n');
        line.clear();
    }
}

fn table<'a>(out: &mut String, events: &mut impl Iterator<Item = Event<'a>>, width: usize) {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut widths = Vec::new();
    for event in events {
        match event {
            Event::End(TagEnd::Table) => break,
            Event::Text(s) | Event::Code(s) => cell.push_str(&field(&s)),
            Event::End(TagEnd::TableCell) => {
                let col = row.len();
                if widths.len() <= col {
                    widths.push(0);
                }
                widths[col] = widths[col].max(display_width(&cell));
                row.push(std::mem::take(&mut cell));
            }
            Event::End(TagEnd::TableRow | TagEnd::TableHead) => rows.push(std::mem::take(&mut row)),
            _ => {}
        }
    }
    let fits = widths.iter().sum::<usize>() + widths.len().saturating_sub(1) * 3 <= width;
    // Avoid repeating large prose headers for every row on narrow screens.
    let stack = rows.len() > 1 && rows[0].iter().all(|s| s.len() <= 80);
    for (i, row) in rows.iter().enumerate() {
        if !fits {
            if !stack {
                let _ = writeln!(out, "{}", textwrap::fill(&row.join(" │ "), width));
            } else if i > 0 {
                for (label, value) in rows[0].iter().zip(row) {
                    let _ = writeln!(
                        out,
                        "{}",
                        textwrap::fill(&format!("{BOLD}{label}:{RESET} {value}"), width)
                    );
                }
                out.push('\n');
            }
            continue;
        }
        if i == 0 {
            out.push_str(BOLD);
        }
        for (j, value) in row.iter().enumerate() {
            out.push_str(value);
            if j + 1 < row.len() {
                out.push_str(&" ".repeat(widths[j] - display_width(value)));
                out.push_str(" │ ");
            }
        }
        if i == 0 {
            out.push_str(RESET);
        }
        out.push('\n');
    }
    out.push('\n');
}

fn code_block(out: &mut String, lang: &str, code: &str) {
    static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
    static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);
    if !lang.is_empty() {
        let _ = writeln!(out, "  {MUTED}{lang}{RESET}");
    }
    // Bound highlighting cost on generated files. Keep every line even on parser failure.
    let mut highlighter = (!lang.is_empty() && code.len() <= 16 * 1024)
        .then(|| SYNTAX.find_syntax_by_token(lang))
        .flatten()
        .map(|syntax| HighlightLines::new(syntax, &THEMES.themes["base16-ocean.dark"]));
    for line in LinesWithEndings::from(code) {
        out.push_str("  ");
        if let Some(parts) = highlighter
            .as_mut()
            .and_then(|h| h.highlight_line(line, &SYNTAX).ok())
        {
            for (style, part) in parts {
                // Map the theme's token palette to the terminal's own ANSI colors.
                let c = style.foreground;
                let color = match (c.r, c.g, c.b) {
                    (180, 142, 173) => "\x1b[35m",
                    (163, 190, 140) => "\x1b[32m",
                    (143, 161, 179) => "\x1b[34m",
                    (150, 181, 180) | (235, 203, 139) => "\x1b[36m",
                    (208, 135, 112) => CODE,
                    (191, 97, 106) => "\x1b[31m",
                    (101, 115, 126) => MUTED,
                    _ => "",
                };
                if color.is_empty() {
                    out.push_str(part.trim_end_matches('\n'));
                } else {
                    let _ = write!(out, "{color}{}{RESET}", part.trim_end_matches('\n'));
                }
            }
        } else {
            out.push_str(line.trim_end_matches('\n'));
        }
        out.push('\n');
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_measure_visible_width_and_keep_long_references() {
        let row = [format!("{TITLE}文{RESET}"), "v1".into()];
        let wide = columns(["Name", "Version"], [row.clone()].into_iter(), 40);
        assert!(wide.contains(&format!("{}{RESET}    v1", '文')));
        let narrow = columns(["Name", "Version"], [row.clone()].into_iter(), 8);
        assert_eq!(narrow, format!("{}\n  v1\n", row[0]));
        assert_eq!(field("doc\x1b[2J\nname"), "doc[2J name");
    }

    #[test]
    fn terminal_renders_headings_links_lists_and_highlighted_code() {
        let out = render(
            "## Read\n\nSee [docs](#here) and `x`.\n\n* first\n* second\n\n```rust\nfn main() {\n    let x = 42;\n}\n```",
            80,
        );
        assert!(out.contains(&format!("{TITLE}Read{RESET}")));
        assert!(out.contains("\x1b[4;34mdocs") && out.contains("\x1b[33mx"));
        assert!(out.contains('•'));
        assert!(
            out.contains("\x1b[35mfn") && out.contains("\x1b[33m42"),
            "{out:?}"
        );
    }

    #[test]
    fn wraps_prose_and_formats_wide_tables_without_emitting_untrusted_controls() {
        let md = "Hello **world** today.\n\n| Method | Result |\n| --- | --- |\n| run | Hello |\n\n&#27;[2J";
        let wide = render(md, 80);
        assert!(wide.contains("Method │ Result") && wide.contains("run    │ Hello"));
        let narrow = render(md, 12);
        assert!(narrow.contains("\ntoday.") && narrow.contains("Method:"));
        assert!(!narrow.contains("\x1b[2J"));
    }
}
