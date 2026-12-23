//! Preserve searchable text in the block index. Typeset only visible formulas,
//! from inert source, without running scripts or accepting SVG from a docset.
use quickref_core::notation::{plain, strip_delimiters};
use regex::{Captures, Regex};
use std::{borrow::Cow, sync::LazyLock};

// The core serializer only produces these four escapes. Decode exactly once.
fn decode(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn normalize(html: &str) -> Cow<'_, str> {
    static SPAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<span([^>]*) data-math="(inline|display)">([^<]*)</span>"#).unwrap()
    });
    if !html.contains("data-math=") {
        return Cow::Borrowed(html);
    }
    SPAN.replace_all(html, |c: &Captures| {
        let source = decode(&c[3]);
        let tex = strip_delimiters(&source).trim();
        let label = escape(&plain(tex));
        let display = &c[2] == "display";
        if tex.len() > 768 || !display && !tex.contains(['\\', '_', '^', '{']) {
            return format!("<span{}>{label}</span>", &c[1]);
        }
        format!(
            r#"<span{} data-formula="{}:{}">{label}</span>"#,
            &c[1],
            &c[2],
            escape(tex)
        )
    })
}

#[cfg(feature = "desktop")]
mod raster {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use resvg::{tiny_skia, usvg};
    use std::{cell::RefCell, collections::HashMap, sync::Arc};

    struct Formula {
        width: f32,
        height: f32,
        src: String,
    }
    type Cache = HashMap<String, Option<Arc<Formula>>>;
    thread_local! { static CACHE: RefCell<Cache> = RefCell::default(); }

    // Restrict untrusted input to notation: no macros, document commands,
    // arbitrary environments, dimensions or external resources.
    fn allowed(tex: &str) -> bool {
        const COMMANDS: &str = "alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi pi rho sigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Phi Psi Omega ell infty partial forall exists emptyset varnothing in notin ni subset subseteq supset supseteq cap cup setminus bigcup bigcap cdot cdots ldots vdots ddots dots times div pm mp circ ast star oplus otimes approx equiv ge geq le leq ne neq sim simeq cong propto mid parallel perp neg wedge vee land lor to gets mapsto rightarrow leftarrow Rightarrow Leftarrow Leftrightarrow leftrightarrow iff implies xleftarrow xrightarrow lfloor rfloor lceil rceil langle rangle lvert rvert vert Vert colon bmod pmod mod deg det log lg ln lim max min sin cos tan exp sum prod int frac tfrac dfrac binom sqrt overline underline overrightarrow underbrace bar hat vec tilde text textrm mathrm mathit mathbf mathcal mathbb mathsf operatorname phantom quad qquad left right big Big bigl bigr hline sqcup sqcap";
        let mut depth = 0;
        if tex.is_empty()
            || tex.len() > 768
            || tex.contains(['#', '%'])
            || tex.starts_with('<') && tex.contains("math")
        {
            return false;
        }
        for ch in tex.chars() {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => (),
            }
            if !(0..=12).contains(&depth) {
                return false;
            }
        }
        static COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([a-zA-Z]+|.)").unwrap());
        depth == 0
            && COMMAND.captures_iter(tex).enumerate().all(|(i, c)| {
                let cmd = &c[1];
                i < 64
                    && match cmd {
                        "begin" | "end" => [
                            "{array}",
                            "{matrix}",
                            "{pmatrix}",
                            "{bmatrix}",
                            "{cases}",
                            "{aligned}",
                        ]
                        .iter()
                        .any(|env| tex[c.get(0).unwrap().end()..].starts_with(env)),
                        _ => {
                            "{}|,;! :\\_".contains(cmd)
                                || COMMANDS.split_ascii_whitespace().any(|s| s == cmd)
                        }
                    }
            })
    }

    fn typeset(tex: &str, display: bool) -> Option<Formula> {
        if !allowed(tex) {
            return None;
        }
        let equation = mathra::convert(
            tex,
            &mathra::Options {
                display,
                strict: true,
                ..Default::default()
            },
        )
        .ok()?;
        let svg = equation.svg.replace("currentColor", "#d4def9");
        let options = usvg::Options {
            font_size: if display { 40. } else { 35. },
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(&svg, &options).ok()?;
        let w = tree.size().width().ceil();
        let h = tree.size().height().ceil();
        if w > 4096. || h > 1024. || w * h > 1024. * 1024. {
            return None;
        }
        let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32)?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        let png = pixmap.encode_png().ok()?;
        if png.len() > 64 * 1024 {
            return None;
        }
        Some(Formula {
            width: w / 2.,
            height: h / 2.,
            src: STANDARD.encode(png),
        })
    }

    pub fn rich(html: &str, scale: f32) -> String {
        static SPAN: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"<span[^>]* data-formula="(inline|display):([^"]*)">([^<]*)</span>"#)
                .unwrap()
        });
        if !html.contains("data-formula=") {
            return html.to_owned();
        }
        let mut budget: usize = 1024 * 1024;
        let mut remaining = 128;
        SPAN.replace_all(html, |c: &Captures| {
            let display = &c[1] == "display";
            let fallback = || c[3].to_string();
            if remaining == 0 || budget == 0 {
                return fallback();
            }
            remaining -= 1;
            let Some(f) = CACHE.with_borrow_mut(|cache| {
                if cache.len() >= 256 {
                    cache.clear();
                }
                cache.entry(format!("{}:{}", &c[1], &c[2])).or_insert_with(|| {
                    std::panic::catch_unwind(|| typeset(&decode(&c[2]), display))
                        .ok().flatten().map(Arc::new)
                }).clone()
            }) else {
                return fallback();
            };
            if f.src.len() > budget {
                return fallback();
            }
            budget -= f.src.len();
            // GPUI Base interprets a direct <img> child as a standalone block.
            // Keep inline images in the surrounding text run, even at line start.
            let (start, end) = if display {
                ("<br>", "<br>")
            } else {
                ("<span>&#8288;", "&#8288;</span>")
            };
            format!(
                r#"{start}<img src="data:image/png;base64,{}" width="{}" height="{}" alt="{}" align="middle">{end}"#,
                f.src,
                (f.width * scale).ceil(),
                (f.height * scale).ceil(),
                escape(&decode(&c[3]))
            )
        }).into_owned()
    }
}

#[cfg(feature = "desktop")]
pub use raster::rich;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_text_survives_without_evaluating_markup() {
        let s = normalize(
            r#"<p><span data-math="inline">\(x &lt; y\)</span> <span data-math="inline">\(Q_2\)</span></p>"#,
        );
        assert!(s.contains("&lt;") && s.contains("Q₂"), "{s}");
        assert!(!s.contains("\\("));
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn typesets_book_notation_but_not_user_commands() {
        for tex in [
            r"Q_n",
            r"\sum_{v \in V(G)} \deg_G(v) = 2 |E(G)|.",
            r"\begin{array}{r|cc}\text{vertex} &amp; 0 &amp; 1 \\ \hline \varphi(x) &amp; 1 &amp; 0\end{array}",
        ] {
            let s =
                normalize(&format!(r#"<span data-math="display">\[{tex}\]</span>"#)).into_owned();
            assert!(rich(&s, 1.).contains("data:image/png;base64,"), "{s}");
        }
        assert_eq!(
            rich(
                r#"<span data-formula="display:\def\X{test}">fallback</span>"#,
                1.
            ),
            "fallback"
        );
    }
}
