//! Real pages saved from sites whose comics came out wrong.

use dom_query::Document;
use srssly_content::extract::extract;
use url::Url;

fn images(html: &str) -> Vec<String> {
    Document::fragment(html)
        .select("img")
        .nodes()
        .iter()
        .filter_map(|i| i.attr("src").map(|s| s.to_string()))
        .collect()
}

fn extracted(fixture: &str, url: &str, pictures_first: bool) -> srssly_content::extract::Article {
    let page = std::fs::read_to_string(format!(
        "{}/tests/fixtures/{fixture}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    extract(&page, &Url::parse(url).unwrap(), pictures_first).expect("an article")
}

#[test]
fn penny_arcade_comic_page_gives_the_panels_not_the_news() {
    let article = extracted(
        "pennyarcade-comic-victor-von-dumb.html",
        "https://www.penny-arcade.com/comic/2026/11/27/victor-von-dumb",
        true,
    );
    let expected: Vec<_> = (1..=3)
        .map(|n| {
            format!("https://assets.penny-arcade.com/comics/panels/20261127-L8U35n9m-p{n}@2x.jpg")
        })
        .collect();
    assert_eq!(images(&article.html), expected);
    assert!(
        !article.html.contains("Disney"),
        "the news post beside the comic"
    );
}

#[test]
fn the_oatmeal_post_gives_its_strip_without_thumbnails() {
    let article = extracted(
        "theoatmeal-blog-science_book_news.html",
        "https://theoatmeal.com/blog/science_book_news",
        true,
    );
    let expected: Vec<_> = (1..=27)
        .map(|n| format!("https://s3.amazonaws.com/theoatmeal-img/blog/science_book_news/{n}.png"))
        .collect();
    assert_eq!(images(&article.html), expected);
}

#[test]
fn the_oatmeal_comic_gives_the_comic() {
    let article = extracted(
        "theoatmeal-comic-oracle_scars.html",
        "https://theoatmeal.com/comics/oracle_scars",
        true,
    );
    let images = images(&article.html);
    assert_eq!(
        images[0],
        "https://s3.amazonaws.com/theoatmeal-img/comics/oracle_scars/oracle_scars.png"
    );
    assert!(!images.iter().any(|i| i.contains("/thumbnails/")));
}

#[test]
fn comics_keep_hover_text_but_lose_site_styling() {
    let page = r#"<html><head><meta property="og:title" content="Victor Von Dumb"></head><body>
        <div id="logo"><img src="/img/site-logo.png"></div>
        <article class="content"><div class="comic-area"><h1>Victor Von Dumb</h1><a id="comic-panels">
          <div class="comic-panel" style="width: 900px"><img src="/comics/p1.jpg" title="Hover" class="panel"></div>
          <div class="comic-panel"><img src="/comics/p2.jpg"></div>
          <div class="comic-panel"><img src="/comics/p3.jpg"></div>
        </a></div></article></body></html>"#;
    let article = extract(
        page,
        &Url::parse("https://blog.test/comic/1").unwrap(),
        true,
    )
    .unwrap();
    let doc = Document::fragment(article.html.as_str());
    assert_eq!(
        doc.select("img").nodes()[0].attr("title").as_deref(),
        Some("Hover")
    );
    assert!(
        doc.select("[class], [style], h1").is_empty(),
        "{}",
        article.html
    );
    assert_eq!(article.title.as_deref(), Some("Victor Von Dumb"));
}

/// Saved from a browser (images point at the saved copy's files).
#[test]
fn phoronix_gives_the_article_not_the_author_bio() {
    let article = extracted(
        "phoronix-news-Linux-7.5-Zlib-Update.html",
        "https://www.phoronix.com/news/Linux-7.5-Zlib-Update",
        false,
    );
    assert!(
        article
            .html
            .contains("Zlib 1.1.3 debuted back in July of 1998")
    );
    assert!(article.html.contains("long overdue Zlib DEFLATE upgrade"));
    assert!(
        !article.html.contains("principal author"),
        "the author bio below the article"
    );
    assert!(!article.html.contains("Related News"));
}

/// The same page with the article cut to its first paragraphs: most of
/// Phoronix's news is this short, and the bio used to outscore it.
#[test]
fn phoronix_gives_a_short_article_not_the_author_bio() {
    let page = std::fs::read_to_string(format!(
        "{}/tests/fixtures/phoronix-news-Linux-7.5-Zlib-Update.html",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let (start, rest) = page
        .split_once(r#"<br><p align="center"><img"#)
        .expect("the first picture");
    let (_, end) = rest
        .split_once("gets underway in late December.")
        .expect("the article's end");
    let article = extract(
        &format!("{start}{end}"),
        &Url::parse("https://www.phoronix.com/news/Linux-7.5-Zlib-Update").unwrap(),
        false,
    )
    .expect("an article");
    assert!(
        article
            .html
            .contains("Greg Kroah-Hartman has named himself")
    );
    assert!(!article.html.contains("principal author"));
}
