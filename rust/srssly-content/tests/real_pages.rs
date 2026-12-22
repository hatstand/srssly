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
