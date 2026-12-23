//! Readable plain text for common TeX notation, not a TeX interpreter.

/// Remove a matching pair of MathJax inline or display delimiters.
pub fn strip_delimiters(input: &str) -> &str {
    let trimmed = input.trim();
    [(r"\(", r"\)"), (r"\[", r"\]")]
        .into_iter()
        .find_map(|(open, close)| trimmed.strip_prefix(open)?.strip_suffix(close))
        .unwrap_or(input)
}

/// Convert a formula without delimiters. Preserve the source rather than guess at
/// unsupported commands, malformed input, or unusually large or deep formulas.
pub fn plain(tex: &str) -> String {
    let mut rest = tex;
    if tex.len() <= 16 * 1024
        && let Some(text) = sequence(&mut rest, 0)
        && rest.is_empty()
    {
        return text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    tex.to_owned()
}

fn sequence(input: &mut &str, depth: usize) -> Option<String> {
    let mut out = String::new();
    while let Some(i) = input.find(['{', '}', '\\', '^', '_', '&']) {
        out.push_str(&input[..i]);
        *input = &input[i..];
        if input.starts_with('}') {
            return Some(out);
        }
        out.push_str(&atom(input, depth)?);
    }
    out.push_str(input);
    *input = "";
    Some(out)
}

// Arguments can be a group, a single character, or another command (e.g. \frac12,
// \mathcal L, x^\prime). Bound every descent, not just nesting in braces.
fn atom(input: &mut &str, depth: usize) -> Option<String> {
    if depth >= 32 {
        return None;
    }
    *input = input.trim_start();
    let c = input.chars().next()?;
    *input = &input[c.len_utf8()..];
    match c {
        '}' => return None,
        '{' => {
            let group = sequence(input, depth + 1)?;
            *input = input.strip_prefix('}')?;
            return Some(group);
        }
        '_' | '^' => return Some(script(c, &atom(input, depth + 1)?)),
        '&' => return Some(" | ".into()),
        '\\' => (),
        _ => return Some(c.to_string()),
    }

    let len = input.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (name, rest) = input.split_at(len.max(input.chars().next()?.len_utf8()));
    *input = match name {
        "lfloor" | "lceil" | "langle" | "lvert" => rest.trim_start(),
        _ => rest,
    };
    let mut arg = || atom(input, depth + 1);
    Some(match name {
        "text" | "mathrm" | "mathbf" | "operatorname" | "underbrace" | "underline" => arg()?,
        "mathbb" | "mathcal" => {
            let alphabet = if name == "mathbb" {
                "𝔸𝔹ℂ𝔻𝔼𝔽𝔾ℍ𝕀𝕁𝕂𝕃𝕄ℕ𝕆ℙℚℝ𝕊𝕋𝕌𝕍𝕎𝕏𝕐ℤ"
            } else {
                "𝒜ℬ𝒞𝒟ℰℱ𝒢ℋℐ𝒥𝒦ℒℳ𝒩𝒪𝒫𝒬ℛ𝒮𝒯𝒰𝒱𝒲𝒳𝒴𝒵"
            };
            translate(&arg()?, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", alphabet)?
        }
        "frac" | "dfrac" | "tfrac" => {
            let ratio = format!("{}/{}", factor(arg()?), factor(arg()?));
            if input.starts_with(['(', '|', '^', '_']) || input.starts_with(char::is_alphanumeric) {
                format!("({ratio})")
            } else {
                ratio
            }
        }
        "binom" => format!("C({}, {})", arg()?, arg()?),
        "sqrt" => format!("√({})", arg()?),
        "pmod" => format!("(mod {})", arg()?),
        "overline" | "bar" => {
            let value = arg()?;
            if value.chars().all(char::is_alphabetic) {
                value.chars().flat_map(|c| [c, '\u{305}']).collect()
            } else {
                format!("bar({value})")
            }
        }
        "overrightarrow" | "vec" => format!("vec({})", arg()?),
        "xrightarrow" => format!("–[{}]→", arg()?),
        "xleftarrow" => format!("←[{}]–", arg()?),
        "phantom" => {
            arg()?;
            "___".into()
        }
        "color" => {
            arg()?;
            String::new()
        }
        "begin" if arg()? == "array" => {
            arg()?; // Column alignment.
            String::new()
        }
        "end" if arg()? == "array" => String::new(),
        _ => symbol(name)?.to_owned(),
    })
}

fn factor(value: String) -> String {
    if value.chars().count() == 1 || value.bytes().all(|b| b.is_ascii_digit()) {
        value
    } else {
        format!("({value})")
    }
}

fn script(marker: char, value: &str) -> String {
    let (source, target) = if marker == '_' {
        (
            "0123456789+-=()aehijklmnoprstuvx",
            "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ",
        )
    } else {
        (
            "0123456789+-=()abcdefghijklmnoprstuvwxyz∘′",
            "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻ°′",
        )
    };
    translate(value, source, target).unwrap_or_else(|| format!("{marker}({value})"))
}

fn translate(value: &str, source: &str, target: &str) -> Option<String> {
    value
        .chars()
        .map(|c| {
            let i = source.chars().position(|s| s == c)?;
            target.chars().nth(i)
        })
        .collect()
}

fn symbol(name: &str) -> Option<&str> {
    Some(match name {
        "{" | "}" | "_" | "%" | "&" | "#" | "$" | "deg" | "min" | "max" | "log" | "exp" | "sin"
        | "cos" => name,
        "left" | "right" | "big" | "Big" | "!" | "hline" => "",
        " " | "," | ";" | ":" | "quad" | "qquad" => " ",
        "\\" => "; ",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        "ell" => "ℓ",
        "colon" => ":",
        "dots" | "ldots" => "…",
        "cdots" => "⋯",
        "oplus" => " ⊕ ",
        "cdot" => " · ",
        "circ" => "∘",
        "times" => " × ",
        "pm" => "±",
        "sum" => "∑",
        "prod" => "∏",
        "partial" => "∂",
        "infty" => "∞",
        "prime" => "′",
        "bmod" | "mod" => "mod",
        "le" | "leq" => " ≤ ",
        "ge" | "geq" => " ≥ ",
        "ne" | "neq" => " ≠ ",
        "approx" => " ≈ ",
        "equiv" => " ≡ ",
        "sim" => "∼",
        "cong" => "≅",
        "in" => " ∈ ",
        "notin" => " ∉ ",
        "subseteq" => " ⊆ ",
        "subset" => " ⊂ ",
        "supseteq" => " ⊇ ",
        "supset" => " ⊃ ",
        "emptyset" | "varnothing" => "∅",
        "cup" => " ∪ ",
        "cap" => " ∩ ",
        "bigcup" => "⋃",
        "bigcap" => "⋂",
        "setminus" => " ∖ ",
        "forall" => "∀",
        "exists" => "∃",
        "to" | "rightarrow" => " → ",
        "leftarrow" => " ← ",
        "leftrightarrow" => " ↔ ",
        "mapsto" => " ↦ ",
        "implies" | "Rightarrow" => " ⇒ ",
        "iff" | "Leftrightarrow" => " ⇔ ",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "mid" | "vert" | "lvert" | "rvert" => "|",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mathjax_delimiters_must_match() {
        assert_eq!(strip_delimiters(r"\(G\)"), "G");
        assert_eq!(strip_delimiters(r" \[x_i\] "), "x_i");
        assert_eq!(strip_delimiters(r"\(G\]"), r"\(G\]");
        assert_eq!(strip_delimiters("(G)"), "(G)");
    }

    #[test]
    fn vertex_graph_notation_and_alphabets() {
        assert_eq!(
            plain(r"\varphi\colon V(G_1) \to V(G_3)"),
            "φ: V(G₁) → V(G₃)"
        );
        assert_eq!(
            plain(r"\{0,2\} \in E(\operatorname{Ci}_9(1,2))"),
            "{0,2} ∈ E(Ci₉(1,2))"
        );
        assert_eq!(
            plain(r"\chi(\overline G) \le \Delta(G) + 1"),
            "χ(G̅) ≤ Δ(G) + 1"
        );
        assert_eq!(
            plain(r"\ell \in \mathcal L \cup \mathbb{R}^3"),
            "ℓ ∈ ℒ ∪ ℝ³"
        );
        assert_eq!(plain(r"A_{\exp} \oplus B_{\exp}"), "Aₑₓₚ ⊕ Bₑₓₚ");
    }

    #[test]
    fn scripts_convert_as_a_unit_or_preserve_grouping() {
        assert_eq!(plain(r"x_{i+1}^{12} = n^{n-2}"), "xᵢ₊₁¹² = nⁿ⁻²");
        assert_eq!(
            plain(r"K_{3,3}, K_{foo}, 2^{\binom n2}"),
            "K_(3,3), K_(foo), 2^(C(n, 2))"
        );
        assert_eq!(
            plain(r"\sum_{v \in V(G)} \deg(v) = 2m"),
            "∑_(v ∈ V(G)) deg(v) = 2m"
        );
        assert_eq!(plain(r"\varphi^{-1}(y) \ne x"), "φ⁻¹(y) ≠ x");
    }

    #[test]
    fn fractions_accept_tokens_and_groups() {
        assert_eq!(plain(r"\frac{n-2}{n} \cdot 180^\circ"), "(n-2)/n · 180°");
        assert_eq!(plain(r"\frac12m + \frac1q"), "(1/2)m + 1/q");
        assert_eq!(plain(r"\frac{1}{\frac 23}"), "1/(2/3)");
        assert_eq!(plain(r"\binom{n}{\lfloor n/2\rfloor}"), "C(n, ⌊n/2⌋)");
    }

    #[test]
    fn unsupported_malformed_and_excessive_input_is_preserved() {
        for tex in [
            r"\unknown{x_2}",
            r"\frac1",
            "α_{n",
            "x}",
            "a^",
            r"\",
            r"\🦀",
        ] {
            assert_eq!(plain(tex), tex);
        }
        for tex in [
            "{".repeat(5000),
            r"\sqrt ".repeat(1000) + "x",
            "x_1".repeat(6000),
        ] {
            assert_eq!(plain(&tex), tex);
        }
    }
}
