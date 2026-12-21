//! Pulls the article out of a web page, leaving the site's navigation,
//! banners, menus, share buttons and footers behind.
//!
//! A page with too little text for an article, such as a comic, gives its
//! pictures: the deepest element holding most of the page's images.

mod chrome;
mod clean;
mod pictures;

use crate::html::{attr, image_url, text};
use dom_query::{Document, NodeRef, Selection};
use url::Url;

/// An article pulled out of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Article {
    /// The article's content: an HTML fragment with absolute URLs.
    pub html: String,
    /// The page's title, if it had one.
    pub title: Option<String>,
}

/// Visible characters in a post's feed entry below which it counts as a
/// picture post (a comic whose entry is just "New comic!").
pub const PICTURE_POST_TEXT_LENGTH: usize = 100;

/// Whether a post whose feed entry is `feed_html` is mostly pictures.
pub fn is_picture_post(feed_html: Option<&str>) -> bool {
    crate::html::visible_text_length(feed_html.unwrap_or("")) < PICTURE_POST_TEXT_LENGTH
}

/// The article in `html`, or `None` if nothing on the page looks like one.
/// With `pictures_first` (for picture posts), the pictures are tried first,
/// so a comic beside a news post gives the comic.
pub fn extract(html: &str, page_url: &Url, pictures_first: bool) -> Option<Article> {
    // Text articles come next; until then every page is read as pictures.
    let _ = pictures_first;
    pictures::extract(html, page_url)
}

/// The lowercase tag name.
fn tag(node: &NodeRef) -> String {
    node.node_name()
        .map(|n| n.to_ascii_lowercase())
        .unwrap_or_default()
}

fn select<'a>(node: &NodeRef<'a>, selector: &str) -> Vec<NodeRef<'a>> {
    Selection::from(*node).select(selector).nodes().to_vec()
}

/// The element's ancestors, nearest first, up to but not including `html`.
fn ancestors<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    node.ancestors_it(None)
        .filter(|a| a.is_element() && tag(a) != "html")
        .collect()
}

/// The page's title: its sharing title, else its first heading, else
/// `<title>`.
fn page_title(doc: &Document) -> Option<String> {
    let meta = ["meta[property='og:title']", "meta[name='twitter:title']"]
        .iter()
        .find_map(|s| {
            doc.select(s)
                .nodes()
                .first()
                .and_then(|m| attr(m, "content"))
        });
    meta.or_else(|| {
        doc.select("h1")
            .nodes()
            .first()
            .map(text)
            .filter(|t| !t.is_empty())
    })
    .or_else(|| {
        doc.select("title")
            .nodes()
            .first()
            .map(text)
            .filter(|t| !t.is_empty())
    })
}

/// Makes links and images absolute, drops script links and in-page
/// anchors, and leaves each image one `src` (lazy-loading and `srcset`
/// attributes would override it).
fn absolutize(content: &NodeRef, base: &Url) {
    for a in select(content, "a[href]") {
        let href = attr(&a, "href").unwrap_or_default();
        if href.starts_with('#') || href.to_ascii_lowercase().starts_with("javascript:") {
            a.remove_attr("href");
        } else if let Ok(url) = base.join(&href) {
            a.set_attr("href", url.as_str());
        }
    }
    for img in select(content, "img") {
        let Some(url) = image_url(&img, Some(base)) else {
            img.remove_from_parent();
            continue;
        };
        img.set_attr("src", url.as_str());
        img.remove_attrs(&[
            "srcset",
            "data-src",
            "data-srcset",
            "data-lazy-src",
            "data-original",
            "loading",
            "sizes",
            "decoding",
            "data-nimg",
        ]);
    }
    // <picture> sources would override the chosen image.
    for source in select(content, "picture > source") {
        source.remove_from_parent();
    }
}
