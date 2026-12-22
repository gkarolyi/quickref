use super::*;
use crate::DocumentLink;
use std::cell::Cell;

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
                <h2 id="café">Lookup</h2><img src="../images/axes.png"><p><a href="./">Home</a></p></main>"#,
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
    let start = library.search("Example library", Some(&plan.id))?.remove(0);
    let home = library.document(&start.id, None)?;
    assert!(
        !home.html.contains("unsafe")
            && !home.html.contains("javascript:")
            && !home.html.contains("#absent")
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
        guide.html.contains("data:image/png;base64,") && guide.html.contains("href=\"index.html\"")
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
    }
    Ok(())
}
