//! Extraction from pages shaped like real sites.

use dom_query::Document;
use srssly_content::extract::{Article, extract, is_picture_post};
use url::Url;

fn page_url() -> Url {
    Url::parse("https://blog.test/posts/netmap").unwrap()
}

fn paragraph() -> String {
    format!(
        "<p>{}</p>",
        "Tailscale keeps working, even when the connection does not, which is nice. ".repeat(4)
    )
}

/// A page like a modern blog's: banner, nav menus, a header with the title
/// and author, the post, related posts and a footer.
fn page() -> String {
    let p = paragraph();
    format!(
        r##"<html><head>
        <title>Netmap caching | Blog</title>
        <meta property="og:title" content="Netmap caching">
        <meta property="og:image" content="https://cdn.test/hero.png">
        </head><body>
        <section class="sticky banner"><a href="/events">Visit us at ReInvent</a></section>
        <header class="site-header"><ul><li><a href="/blog">Blog</a></li><li><a href="/docs">Docs</a></li><li><a href="/download">Download</a></li></ul></header>
        <div class="menu"><a href="/a">How it works</a><a href="/b">Features</a><a href="/c">Integrations</a></div>
        <main>
          <div class="post-header"><h1>Netmap caching</h1><img class="avatar" src="/me.png" width="32" height="32">By Claus</div>
          <div class="blog-content-prose" style="width: 1200px">
            {p}
            <h2>How it works</h2>
            {p}
            <figure><img src="/diagram.png" srcset="/diagram.png 1x, /diagram@2x.png 2x" width="3840" loading="lazy"><figcaption>The diagram</figcaption></figure>
            <p>Read <a href="../docs/caching">the docs</a> or <a href="#top">go up</a>.</p>
            <script>alert(1)</script>
            <div class="share-buttons"><a href="https://x.test/share">Share</a></div>
          </div>
        </main>
        <div class="related-posts"><a href="/1">Another post</a><a href="/2">And another</a></div>
        <footer><a href="/privacy">Privacy</a></footer>
        </body></html>"##
    )
}

fn extracted() -> (Article, Document) {
    let article = extract(&page(), &page_url(), false).expect("an article");
    let doc = Document::fragment(article.html.as_str());
    (article, doc)
}

fn srcs(doc: &Document) -> Vec<String> {
    doc.select("img")
        .nodes()
        .iter()
        .filter_map(|i| i.attr("src").map(|s| s.to_string()))
        .collect()
}

#[test]
fn keeps_the_article_and_drops_the_site_around_it() {
    let (article, doc) = extracted();
    let text = doc.root().text();
    assert!(text.contains("Tailscale keeps working"));
    assert!(text.contains("How it works"));
    assert_eq!(&*doc.select("figcaption").text(), "The diagram");
    for chrome in [
        "ReInvent",
        "Download",
        "Integrations",
        "Another post",
        "Privacy",
        "Share",
    ] {
        assert!(!text.contains(chrome), "{chrome} is site chrome");
    }
    assert!(!article.html.contains("<script"));
    assert_eq!(article.title.as_deref(), Some("Netmap caching"));
}

#[test]
fn drops_the_title_and_avatar_the_reader_already_shows() {
    let (_, doc) = extracted();
    assert!(doc.select("h1").is_empty());
    assert!(!doc.root().text().trim().starts_with("Netmap caching"));
    assert!(doc.select("img[src*='me.png']").is_empty());
}

#[test]
fn removes_fixed_widths_so_the_page_fits_the_screen() {
    let (article, doc) = extracted();
    assert!(!article.html.contains("1200px"));
    assert!(doc.select("[width], [style], [class]").is_empty());
}

#[test]
fn makes_links_and_images_absolute() {
    let (_, doc) = extracted();
    assert_eq!(
        doc.select("a").nodes()[0].attr("href").as_deref(),
        Some("https://blog.test/docs/caching")
    );
    assert_eq!(
        &*doc.select("a:not([href])").text(),
        "go up",
        "in-page anchors lead nowhere in the reader"
    );
    let diagram = doc.select("figure img");
    assert_eq!(
        diagram.attr("src").as_deref(),
        Some("https://blog.test/diagram@2x.png")
    );
    assert!(!diagram.has_attr("srcset") && !diagram.has_attr("loading"));
}

#[test]
fn leads_with_the_sharing_image_when_the_article_does_not() {
    let (_, doc) = extracted();
    assert_eq!(srcs(&doc)[0], "https://cdn.test/hero.png");
    let generic = page().replace(
        "https://cdn.test/hero.png",
        "https://cdn.test/default-og-image.png",
    );
    assert!(
        !extract(&generic, &page_url(), false)
            .unwrap()
            .html
            .contains("default-og-image")
    );
}

#[test]
fn pages_without_an_article_give_nothing() {
    let shell = r#"<div id="root">Loading…</div><nav><a href="/">Home</a></nav>"#;
    assert_eq!(extract(shell, &page_url(), false), None);
    assert_eq!(extract("", &page_url(), false), None);
}

/// A comic page like Penny Arcade's: the panels, an avatar, a news post
/// beside the comic, and an older comic in the sidebar.
fn comic_page() -> String {
    let p = paragraph();
    format!(
        r#"<html><head><meta property="og:title" content="Victor Von Dumb"></head><body>
        <div id="logo"><img src="/img/site-logo.png"></div>
        <article class="content"><div class="comic-area"><a id="comic-panels">
          <div class="comic-panel"><img src="/comics/p1.jpg" srcset="/comics/p1.jpg 540w, /comics/p1@2x.jpg 1080w" title="Hover"></div>
          <div class="comic-panel"><img src="/comics/p2.jpg"></div>
          <div class="comic-panel"><img src="/comics/p3.jpg"></div>
        </a></div></article>
        <div id="news"><article class="content"><div class="avatar"><img src="/img/tycho.jpg" width="100"></div>
          {p}{p}
        </article></div>
        <div id="sidebar"><a class="related-comic"><img src="/comics/old.jpg"></a></div>
        </body></html>"#
    )
}

#[test]
fn picture_posts_give_the_comic_not_the_news_beside_it() {
    let article = extract(&comic_page(), &page_url(), true).unwrap();
    let doc = Document::fragment(article.html.as_str());
    assert_eq!(
        srcs(&doc),
        [
            "https://blog.test/comics/p1@2x.jpg",
            "https://blog.test/comics/p2.jpg",
            "https://blog.test/comics/p3.jpg"
        ]
    );
    assert_eq!(
        doc.select("img").nodes()[0].attr("title").as_deref(),
        Some("Hover")
    );
    assert!(!article.html.contains("Tailscale"));
    // Otherwise the page's text wins.
    assert!(
        extract(&comic_page(), &page_url(), false)
            .unwrap()
            .html
            .contains("Tailscale")
    );
}

#[test]
fn pages_of_pictures_without_much_text_give_the_pictures() {
    // Like The Oatmeal: the strip in one container, with a line of text,
    // then thumbnails of other comics.
    let strip: String = (1..=6)
        .map(|n| format!(r#"<p><img src="/blog/news/{n}.png"></p>"#))
        .collect();
    let page = format!(
        r#"<html><body><div class="ghost"><img src="/thumbnails/news_big.png"></div>
        <div id="blog"><div class="post"><div class="post_body"><p>I have exciting news.</p>{strip}
        <p><a href="/comics/wombats"><img src="/thumbnails/wombats_big.png"></a></p></div></div></div>
        </body></html>"#
    );
    let article = extract(&page, &page_url(), false).unwrap();
    let expected: Vec<_> = (1..=6)
        .map(|n| format!("https://blog.test/blog/news/{n}.png"))
        .collect();
    assert_eq!(srcs(&Document::fragment(article.html.as_str())), expected);
    assert!(article.html.contains("exciting news"));
}

#[test]
fn picture_posts_have_little_text_in_the_feed() {
    assert!(is_picture_post(Some("New Comic: Victor Von Dumb")));
    assert!(is_picture_post(None));
    assert!(!is_picture_post(Some(&paragraph())));
}

/// Phoronix writes articles as text and `<br>`s around a picture, with the
/// author's bio in a real paragraph below; the bio used to win.
#[test]
fn text_between_line_breaks_is_the_article_not_the_bio_below_it() {
    let sentence =
        "The kernel's zlib code dates from the late 1990s, and now it is being updated, finally. ";
    let page = format!(
        r#"<html><body><article>
        <div class="content"><div style="text-align: center;"><img src="/deflate.png" width="800"></div>
        {}<br /><br />{}<br /><br />More in <a href="/git">the pull</a>.
        </div>
        <div class="bio"><p>Michael Larabel is the principal author of Phoronix.com and founded the site in 2004, with a focus on Linux hardware, performance, graphics drivers, and other topics.</p></div>
        </article></body></html>"#,
        sentence.repeat(4),
        sentence.repeat(3)
    );
    let article = extract(
        &page,
        &Url::parse("https://www.phoronix.com/news/zlib").unwrap(),
        false,
    )
    .unwrap();
    assert!(article.html.contains("late 1990s"));
    assert!(article.html.contains("deflate.png"));
}
