use super::*;
use crate::DocumentLink;
use std::cell::Cell;

#[test]
fn documentation_headings_named_after_chrome_remain_navigable() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let body = r##"<main><h1>Settings</h1><a href="#sidebar">View sidebar</a>
        <div id="toc">Navigation only</div><h3 id="sidebar">Sidebar</h3>
        <h3 id="page-header" hidden>Hidden</h3></main>"##;
    let (library, report) =
        install_page(dir.path(), "https://docs.example.org/docs/settings/", body)?;
    assert!(report.warnings.is_empty());
    let hit = library
        .search("Sidebar", Some(&report.source.id))?
        .remove(0);
    let doc = library.document(&hit.id, None)?;
    assert_eq!(doc.fragment.as_deref(), Some("sidebar"));
    assert!(doc.html.contains("href=\"index.html#sidebar\""));
    assert!(!doc.html.contains("Navigation only") && !doc.html.contains("Hidden"));
    Ok(())
}

#[test]
fn static_redirects_only_alias_independently_installed_pages() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let body = r#"<main><h1>Overview</h1><a href="old#setup">Old</a>
        <a href="unseen">Unseen</a><a href="escape">Escape</a><a href="install/">New</a></main>"#;
    let stub = r#"<head><meta http-equiv="refresh" content="0; url=/docs/install/">
        <link rel="canonical" href="/docs/install/"></head><script>location.href='ignored'</script>"#;
    let plan = inspect(&response("docs/", body))?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, _| {
            Ok(match url.path() {
                "/docs/" => response("docs/", body),
                "/docs/old" => response("docs/old/", stub),
                "/docs/escape" => response(
                    "docs/escape",
                    &stub.replace("/docs/install/", "https://outside.example/"),
                ),
                "/docs/unseen" => response("docs/unseen", &stub.replace("install/", "other/")),
                "/docs/install/" => response("docs/install/", "<h1 id='setup'>Setup</h1>"),
                _ => panic!("redirect expanded crawl: {url}"),
            })
        },
    )?;
    assert_eq!(report.pages, 2);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("Static redirect target not imported"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("2 unresolved links"))
    );
    let hit = library.search("Overview", Some(&plan.id))?.remove(0);
    let html = library.document(&hit.id, None)?.html;
    assert!(html.contains("href=\"p1.html#setup\""));
    assert!(!html.contains("outside.example"));
    let url = parse(&plan.url)?;
    for invalid in [
        stub.replace("0;", "5;"),
        stub.replacen("install/", "other/", 1),
        format!("{stub}<p>Content</p>"),
    ] {
        assert!(extract::static_redirect(&url, &invalid).is_none());
    }
    Ok(())
}

#[test]
fn rails_layout_tables_preserve_headings_and_unique_attribute_targets() -> Result<()> {
    let url = parse("https://api.rubyonrails.org/classes/Pool.html")?;
    let page = extract::extract(
        &url,
        r##"<title>Pool</title><div id="bodyContent">
        <h2 class="sectiontitle">Constants</h2><table>
        <tr><td class="attr-name">Int</td><td>=</td><td class="attr-value">Integer</td></tr>
        <tr><td class="attr-desc">
        <h1 id="integer-type">Integer type</h1><p>Description</p></td></tr></table>
        <h2 class="sectiontitle">Attributes</h2><table>
        <tr><td class="attr-rw">[RW]</td><td class="attr-name">max_age</td></tr>
        <tr><td class="attr-rw">[R]</td><td class="attr-name">ambiguous</td></tr>
        <tr><td class="attr-rw">[W]</td><td class="attr-name">ambiguous</td></tr></table>
        <table><tr id="ordinary"><td>Data</td></tr></table></div>"##,
    )?;
    assert!(page.anchors.contains("integer-type") && page.anchors.contains("attribute-i-max_age"));
    assert!(!page.anchors.contains("attribute-i-ambiguous") && !page.anchors.contains("ordinary"));
    let html = page.rewrite(&|_| None);
    assert!(html.contains("<p><span>Int</span><span>=</span><span>Integer</span></p>"));
    assert!(html.contains(r#"<strong id="attribute-i-max_age">max_age</strong>"#));
    assert!(html.contains("<table><tbody><tr><td>Data"));
    Ok(())
}

#[test]
fn go_grouped_field_wrapper_does_not_hide_later_declarations() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let html = r##"<a data-test-id="UnitHeader-breadcrumbCurrent" href="/go/ast@go1.27.5">ast</a>
        <h1 class="UnitHeader-titleHeading">ast</h1><main class="UnitDetails-content">
        <p><a href="#File.Comments">Comments</a></p><pre>type File struct {
<span id="File.Start" data-kind="field"><span id="File.End" data-kind="field"> Start, End int
</span><span id="File.Comments" data-kind="field"> Comments []*CommentGroup
</span>}</pre></main>"##;
    let (library, report) = install_page(dir.path(), "https://pkg.go.dev/go/ast@go1.27.5", html)?;
    assert!(report.warnings.is_empty());
    let hit = library
        .search("ast.File.Comments", Some(&report.source.id))?
        .remove(0);
    let doc = library.document(&hit.id, None)?;
    assert_eq!(doc.fragment.as_deref(), Some("File.Comments"));
    assert!(doc.html.contains("href=\"index.html#File%2EComments\""));
    assert!(
        doc.html
            .contains(r#"<pre id="File.Comments" data-language="go"> Comments"#)
    );
    Ok(())
}

#[test]
fn browser_fallback_preserves_encoded_fragments_but_not_rejected_urls() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let body = r##"<main><h1>Manual</h1><p>
        <a href="#caf%C3%A9%23A%2520">Online only</a>
        <a href="?secret=value">Query</a><a href="sub%2Fpage">Unsafe path</a>
        <a href="https://user@docs.example.org/docs/">Credentials</a>
        <a href="javascript:alert(1)">Script</a></p></main>"##;
    let (library, report) = install_page(dir.path(), "https://docs.example.org/docs/", body)?;
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("3 unresolved links"))
    );
    let hit = library.search("Manual", Some(&report.source.id))?.remove(0);
    let doc = library.document(&hit.id, None)?;
    let html = scraper::Html::parse_document(&doc.html);
    let selector = scraper::Selector::parse("a[href]").unwrap();
    let links: Vec<_> = html
        .select(&selector)
        .filter_map(|a| a.attr("href"))
        .collect();
    let original = "https://docs.example.org/docs/#caf%C3%A9%23A%2520";
    assert_eq!(links, [original]);
    assert_eq!(
        DocumentLink::parse(&doc.path, links[0]),
        Some(DocumentLink::External(Url::parse(original).unwrap()))
    );
    Ok(())
}

#[test]
fn diagnostics_sample_distinct_destinations_without_changing_counts() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let mut body = String::from("<main><h1>Manual</h1><a href='?secret=value'>Query</a>");
    for i in 0..20 {
        body.push_str(&format!(
            "<a href='#lost{i}'>One</a><a href='#lost{i}'>Two</a>"
        ));
    }
    let plan = inspect(&response("docs/", &body))?;
    let mut sample = vec![];
    let report = crawl::compile_with_diagnostics(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, _| {
            assert_eq!(url.as_str(), plan.url);
            Ok(response("docs/", &body))
        },
        Some(&mut |line| sample.push(line.to_owned())),
    )?;
    assert_eq!(sample.len(), 16);
    assert!(sample[0].starts_with("unavailable target:") && !sample[0].contains("secret"));
    assert!(sample[15].ends_with("/docs/#lost14"));
    assert!(report.warnings[0].contains("41 unresolved links"));
    Ok(())
}

const HOME: &str = r#"<meta name="version" content="1.2"><title>Example</title>
<nav><a href="/docs/alias">Navigation only</a></nav>
<main><h1>Example library</h1><p><a href="/docs/alias#caf%C3%A9">Lookup</a>
<a href="/docs/alias#absent">Missing</a><a href="/docs/old">Other release</a>
<a href="/docs2/sibling">Other project</a><a href="https://elsewhere.org/docs/">Elsewhere</a>
<a href="javascript:alert(1)">Untrusted</a></p><script>unsafe</script></main>"#;

fn response(path: &str, content: &str) -> Response {
    Response {
        url: Url::parse("https://docs.example.org/")
            .unwrap()
            .join(path)
            .unwrap(),
        bytes: content.as_bytes().to_vec(),
        content_type: "text/html".into(),
        aliases: vec![],
    }
}

#[test]
fn footnotes_land_offline_and_inline_backlinks_keep_the_original_url() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let url = "https://actualbudget.org/docs/install/";
    let html = r##"<main><h1>Install</h1>
        <table><tr><td>X<sup><a id="ref" href="#fn-2">2</a></sup></td></tr></table>
        <section data-footnotes="true"><ol>
        <li id="fn-1"><p>First note</p></li>
        <li id="fn-2"><p>Second note <a href="#ref">Back</a></p></li>
        </ol></section></main>"##;
    let (library, report) = install_page(dir.path(), url, html)?;
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("1 unresolved links"));
    let hit = library
        .search("Install", Some(&report.source.id))?
        .remove(0);
    let doc = library.document(&hit.id, None)?;
    let href = "index.html#fn%2D2";
    assert!(doc.html.contains(href));
    assert!(
        doc.html
            .contains(r#"href="https://actualbudget.org/docs/install/#ref""#)
    );
    let Some(DocumentLink::Offline(target)) = DocumentLink::parse(&doc.path, href) else {
        panic!()
    };
    let note = library.document(&hit.id, Some(target))?;
    assert_eq!(note.fragment.as_deref(), Some("fn-2"));
    assert!(
        note.html
            .contains(r#"<div id="fn-2"><strong>[2]</strong><p>Second note"#)
    );
    Ok(())
}

#[test]
fn unsupported_images_and_script_shells_remain_reported_and_inert() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let body = r##"<main><h1>Overview</h1><a href="shell#section">Shell</a>
        <a href="#missing">Absent</a><img src="/badge.svg" alt="Badge">
        <img src="https://cdn.example.org/a.gif" alt="Diagram"></main>"##;
    let plan = inspect(&response("docs/", body))?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, allowed| {
            assert!(allowed(url));
            Ok(match url.path() {
                "/docs/" => response("docs/", body),
                "/docs/shell" => response("docs/shell", "<main><script>load()</script></main>"),
                "/badge.svg" => response("badge.svg", "<svg><script>load()</script></svg>"),
                _ => panic!("unexpected fetch: {url}"),
            })
        },
    )?;
    assert_eq!((report.pages, report.assets), (1, 0));
    assert_eq!(report.warnings.len(), 4);
    for reason in [
        "No readable static documentation",
        "Unsupported image format",
        "Skipped external or unsupported image",
        "2 unresolved links (missing fragments: 1, unavailable targets: 1)",
    ] {
        assert!(
            report.warnings.iter().any(|w| w.contains(reason)),
            "{:?}",
            report.warnings
        );
    }
    let hit = library.search("Overview", Some(&plan.id))?.remove(0);
    let html = library.document(&hit.id, None)?.html;
    assert!(html.contains("Badge") && html.contains("Diagram"));
    assert!(!html.contains("src=") && !html.contains("load()"));
    assert!(html.contains(r#"href="https://docs.example.org/docs/shell#section""#));
    assert!(html.contains(r#"href="https://docs.example.org/docs/#missing""#));
    Ok(())
}

fn install_page(dir: &std::path::Path, url: &str, html: &str) -> Result<(Library, Report)> {
    let mut library = Library::open(dir)?;
    let plan = inspect(&response(url, html))?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |u, _, allowed| {
            assert!(allowed(u));
            assert_eq!(u.as_str(), url);
            Ok(response(url, html))
        },
    )?;
    Ok((library, report))
}

#[test]
fn deprecated_go_summary_keeps_search_and_link_on_the_declaration() -> Result<()> {
    let url = "https://pkg.go.dev/net/http@go1.27.5";
    let html = r##"<a data-test-id="UnitHeader-breadcrumbCurrent" href="/net/http@go1.27.5">http</a>
        <h1 class="UnitHeader-titleHeading">http</h1><main class="UnitDetails-content">
        <img src="/static/shared/icon/code_gm_grey_24dp.svg" alt="">
        <p><a href="/net/http#ProtocolError">Old type</a></p>
        <details class="Documentation-deprecatedDetails"><summary>
        <h4 id="ProtocolError" data-kind="type">type ProtocolError</h4>
        </summary><p>Deprecated.</p></details></main>"##;
    let dir = tempfile::tempdir().unwrap();
    let (library, report) = install_page(dir.path(), url, html)?;
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let hit = library
        .search("http.ProtocolError", Some(&report.source.id))?
        .remove(0);
    let doc = library.document(&hit.id, None)?;
    assert_eq!(doc.fragment.as_deref(), Some("ProtocolError"));
    assert!(doc.html.contains("href=\"index.html#ProtocolError\""));
    assert!(
        doc.html
            .contains("<h4 id=\"ProtocolError\">type ProtocolError</h4>")
    );
    Ok(())
}

#[test]
fn offline_snapshot_round_trip() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let plan = inspect(&response("docs/", HOME))?;
    assert_eq!(plan.version, "1.2");
    let mut requested = vec![];
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, allowed| {
            assert!(allowed(url));
            requested.push(url.path().to_owned());
            Ok(match url.path() {
                "/docs/" => response("docs/", HOME),
                "/docs/alias" => {
                    assert!(!allowed(&url.join("/docs2/no").unwrap()));
                    response(
                        "docs/details",
                        r#"<base href="/docs/"><main><h1>Guide</h1>
                <h2 id="café">Lookup</h2>
                <img src="../images/axes.svg" srcset="../images/axes.png 1x, ../images/large.png 2x">
                <img src="https://cdn.example.org/axes.png" data-src="../images/axes.png">
                <p><a href="./">Home</a></p></main>"#,
                    )
                }
                "/docs/old" => response(
                    "docs/old",
                    r#"<meta name="version" content="1.1"><h1>Too old</h1>"#,
                ),
                "/images/axes.png" => Response {
                    bytes: include_bytes!(
                        "../../../../fixtures/orbit.quickref/pages/assets/axes.png"
                    )
                    .to_vec(),
                    content_type: "image/png".into(),
                    ..response("images/axes.png", "")
                },
                _ => panic!("Unexpected request: {url}"),
            })
        },
    )?;
    assert_eq!(
        requested,
        ["/docs/", "/docs/alias", "/docs/old", "/images/axes.png"]
    );
    assert_eq!((report.pages, report.assets), (2, 1));
    assert!(report.warnings.iter().any(|s| s.contains("1.1")));
    assert!(report.warnings.iter().any(|s| s.contains("unresolved")));
    drop(library);
    // The temporary compiler workspace no longer exists.
    let library = Library::open(dir.path())?;
    assert!(
        library.navigation(&plan.id, &plan.version)?.is_empty(),
        "an unlabeled navbar and links in prose are not a documentation hierarchy"
    );
    let start = library.search("Example library", Some(&plan.id))?.remove(0);
    let home = library.document(&start.id, None)?;
    assert!(
        !home.html.contains("unsafe")
            && !home.html.contains("javascript:")
            && home
                .html
                .contains(r#"href="https://docs.example.org/docs/alias#absent""#)
            && home
                .html
                .contains(r#"href="https://docs.example.org/docs/old""#)
    );
    assert!(home.html.contains("https://elsewhere.org/docs/"));
    let dest = "p1.html#caf%C3%A9";
    assert!(home.html.contains(dest), "{}", home.html);
    let Some(DocumentLink::Offline(local)) = DocumentLink::parse(&home.path, dest) else {
        panic!()
    };
    let guide = library.document(&start.id, Some(local))?;
    assert_eq!(guide.fragment.as_deref(), Some("café"));
    assert!(
        guide.html.matches("data:image/png;base64,").count() == 2
            && guide.html.contains("href=\"index.html\"")
    );
    let hit = library.search("Lookup", Some(&plan.id))?.remove(0);
    assert_eq!(library.document(&hit.id, None)?.fragment, guide.fragment);
    Ok(())
}

#[test]
fn cancelled_or_invalid_plan_does_not_publish() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let mut plan = inspect(&response("docs/", HOME))?;
    let cancelled = Cell::new(false);
    let result = crawl::compile(
        &mut library,
        &plan,
        &mut |p| cancelled.set(p.pending == 0),
        &|| cancelled.get(),
        &mut |_, _, _| Ok(response("docs/", "<h1>Static</h1>")),
    );
    assert!(result.unwrap_err().to_string().contains("cancelled"));
    plan.scope = "https://docs.example.org/docs2/".into();
    assert!(plan.validate().is_err());
    plan.scope = "https://other.org/".into();
    assert!(plan.validate().is_err());
    assert!(library.sources()?.is_empty());
    assert!(
        inspect(&response(
            "docs/",
            "<div id='app'></div><script>run()</script>"
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn scoped_publisher_indexes_discover_otherwise_unlinked_pages() -> Result<()> {
    for (seed, index, body, expected) in [
        (
            "https://actualbudget.org/docs/",
            "/sitemap.xml",
            "<urlset><url><loc>https://actualbudget.org/blog/</loc></url><url><loc>https://actualbudget.org/docs/api/</loc></url></urlset>",
            "/docs/api/",
        ),
        (
            "https://api.rubyonrails.org/",
            "/js/search_index.js",
            r#"var search_data = {"index":{"info":[["find","Model","classes/Model.html#method-i-find"],["new","Model","classes/Model.html#method-c-new"],["x","","https://other.org/classes/x.html"]]}};"#,
            "/classes/Model.html",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let mut library = Library::open(temp.path())?;
        let plan = inspect(&response(seed, "<main><h1>Start</h1></main>"))?;
        let mut requests = vec![];
        let result = crawl::compile(
            &mut library,
            &plan,
            &mut |_| {},
            &|| false,
            &mut |url, _, allowed| {
                assert!(allowed(url));
                assert_eq!(url.origin(), parse(seed)?.origin());
                requests.push(url.path().to_owned());
                Ok(response(
                    url.as_str(),
                    if url.path() == index {
                        body
                    } else if url.path() == "/classes/Model.html" {
                        r#"<title>Model</title><div class="banner"><span class="type">Class</span></div>
                        <main><h2 id="methods">Instance methods</h2>
                        <h3 id="method-i-find" class="method-title"><b>find</b>(id)</h3></main>"#
                    } else if url.host_str() == Some("api.rubyonrails.org") {
                        r#"<main><h1>Reference</h1><a href="/files/unpublished.html">Source file</a></main>"#
                    } else {
                        "<main><h1>Reference</h1></main>"
                    },
                ))
            },
        )?;
        assert_eq!(requests, [parse(seed)?.path(), index, expected]);
        assert_eq!(result.pages, 2);
        let nodes = library.navigation(&plan.id, &plan.version)?;
        if index.ends_with(".js") {
            assert_eq!(
                navigation_rows(&nodes),
                [
                    ("Model", None, Some("p1.html")),
                    ("Instance methods", Some("Model"), Some("p1.html#methods")),
                    (
                        "Model#find",
                        Some("Instance methods"),
                        Some("p1.html#method%2Di%2Dfind")
                    ),
                ]
            );
        } else {
            assert!(nodes.is_empty(), "a sitemap is not a contents tree");
        }
    }
    Ok(())
}

#[test]
fn go_pins_are_checked_and_missing_members_keep_publisher_urls() -> Result<()> {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(temp.path())?;
    let seed = "https://pkg.go.dev/example.org/tool";
    let body = r#"<a data-test-id="UnitHeader-breadcrumbCurrent" href="/example.org/tool@v1.0.0">tool</a>
        <h1 class="UnitHeader-titleHeading">tool</h1>
        <main class="UnitDetails-content"><h2>Packages</h2>
          <table class="UnitDirectories-table"><tr><td><a href="/example.org/tool@v1.0.0/cli">CLI</a></td></tr></table>
          <p><a href="/example.org/tool/cli">Local</a> <a href="/other.org/dep">Dependency</a></p></main>"#;
    let plan = inspect(&response(seed, body))?;
    for wrong in [
        body.replace("v1.0.0", "v2.0.0"),
        "<main>no version</main>".to_owned(),
    ] {
        assert!(
            crawl::compile(
                &mut library,
                &plan,
                &mut |_| {},
                &|| false,
                &mut |url, _, _| Ok(response(url.as_str(), &wrong))
            )
            .is_err()
        );
        assert!(library.sources()?.is_empty());
    }
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, _| {
            // Returning the module's breadcrumb for the child is a mismatched package.
            Ok(response(url.as_str(), body))
        },
    )?;
    assert_eq!(report.pages, 1);
    assert!(
        report
            .warnings
            .iter()
            .any(|s| s.contains("different package"))
    );
    let hit = library.search("tool", Some(&plan.id))?.remove(0);
    let html = library.document(&hit.id, None)?.html;
    assert!(html.contains(r#"href="https://pkg.go.dev/example.org/tool/cli""#));
    assert!(html.contains(r#"href="https://pkg.go.dev/example.org/tool@v1.0.0/cli""#));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("2 unresolved links"))
    );
    assert!(html.contains("https://pkg.go.dev/other.org/dep"));
    Ok(())
}

#[test]
fn fatal_budget_errors_abort_page_and_image_downloads() -> Result<()> {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(temp.path())?;
    for item in ["<a href='next'>Next</a>", "<img src='photo.png'>"] {
        let body = format!("<main><h1>Guide</h1>{item}</main>");
        let plan = inspect(&response("guide/", &body))?;
        let result = crawl::compile(
            &mut library,
            &plan,
            &mut |_| {},
            &|| false,
            &mut |url, _, _| {
                if url.path() == "/guide/" {
                    Ok(response(url.as_str(), &body))
                } else {
                    Err(crate::Error::CrawlStopped("budget".into()))
                }
            },
        );
        assert!(matches!(result, Err(crate::Error::CrawlStopped(_))));
        assert!(library.sources()?.is_empty());
    }
    Ok(())
}

#[test]
fn vertex_chapter_keeps_numbering_math_and_local_jump_targets() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let nav = r#"<ul class="breadcrumb"><li><a href="../contents.html">Contents</a></li><li>Chapter 4</li></ul>
        <ul class="breadcrumb"><li><a href="walks.html">← Previous</a></li><li><a href="../degrees/index.html">Next →</a></li></ul>"#;
    let chapter = format!(
        r##"<body style="counter-set: chapter 4;">
        <h1 class="chapter-title">The Degree of a Vertex</h1>{nav}
        <h2 class="unnumbered">Introduction</h2>
        <h2 class="chapter-section" id="hypercube">The hypercube graphs</h2>
        <div class="defn"><p><strong>Definition 4.1</strong>. <em>An <strong>isolated vertex</strong> has degree zero; a <strong>leaf</strong> has degree one.</em></p></div>
        <details class="qa"><summary>What is <span class="math inline">\(Q_2\)</span>?</summary><p>A square.</p></details>
        <figure class="bookfig" id="fig:graphs"><div class="subfigures">
        <figure class="booksubfig" id="fig:q2"><img src="../images/q2.png"><figcaption>Square</figcaption></figure>
        <figure class="booksubfig"><figcaption>Cube</figcaption></figure></div><figcaption>Hypercubes</figcaption></figure>
        <p><a href="#fig:graphs">Figure 4.1</a> <a href="#fig:q2">(a)</a></p>
        <h2 class="chapter-section" id="handshake">The handshake lemma</h2>
        <div class="lemma" id="handshake-lemma"><p><strong>Lemma 4.1</strong> (Handshake lemma). <em>The sum is even.<a href="#fn1" class="footnote-ref" id="fnref1"><sup>1</sup></a></em></p></div>
        <p><span class="math display">\[\sum d_i = 2|E|\]</span></p>
        <table><thead><tr><th>Graph</th><th>Degree</th></tr></thead><tbody><tr><th>Cube</th><td colspan="2">3</td></tr></tbody></table>
        <section id="footnotes" class="footnotes footnotes-end-of-document" role="doc-endnotes"><h2 id="footnotes">Footnotes</h2>
        <ol><li id="fn1"><p>See <a href="../appendix/bibliography.html#ref-Book">[1]</a>.<a class="footnote-back" href="#fnref1">↩</a></p></li></ol></section>{nav}"##
    );
    let url = "https://vertex.degree/beginning/degrees.html";
    let plan = inspect(&response(url, &chapter))?;
    assert_eq!(plan.scope, "https://vertex.degree/");
    assert_eq!(plan.name, "Start Doing Graph Theory");
    let mut library = Library::open(dir.path())?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, allowed| {
            assert!(allowed(url));
            let body = match url.path() {
                "/beginning/degrees.html" => &chapter,
                "/contents.html" => "<h1>Contents</h1>",
                "/beginning/walks.html" => "<h1>Walks</h1>",
                "/degrees/index.html" => "<h1>Part II</h1>",
                "/appendix/bibliography.html" => {
                    r#"<body style="counter-set:chapter 31"><h1 class="chapter-title">Bibliography</h1><ol class="bibliography"><li id="ref-Book">A book</li></ol>"#
                }
                "/images/q2.png" => {
                    return Ok(Response {
                        bytes: include_bytes!(
                            "../../../../fixtures/orbit.quickref/pages/assets/axes.png"
                        )
                        .to_vec(),
                        content_type: "image/png".into(),
                        ..response(url.as_str(), "")
                    });
                }
                _ => panic!("Unexpected request: {url}"),
            };
            Ok(response(url.as_str(), body))
        },
    )?;
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let hit = library.search("isolated vertex", Some(&plan.id))?.remove(0);
    assert_eq!(hit.kind, "Definition");
    assert_eq!(hit.name, "Definition 4.1: isolated vertex, leaf");
    let doc = library.document(&hit.id, None)?;
    assert!(
        doc.html
            .contains(&format!("<div id=\"{}\">", doc.fragment.unwrap()))
    );
    assert_eq!(doc.outline[0].name, "4. The Degree of a Vertex");
    assert!(
        doc.outline
            .iter()
            .any(|h| h.kind == "Lemma" && h.name == "Lemma 4.1: Handshake lemma")
    );
    assert!(
        doc.outline
            .iter()
            .any(|h| h.name == "4.2 The handshake lemma")
    );
    for expected in [
        r#">4. The Degree of a Vertex</h1>"#,
        r#"href="p1.html">Contents</a> / Chapter 4 / <a href="p2.html">← Previous</a> / <a href="p3.html">Next →</a>"#,
        r#"<details><summary>What is <span data-math="inline">\(Q_2\)</span>?</summary><p>A square.</p></details>"#,
        r#"<span data-math="display">\[\sum d_i = 2|E|\]</span>"#,
        r#"<figure id="fig:q2"><img src="data:image/png;base64,"#,
        "<figcaption>(a) Square</figcaption>",
        "<figcaption>(b) Cube</figcaption>",
        "<figcaption>Figure 4.1: Hypercubes</figcaption>",
        r#"href="index.html#fig%3Agraphs""#,
        r#"href="index.html#fig%3Aq2""#,
        r#"<a id="fnref1" href="index.html#fn1"><sup>1</sup></a>"#,
        r#"<div id="fn1"><strong>[1]</strong>"#,
        r#"href="index.html#fnref1""#,
        r#"href="p4.html#ref%2DBook""#,
        r#"<table><thead><tr><th>Graph</th><th>Degree</th></tr></thead><tbody><tr><th>Cube</th><td colspan="2">3</td>"#,
    ] {
        assert!(doc.html.contains(expected), "Missing {expected}");
    }
    assert_eq!(doc.html.matches("Previous").count(), 1);
    assert_eq!(
        library.search("Bibliography", Some(&plan.id))?[0].name,
        "C. Bibliography"
    );
    Ok(())
}

#[test]
fn vertex_contents_follow_publisher_order_and_nest_statements_by_section() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::open(dir.path())?;
    let home = r#"<h1>Start Doing Graph Theory</h1><a href="one.html">Read</a><a href="contents.html">Contents</a>"#;
    let plan = inspect(&response("https://vertex.degree/", home))?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, _| {
            let body = match url.path() {
                "/" => home,
                "/one.html" => "<h1>First</h1><h2 id='topic:é'>A topic</h2>
                    <div id='proof:1' class='lemma'><p><strong>Lemma 1.1</strong> (Some result). Proof.</p></div><h2>Footnotes</h2>",
                "/contents.html" => {
                    r#"<h1>Table of Contents</h1><a href="index.html">Home</a>
                <ol class="toc"><li class="part"><a href="part.html">One &amp; Only</a>
                <ol class="toc-part"><li class="chapter"><a href="one.html">First</a>
                <ul class="toc-chapter"><li class="section"><a href="one.html#topic:é">A topic</a></li></ul></li></ol></li>
                <li class="part"><a href="appendix.html">Appendix</a><ol class="toc-part">
                <li class="appendix"><a href="proof.html">Proofs</a></li>
                <li class="appendix"><a href="https://example.org/">Outside</a></li></ol></li></ol>"#
                }
                "/part.html" => "<h1>Part I</h1>",
                "/appendix.html" => "<h1>Appendix</h1>",
                "/proof.html" => "<h1>Proofs</h1>",
                _ => panic!("Unexpected request: {url}"),
            };
            // Neocities redirects *.html to the extensionless publishing URL.
            let location = url.as_str().trim_end_matches(".html");
            Ok(response(location, body))
        },
    )?;
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!((report.pages, report.symbols), (6, 9));
    let nodes = library.navigation(&plan.id, &plan.version)?;
    assert_eq!(
        navigation_rows(&nodes),
        [
            ("I. One & Only", None, Some("p3.html")),
            ("1. First", Some("I. One & Only"), Some("p1.html")),
            (
                "1.1 A topic",
                Some("1. First"),
                Some("p1.html#topic%3A%C3%A9")
            ),
            (
                "Lemma 1.1: Some result",
                Some("1.1 A topic"),
                Some("p1.html#proof%3A1")
            ),
            ("II. Appendix", None, Some("p4.html")),
            ("A. Proofs", Some("II. Appendix"), Some("p5.html")),
        ]
    );
    assert!(nodes.iter().all(|node| node.symbol_id.is_some()));
    Ok(())
}

#[test]
fn pandoc_math_keeps_only_inert_span_modes_and_delimited_tex() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let body = r#"<h1>Pandoc</h1><p><span class="inline math" onclick="bad()">\(x &lt; y\)</span>
        <span data-math="display">\[a &amp; b\]</span><span data-math="bad">Text</span></p>
        <div data-math="inline">Not a span</div>"#;
    let (library, report) = install_page(dir.path(), "https://docs.example.org/docs/", body)?;
    let hit = library.search("Pandoc", Some(&report.source.id))?.remove(0);
    let html = library.document(&hit.id, None)?.html;
    assert!(html.contains(r#"<span data-math="inline">\(x &lt; y\)</span>"#));
    assert!(html.contains(r#"<span data-math="display">\[a &amp; b\]</span>"#));
    assert_eq!(html.matches("data-math=").count(), 2);
    assert!(!html.contains("bad") && !html.contains("class="));
    Ok(())
}

#[test]
fn vertex_numbered_conditions_keep_pandoc_labels_and_illustration_targets() -> Result<()> {
    let url = parse("https://vertex.degree/appendix/induction.html")?;
    let page = extract::extract(
        &url,
        r##"<body style="counter-set: chapter 30;">
        <h1 class="chapter-title">Induction</h1><h2 class="chapter-section">Trees and <span class="math inline">\(Q_2\)</span></h2>
        <div class="defn"><p><strong>Definition B.1</strong>. <em>The <strong>path graph <span class="math inline">\(P_3\)</span></strong> has three vertices.</em></p></div>
        <div class="theorem" id="thm:trees"><p><strong>Theorem B.2</strong> (Trees). <em>Equivalent conditions:</em></p>
        <ol><li id="eq:condition">One</li><li><p><em><span id="tree:min-con" data-label="tree:min-con"></span>Two</em></p></li></ol></div>
        <figure id="fig:diagram"><img src="../images/tree.png"></figure>
        <p><a href="#tree:min-con">Condition 2</a></p>"##,
    )?;
    assert_eq!(page.title, "B. Induction");
    assert_eq!(page.symbols[1].0, "B.1 Trees and Q₂");
    assert_eq!(page.symbols[2].0, "Definition B.1: path graph P₃");
    assert!(page.symbols.contains(&(
        "Theorem B.2: Trees".into(),
        "Theorem".into(),
        "thm:trees".into()
    )));
    for id in ["tree:min-con", "eq:condition", "fig:diagram"] {
        assert!(page.anchors.contains(id));
        assert!(page.rewrite(&|_| None).contains(&format!(r#"id="{id}""#)));
    }
    Ok(())
}

fn navigation_rows(nodes: &[crate::NavigationNode]) -> Vec<(&str, Option<&str>, Option<&str>)> {
    let mut titles = std::collections::HashMap::new();
    nodes
        .iter()
        .map(|node| {
            let parent = node.parent.as_ref().map(|id| titles[id]);
            assert!(titles.insert(&node.id, node.title.as_str()).is_none());
            (node.title.as_str(), parent, node.target.as_deref())
        })
        .collect()
}

fn fixture_navigation(seed: &str, pages: &[(&str, &str)]) -> Result<Vec<crate::NavigationNode>> {
    let dir = tempfile::tempdir().unwrap();
    let plan = inspect(&response(seed, pages[0].1))?;
    let mut library = Library::open(dir.path())?;
    let report = crawl::compile(
        &mut library,
        &plan,
        &mut |_| {},
        &|| false,
        &mut |url, _, allowed| {
            assert!(allowed(url));
            let (_, html) = pages
                .iter()
                .find(|(path, _)| url.path() == *path)
                .unwrap_or_else(|| panic!("Unexpected request for {url}"));
            Ok(response(url.as_str(), html))
        },
    )?;
    assert_eq!(report.pages, pages.len());
    let nodes = library.navigation(&plan.id, &plan.version)?;
    assert!(
        nodes
            .iter()
            .all(|node| node.symbol_id.is_none() || node.target.is_some())
    );
    Ok(nodes)
}

#[test]
fn rails_guides_keep_index_categories_not_descriptive_links() -> Result<()> {
    let nodes = fixture_navigation(
        "https://guides.rubyonrails.org/",
        &[
            (
                "/",
                r#"<main><h1>Rails Guides</h1><h2>Start Here</h2><dl>
          <dt><a href="start.html">Getting Started</a></dt>
          <dd>See <a href="other.html">other editions</a>.</dd></dl>
          <h2>Models</h2><dl><dt><a href="associations.html">Associations</a></dt></dl></main>"#,
            ),
            (
                "/start.html",
                "<main><article><h1>Start</h1><h2 id='setup'>Setup</h2></article></main>",
            ),
            ("/other.html", "<main>Other editions</main>"),
            ("/associations.html", "<main>Associations</main>"),
        ],
    )?;
    assert_eq!(
        navigation_rows(&nodes),
        [
            ("Start Here", None, None),
            ("Getting Started", Some("Start Here"), Some("p1.html")),
            ("Setup", Some("Getting Started"), Some("p1.html#setup")),
            ("Models", None, None),
            ("Associations", Some("Models"), Some("p3.html")),
        ]
    );
    Ok(())
}

#[test]
fn go_directory_keeps_pinned_packages_and_receiver_members() -> Result<()> {
    let nodes = fixture_navigation(
        "https://pkg.go.dev/std",
        &[
            (
                "/std@go1.24.0",
                r#"<a data-test-id="UnitHeader-breadcrumbCurrent" href="/std@go1.24.0">std</a>
        <h1 class="UnitHeader-titleHeading">Standard library</h1><main class="UnitDetails-content">
        <table class="UnitDirectories-table"><tr><td><a href="/net/http@go1.24.0">net/http</a></td>
        <td><a href="/net/http@go1.23.0">Other release</a></td>
        <td><a href="/internal/io@go1.24.0">Private</a></td></tr></table></main>"#,
            ),
            (
                "/net/http@go1.24.0",
                r#"<a data-test-id="UnitHeader-breadcrumbCurrent" href="/net/http@go1.24.0">http</a>
        <h1 class="UnitHeader-titleHeading">http</h1><main class="UnitDetails-content">
        <h3 id="types">Types</h3><h4 data-kind="type" id="Client">type Client</h4>
        <h4 data-kind="method" id="Client.Get">func (c *Client) Get</h4></main>"#,
            ),
        ],
    )?;
    assert_eq!(
        navigation_rows(&nodes),
        [
            ("Standard library", None, Some("index.html")),
            ("net/http", Some("Standard library"), Some("p1.html")),
            ("Types", Some("net/http"), Some("p1.html#types")),
            ("http.Client", Some("Types"), Some("p1.html#Client")),
            (
                "http.Client.Get",
                Some("http.Client"),
                Some("p1.html#Client%2EGet")
            ),
        ]
    );
    Ok(())
}

#[test]
fn framework_sidebars_keep_groups_and_exact_targets_before_chrome_stripping() -> Result<()> {
    for menu in [
        r##"<ul class="theme-doc-sidebar-menu"><li><div><a href="#">Learn</a></div><ul>LINKS</ul></li></ul>"##,
        r#"<nav class="md-nav md-nav--primary"><ul><li><label>Learn</label><nav><ul>LINKS</ul></nav></li></ul></nav>"#,
        r#"<div class="wy-menu-vertical"><p class="caption">Learn</p><ul>LINKS</ul></div>"#,
        r#"<nav id="sidebar"><ol class="chapter"><li class="part-title">Learn</li>LINKS</ol></nav>"#,
    ] {
        let menu = menu.replace(
            "LINKS",
            r#"<li><a href="intro">Welcome</a><ul>
            <li><a href="intro#caf%C3%A9">Coffee</a></li>
            <li><a href="intro#hidden">Hidden</a></li>
            <li><a href="intro#example">Sample</a></li></ul></li>
            <li><a href="https://outside.example/">External</a></li>
            <li><a href="intro">Duplicate</a></li><li><a href="./">Start</a></li>"#,
        );
        let home = format!("<base href='/docs/'>{menu}<main><h1>Start</h1></main>");
        let intro = format!(
            "{menu}<main><h1>Introduction</h1><h2 id='café'>Café</h2><p hidden id='hidden'>Secret</p><p id='example'>Sample</p></main>"
        );
        let page = extract::extract(&parse("https://docs.example.org/docs/")?, &home)?;
        assert!(!page.rewrite(&|_| None).contains("Learn"));
        let nodes = fixture_navigation(
            "https://docs.example.org/docs/",
            &[("/docs/", &home), ("/docs/intro", &intro)],
        )?;
        assert_eq!(
            navigation_rows(&nodes),
            [
                ("Learn", None, None),
                ("Welcome", Some("Learn"), Some("p1.html")),
                ("Coffee", Some("Welcome"), Some("p1.html#caf%C3%A9")),
                ("Sample", Some("Welcome"), Some("p1.html#example")),
                ("Start", Some("Learn"), Some("index.html")),
            ],
            "{menu}"
        );
        assert!(nodes[0].symbol_id.is_none());
        assert!(nodes[1..3].iter().all(|node| node.symbol_id.is_some()));
        assert!(
            nodes[3].symbol_id.is_none(),
            "a paragraph is not a search symbol"
        );
    }
    Ok(())
}
