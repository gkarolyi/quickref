//! Start Doing Graph Theory uses publisher CSS counters for chapter and figure
//! numbers, and repeats the two halves of its breadcrumb at the end of a page.
use super::{Builder, Page, attribute, class, escape, first, join, label, text};
use crate::{Result, format, invalid, notation};
use scraper::{ElementRef, Selector};
use std::fmt::Write;
use url::Url;

#[derive(Default)]
pub(super) struct Counters {
    chapter: Option<String>,
    section: usize,
    figure: usize,
    subfigure: usize,
    breadcrumb: bool,
}

fn chapter_number(style: &str) -> Option<String> {
    let number = style.split(';').find_map(|declaration| {
        let (key, value) = declaration.split_once(':')?;
        let mut words = value.split_whitespace();
        if key.trim() != "counter-set" || words.next()? != "chapter" {
            return None;
        }
        words.next()?.parse::<u32>().ok()
    })?;
    // The publisher's chapter-style range maps the appendices to A, B, C.
    Some(match number {
        29..=31 => char::from(b'A' + (number - 29) as u8).to_string(),
        _ => number.to_string(),
    })
}

impl Counters {
    pub(super) fn prefix(&mut self, el: ElementRef<'_>) -> Option<String> {
        match el.value().name() {
            "body" => self.chapter = chapter_number(el.attr("style")?),
            "h1" if class(el, "chapter-title") => {
                return Some(format!("{}. ", self.chapter.as_ref()?));
            }
            "h2" if class(el, "chapter-section") => {
                self.section += 1;
                return Some(format!("{}.{} ", self.chapter.as_ref()?, self.section));
            }
            "figure" if class(el, "bookfig") || class(el, "bonusfig") => self.subfigure = 0,
            "figcaption" => {
                let figure = el.parent().and_then(ElementRef::wrap)?;
                if class(figure, "booksubfig") {
                    self.subfigure += 1;
                    let letter = b"abcdefghijklmnopqrstuvwxyz".get(self.subfigure - 1)?;
                    return Some(format!("({}) ", char::from(*letter)));
                }
                if class(figure, "bookfig") || class(figure, "bonusfig") {
                    self.figure += 1;
                    if class(figure, "bonusfig") {
                        return Some(format!("Figure {}: ", self.figure));
                    }
                    return Some(format!(
                        "Figure {}.{}: ",
                        self.chapter.as_ref()?,
                        self.figure
                    ));
                }
            }
            _ => (),
        }
        None
    }
}

// Keep source TeX in the page, but use searchable Unicode in symbol names.
pub(super) fn symbol_text(out: &mut String, el: ElementRef<'_>, value: &str) {
    if crate::render::math_mode(el.value()).is_some() {
        out.push_str(&notation::plain(notation::strip_delimiters(value)));
    } else {
        out.push_str(value);
    }
}

fn term(el: ElementRef<'_>) -> String {
    let mut out = String::new();
    for child in el.descendants() {
        if let Some(text) = child.value().as_text()
            && let Some(parent) = child.parent().and_then(ElementRef::wrap)
        {
            symbol_text(&mut out, parent, text);
        }
    }
    label(&out)
}

pub(super) fn statement(el: ElementRef<'_>) -> Option<&'static str> {
    if el.value().name() != "div" {
        return None;
    }
    el.value().classes().find_map(|class| {
        Some(match class {
            "defn" => "Definition",
            "lemma" => "Lemma",
            "theorem" => "Theorem",
            "corollary" => "Corollary",
            "prop" => "Proposition",
            "claim" => "Claim",
            "problem" => "Problem",
            _ => return None,
        })
    })
}

pub(super) fn symbol(el: ElementRef<'_>, visible: &str, kind: &str) -> Option<(String, String)> {
    let number = term(first(el, "strong")?);
    let visible = label(visible);
    let statement = visible
        .strip_prefix(&number)?
        .trim_start_matches('.')
        .trim_start();
    let mut description = String::new();
    if kind == "Definition" {
        description = el
            .select(&Selector::parse("em strong").unwrap())
            .map(term)
            .collect::<Vec<_>>()
            .join(", ");
    } else if let Some((name, _)) = statement.strip_prefix('(').and_then(|s| s.split_once(").")) {
        description = name.to_owned();
    }
    if description.is_empty() {
        description = statement.to_owned();
    }
    let mut name = number;
    if !description.is_empty() {
        name.push_str(": ");
        name.extend(description.chars().take(110));
        if description.chars().nth(110).is_some() {
            name.push('…');
        }
    }
    Some((name, kind.to_owned()))
}

pub(super) struct Entry {
    level: u8,
    title: String,
    url: Url,
}

impl Builder<'_> {
    pub(super) fn breadcrumb(&mut self, el: ElementRef<'_>, depth: usize) -> Result<()> {
        if self.vertex.breadcrumb {
            return Ok(());
        }
        self.vertex.breadcrumb = true;
        self.page.html.push_str("<p>");
        let mut separator = "";
        for list in std::iter::once(el)
            .chain(el.next_siblings().filter_map(ElementRef::wrap))
            .take_while(|list| class(*list, "breadcrumb"))
        {
            for item in list
                .child_elements()
                .filter(|item| !class(*item, "missing"))
            {
                self.page.html.push_str(separator);
                separator = " / ";
                if let Some(link) = first(item, "a[href]") {
                    self.element(link, depth + 1, Some("p"), None)?;
                } else {
                    escape(&mut self.page.html, &text(item));
                }
            }
        }
        self.page.html.push_str("</p>");
        Ok(())
    }

    // Use the publisher's order, not crawl order. Keep the same labels on the
    // visible contents page and in the local, heading-based reader outline.
    pub(super) fn contents(&mut self, el: ElementRef<'_>) -> Result<()> {
        const PARTS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        let mut part = 0;
        let mut chapter_number = 0;
        let mut appendix = 0;
        let mut chapter = String::new();
        let mut section = 0;
        for link in el.select(&Selector::parse("li > a[href]").unwrap()) {
            let Some(item) = link.parent().and_then(ElementRef::wrap) else {
                continue;
            };
            let (level, prefix) = if class(item, "part") {
                part += 1;
                let number = PARTS
                    .get(part - 1)
                    .map_or_else(|| part.to_string(), |s| s.to_string());
                (1, format!("{number}. "))
            } else if class(item, "chapter") || class(item, "appendix") {
                chapter = if class(item, "appendix") {
                    appendix += 1;
                    ('A'..='Z')
                        .nth(appendix - 1)
                        .map_or_else(|| appendix.to_string(), |c| c.to_string())
                } else {
                    chapter_number += 1;
                    chapter_number.to_string()
                };
                section = 0;
                (2, format!("{chapter}. "))
            } else if class(item, "section") {
                section += 1;
                (3, format!("{chapter}.{section} "))
            } else {
                continue;
            };
            let Some(url) = link.attr("href").and_then(|href| join(self.base, href)) else {
                continue;
            };
            let title = prefix + &term(link);
            self.page.html.push_str("<p><a");
            self.page
                .slots
                .push((self.page.html.len(), "href", url.clone()));
            self.page.html.push('>');
            escape(&mut self.page.html, &title);
            self.page.html.push_str("</a></p>");
            self.text.push_str(&title);
            self.page.book.push(Entry { level, title, url });
            if self.page.html.len() > format::MAX_HTML as usize {
                return Err(invalid("Book contents exceed the reader limit"));
            }
        }
        Ok(())
    }
}

impl Page {
    pub(in super::super) fn book_html(
        &self,
        resolve: &dyn Fn(&Url) -> Option<String>,
    ) -> Result<Option<String>> {
        let mut html = String::new();
        for Entry { level, title, url } in &self.book {
            let Some(path) = resolve(url).filter(|target| !target.contains(':')) else {
                continue;
            };
            let _ = write!(html, "<h{level}><a");
            attribute(&mut html, "href", &path);
            html.push('>');
            escape(&mut html, title);
            let _ = writeln!(html, "</a></h{level}>");
            if html.len() > format::MAX_HTML as usize {
                return Err(invalid("Book outline exceeds the reader limit"));
            }
        }
        Ok((!html.is_empty()).then_some(html))
    }
}
