use super::{Result, Session, SymbolMatch};

#[derive(Debug, PartialEq, Eq)]
pub enum Quicklink {
    Search(String),
    Show(String),
}

impl Quicklink {
    pub fn parse(url: &str) -> Option<Self> {
        // Only two literal routes, each with one form-encoded value. Don't normalize
        // paths or accept extra parameters, authorities or fragments.
        if url.len() > 3 * 4096 + 32 || url.contains(['#', '&']) {
            return None;
        }
        let rest = url.strip_prefix("quickref://")?;
        let (route, args) = rest.split_once('?').unwrap_or((rest, ""));
        let (action, raw): (fn(String) -> Self, _) = match route.strip_suffix('/').unwrap_or(route)
        {
            "search" if args.is_empty() => return Some(Self::Search(String::new())),
            "search" => (Self::Search, args.strip_prefix("q=")?),
            "show" => (Self::Show, args.strip_prefix("ref=")?),
            _ => return None,
        };
        for (i, _) in raw.match_indices('%') {
            if !raw
                .as_bytes()
                .get(i + 1..i + 3)?
                .iter()
                .all(u8::is_ascii_hexdigit)
            {
                return None;
            }
        }
        let value = percent_encoding::percent_decode_str(&raw.replace('+', " "))
            .decode_utf8()
            .ok()?
            .into_owned();
        if value.len() > 4096
            || value.chars().any(char::is_control)
            || (args.starts_with("ref=") && value.trim().is_empty())
        {
            return None;
        }
        Some(action(value))
    }
}

impl Session {
    pub fn open_quicklink(&mut self, link: Quicklink) -> Result<()> {
        self.cancel();
        let hit = match link {
            Quicklink::Search(query) => {
                let empty = query.trim().is_empty();
                self.search(false, query)?;
                if empty {
                    return Ok(());
                } // Never navigate to a recent by default.
                let Some(first) = self.picker.as_ref().and_then(|p| p.results.first()) else {
                    return Ok(());
                };
                first.hit.clone()
            }
            Quicklink::Show(target) => {
                let mut hits = self.db.show_candidates(&target)?;
                match hits.len() {
                    0 => return Err(format!("Installed symbol not found: {target}").into()),
                    1 => hits.pop().unwrap(),
                    _ => {
                        let results = hits
                            .into_iter()
                            .map(|hit| SymbolMatch {
                                hit,
                                ranges: vec![],
                            })
                            .collect();
                        self.set_picker(None, target, results, 0);
                        return Ok(());
                    }
                }
            }
        };
        // Ordinary Enter closes the picker. Only incoming searches keep it open.
        let picker = self.picker.take();
        let result = self.open(hit);
        self.picker = picker;
        result?;
        #[cfg(feature = "desktop")]
        if let Some(page) = &self.current {
            // Repeated links should reveal the anchor even after scrolling away.
            page.scroll.scroll_to(gpui::ListOffset {
                item_ix: page.target,
                offset_in_item: gpui::px(0.),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_opens_once_and_preserves_history_on_empty_or_missing_results() -> Result<()> {
        let mut session = Session::reference_fixture()?;
        let original = session.current.as_ref().unwrap().hit.id.clone();
        session.open_quicklink(Quicklink::Search("rotate".into()))?;
        let first = session.picker.as_ref().unwrap().results[0].hit.id.clone();
        assert_eq!(session.current.as_ref().unwrap().hit.id, first);
        session.cancel();
        for query in ["", "zzzzzznotinstalled"] {
            session.open_quicklink(Quicklink::Search(query.into()))?;
            assert_eq!(session.picker.as_ref().unwrap().query, query);
            assert_eq!(session.current.as_ref().unwrap().hit.id, first);
        }
        session.cancel();
        session.back();
        assert_eq!(session.current.as_ref().unwrap().hit.id, original);
        session.open_quicklink(Quicklink::Show(first.clone()))?;
        assert_eq!(session.current.as_ref().unwrap().hit.id, first);
        assert!(session.picker.is_none());
        Ok(())
    }

    #[test]
    fn ambiguous_show_offers_only_exact_candidates() -> Result<()> {
        use std::fs;
        let mut session = Session::fixtures()?;
        let pack = session.root.join("sample.quickref");
        fs::create_dir_all(pack.join("pages"))?;
        fs::write(
            pack.join("pages/index.html"),
            r#"<h2 id="a">First</h2><h2 id="b">Second</h2><h2 id="c">Runner</h2>"#,
        )?;
        fs::write(
            pack.join("manifest.json"),
            r#"{"format_version":1,"id":"sample","name":"Sample","version":"1","attribution":"Example"}"#,
        )?;
        fs::write(
            pack.join("symbols.json"),
            r#"[
            {"name":"run","kind":"Method","target":"index.html#a"},
            {"name":"run","kind":"Method","target":"index.html#b"},
            {"name":"runner","kind":"Method","target":"index.html#c"}]"#,
        )?;
        session.db.import(&pack)?;
        session.refresh()?;
        session.open_quicklink(Quicklink::Show("sample:run".into()))?;
        assert_eq!(session.current.as_ref().unwrap().hit.name, "rotate");
        let picker = session.picker.as_mut().unwrap();
        assert_eq!(picker.results.len(), 2);
        picker.move_down();
        let second = picker.results[1].hit.id.clone();
        session.commit()?;
        assert_eq!(session.current.as_ref().unwrap().hit.id, second);
        Ok(())
    }

    #[test]
    fn only_accepts_one_well_formed_argument() {
        assert_eq!(
            Quicklink::parse("quickref://search?q=rust%3AMap%3A%3Anew+%2B%26%C3%A9"),
            Some(Quicklink::Search("rust:Map::new +&é".into()))
        );
        assert_eq!(
            Quicklink::parse("quickref://show?ref=go@1:http.Get"),
            Some(Quicklink::Show("go@1:http.Get".into()))
        );
        for url in [
            "https://search?q=x",
            "quickref://search?q=a&q=b",
            "quickref://show?ref=",
            "quickref://search?q=%0A",
            "quickref://search?q=%FF",
            "quickref://search?q=%1",
            "quickref://search?q=x#y",
            "quickref://search?scope=go",
            "quickref://install?q=x",
            &format!("quickref://search?q={}", "a".repeat(4097)),
        ] {
            assert_eq!(Quicklink::parse(url), None, "{url}");
        }
    }
}
