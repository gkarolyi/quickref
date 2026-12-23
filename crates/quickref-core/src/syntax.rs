//! Shared language labels for desktop highlighting and Markdown fences.
pub fn source_language(name: &str, id: &str) -> Option<&'static str> {
    name.split_whitespace()
        .next()
        .and_then(language)
        .or_else(|| {
            let id = id.split(['~', ':']).next()?;
            // Try compound aliases (c-sharp) before falling back to the first component.
            let prefix = id.match_indices('-').nth(1).map_or(id, |(i, _)| &id[..i]);
            language(prefix).or_else(|| {
                prefix
                    .split_once('-')
                    .and_then(|(first, _)| language(first))
            })
        })
}

pub fn language(label: &str) -> Option<&'static str> {
    Some(match label.trim().to_ascii_lowercase().as_str() {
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
        "c#" | "cs" | "csharp" | "c-sharp" => "csharp",
        "php" | "php7" | "php8" => "php",
        "kotlin" | "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "sql" | "mysql" | "sqlite" | "sqlite3" | "postgres" | "postgresql" | "pgsql" | "tsql"
        | "mariadb" => "sql",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" | "svg" | "xsl" | "xslt" => "xml",
        "markdown" | "md" | "mdown" | "gfm" => "markdown",
        "json" => "json",
        "html" | "html5" => "html",
        "css" => "css",
        _ => return None,
    })
}
