//! Native, offline highlighting. Cache byte ranges and theme roles, not resolved colors.
use super::theme::*;
use gpui::HighlightStyle;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ops::Range,
};
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

pub type Spans = Vec<(Range<usize>, HighlightStyle)>;
type Tokens = Vec<(Range<usize>, u32)>;
const MAX_BYTES: usize = 16 * 1024;

const CAPTURES: &[(&str, u32)] = &[
    ("comment", MUTED),
    ("keyword", VIOLET),
    ("operator", VIOLET),
    ("string", GREEN),
    ("escape", ORANGE),
    ("number", ORANGE),
    ("constant", ORANGE),
    ("type", CYAN),
    ("constructor", CYAN),
    ("namespace", CYAN),
    ("function", BLUE),
    ("property", BLUE),
    ("attribute", CYAN),
    ("tag", VIOLET),
    ("variable.builtin", ORANGE),
    ("string.special.key", BLUE),
    ("label", ORANGE),
];

pub fn source_language(name: &str, id: &str) -> Option<&'static str> {
    name.split_whitespace()
        .next()
        .and_then(language)
        .or_else(|| id.split(['-', '~', ':']).next().and_then(language))
}

pub fn language(label: &str) -> Option<&'static str> {
    Some(match label.to_ascii_lowercase().as_str() {
        "rust" | "rs" => "rust",
        "ruby" | "rb" | "rails" | "rubyonrails" | "irb" => "ruby",
        "go" | "golang" => "go",
        "python" | "py" | "python3" => "python",
        "javascript" | "js" | "jsx" | "node.js" | "nodejs" => "js",
        "typescript" | "ts" => "ts",
        "tsx" => "tsx",
        "bash" | "sh" | "shell" => "bash",
        "c" => "c",
        "c++" | "cpp" | "cxx" => "cpp",
        "java" => "java",
        "json" => "json",
        "html" | "html5" => "html",
        "css" => "css",
        _ => return None,
    })
}

fn configuration(lang: &str) -> Option<HighlightConfiguration> {
    use tree_sitter_javascript as js;
    use tree_sitter_typescript as ts;
    // TypeScript and C++ ship incremental queries that extend the base grammar.
    let (grammar, queries): (_, &[&str]) = match lang {
        "rust" => (
            tree_sitter_rust::LANGUAGE,
            &[tree_sitter_rust::HIGHLIGHTS_QUERY],
        ),
        "ruby" => (
            tree_sitter_ruby::LANGUAGE,
            &[tree_sitter_ruby::HIGHLIGHTS_QUERY],
        ),
        "go" => (
            tree_sitter_go::LANGUAGE,
            &[tree_sitter_go::HIGHLIGHTS_QUERY],
        ),
        "python" => (
            tree_sitter_python::LANGUAGE,
            &[tree_sitter_python::HIGHLIGHTS_QUERY],
        ),
        "js" => (
            js::LANGUAGE,
            &[js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY],
        ),
        "ts" => (
            ts::LANGUAGE_TYPESCRIPT,
            &[ts::HIGHLIGHTS_QUERY, js::HIGHLIGHT_QUERY],
        ),
        "tsx" => (
            ts::LANGUAGE_TSX,
            &[
                ts::HIGHLIGHTS_QUERY,
                js::HIGHLIGHT_QUERY,
                js::JSX_HIGHLIGHT_QUERY,
            ],
        ),
        "bash" => (
            tree_sitter_bash::LANGUAGE,
            &[tree_sitter_bash::HIGHLIGHT_QUERY],
        ),
        "c" => (tree_sitter_c::LANGUAGE, &[tree_sitter_c::HIGHLIGHT_QUERY]),
        "cpp" => (
            tree_sitter_cpp::LANGUAGE,
            &[
                tree_sitter_cpp::HIGHLIGHT_QUERY,
                tree_sitter_c::HIGHLIGHT_QUERY,
            ],
        ),
        "java" => (
            tree_sitter_java::LANGUAGE,
            &[tree_sitter_java::HIGHLIGHTS_QUERY],
        ),
        "json" => (
            tree_sitter_json::LANGUAGE,
            &[tree_sitter_json::HIGHLIGHTS_QUERY],
        ),
        "html" => (
            tree_sitter_html::LANGUAGE,
            &[tree_sitter_html::HIGHLIGHTS_QUERY],
        ),
        "css" => (
            tree_sitter_css::LANGUAGE,
            &[tree_sitter_css::HIGHLIGHTS_QUERY],
        ),
        _ => return None,
    };
    let mut config =
        HighlightConfiguration::new(grammar.into(), lang, &queries.join("\n"), "", "").ok()?;
    config.configure(&CAPTURES.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    Some(config)
}

#[derive(Default)]
struct Cache {
    parser: Highlighter,
    grammars: HashMap<&'static str, Option<HighlightConfiguration>>,
    recent: VecDeque<(&'static str, String, Tokens)>,
}

impl Cache {
    fn parse(&mut self, lang: &'static str, code: &str) -> Option<Tokens> {
        let config = self
            .grammars
            .entry(lang)
            .or_insert_with(|| configuration(lang))
            .as_ref()?;
        let events = self
            .parser
            .highlight(config, code.as_bytes(), None, None, |_| None)
            .ok()?;
        let mut stack = Vec::new();
        let mut tokens = Tokens::new();
        for event in events {
            match event.ok()? {
                HighlightEvent::HighlightStart(id) => stack.push(CAPTURES[id.0].1),
                HighlightEvent::HighlightEnd => {
                    stack.pop()?;
                }
                HighlightEvent::Source { start, end } => {
                    if let Some(&role) = stack.last()
                        && start < end
                    {
                        code.get(start..end)?;
                        tokens.push((start..end, role));
                    }
                }
            }
        }
        Some(tokens)
    }

    fn tokens(&mut self, lang: &'static str, code: &str) -> &Tokens {
        if let Some(i) = self
            .recent
            .iter()
            .position(|(l, s, _)| *l == lang && s == code)
        {
            return &self.recent[i].2;
        }
        let tokens = self.parse(lang, code).unwrap_or_default();
        self.recent.push_front((lang, code.into(), tokens));
        self.recent.truncate(64);
        &self.recent[0].2
    }
}

pub fn highlights(lang: Option<&'static str>, code: &str) -> Spans {
    thread_local! { static CACHE: RefCell<Cache> = RefCell::default(); }
    let Some(lang) = lang.filter(|_| code.len() <= MAX_BYTES) else {
        return vec![];
    };
    CACHE.with_borrow_mut(|cache| {
        cache
            .tokens(lang, code)
            .iter()
            .map(|(range, role)| {
                (
                    range.clone(),
                    HighlightStyle {
                        color: Some(rgb(*role).into()),
                        ..Default::default()
                    },
                )
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_queries_match_their_grammars() {
        for lang in [
            "rust", "go", "python", "js", "ts", "tsx", "bash", "c", "cpp", "java", "json", "html",
            "css", "ruby",
        ] {
            assert!(configuration(lang).is_some(), "invalid {lang} query");
        }
    }

    #[test]
    fn rails_sources_and_ruby_blocks_share_highlighting() {
        for lang in [
            source_language("Ruby on Rails API", "web-example"),
            source_language("Rails Guides", "web-example"),
            source_language("Custom", "rails~8.0"),
            language("rb"),
            language("ruby"),
        ] {
            assert_eq!(lang, Some("ruby"));
            assert!(
                !highlights(
                    lang,
                    "class Post < ApplicationRecord\n  has_many :comments\nend"
                )
                .is_empty()
            );
        }
    }

    #[test]
    fn language_specific_ranges_preserve_utf8() {
        let mut cache = Cache::default();
        for (lang, code, token, role) in [
            ("ruby", "def greet(name)\n  puts 'Olá'\nend", "def", VIOLET),
            ("python", "print('λ') # café", "# café", MUTED),
            ("rust", "let s = r#\"// λ\"#;", "r#\"// λ\"#", GREEN),
            ("go", "func main() {}", "func", VIOLET),
            ("ts", "interface Point { x: number }", "interface", VIOLET),
            ("js", "const π = 3.14;", "3.14", ORANGE),
            ("bash", "echo ok # done", "# done", MUTED),
        ] {
            let spans = cache.tokens(lang, code);
            assert!(spans.windows(2).all(|w| w[0].0.end <= w[1].0.start));
            assert!(
                spans
                    .iter()
                    .any(|(r, c)| &code[r.clone()] == token && *c == role),
                "{lang}: {spans:?}"
            );
        }
        assert!(highlights(language("text"), "let x = 1;").is_empty());
        assert!(highlights(language("rust"), &"x".repeat(MAX_BYTES + 1)).is_empty());
    }
}
