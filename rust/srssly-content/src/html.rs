//! Small HTML helpers shared by detection and extraction.

use dom_query::{Document, NodeRef};
use url::Url;

/// An image referenced from HTML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub url: Url,
    pub alt: Option<String>,
    /// The `title` attribute: the hover text on comics such as xkcd.
    pub title: Option<String>,
}

/// The element's text with runs of whitespace collapsed to one space and
/// the ends trimmed, as SwiftSoup's `text()`.
pub(crate) fn text(node: &NodeRef) -> String {
    node.text().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A trimmed, non-empty attribute.
pub(crate) fn attr(node: &NodeRef, name: &str) -> Option<String> {
    let value = node.attr(name)?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Roughly how many visible characters the HTML has, ignoring whitespace,
/// scripts and styles. Tells a full post from a teaser.
pub fn visible_text_length(html: &str) -> usize {
    let doc = Document::fragment(html);
    doc.select("script, style, noscript, template").remove();
    doc.root()
        .text()
        .chars()
        .filter(|c| !c.is_whitespace())
        .count()
}

/// `value` resolved against `base`, if that gives an http(s) URL.
pub fn resolve(value: &str, base: Option<&Url>) -> Option<Url> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let url = match base {
        Some(base) => base.join(value).ok()?,
        None => Url::parse(value).ok()?,
    };
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// The best URL for an image: the largest `srcset` candidate, else the
/// lazy-loading attributes, else `src` (which lazy loaders often point at a
/// placeholder).
pub fn image_url(img: &NodeRef, base: Option<&Url>) -> Option<Url> {
    let srcset = attr(img, "srcset").or_else(|| attr(img, "data-srcset"));
    if let Some(url) = srcset
        .as_deref()
        .and_then(largest_candidate)
        .and_then(|c| resolve(c, base))
    {
        return Some(url);
    }
    ["data-src", "data-lazy-src", "data-original", "src"]
        .iter()
        .find_map(|name| attr(img, name).and_then(|v| resolve(&v, base)))
}

/// The `srcset` candidate with the biggest width or density descriptor.
fn largest_candidate(srcset: &str) -> Option<&str> {
    let mut best: Option<(&str, f64)> = None;
    for candidate in srcset.split(',') {
        let mut parts = candidate.split_whitespace();
        let Some(url) = parts.next() else { continue };
        let size = parts
            .next_back()
            .and_then(|d| d.strip_suffix('w').or_else(|| d.strip_suffix('x')))
            .map_or(1.0, |n| n.parse().unwrap_or(1.0));
        if best.is_none_or(|(_, s)| size > s) {
            best = Some((url, size));
        }
    }
    best.map(|(url, _)| url)
}

/// The images in an HTML fragment, in order, without duplicates, tracking
/// pixels or feed-service trackers.
pub fn images(html: &str, base: Option<&Url>) -> Vec<ImageRef> {
    let doc = Document::fragment(html);
    let mut seen = Vec::new();
    let mut result = Vec::new();
    for img in doc.select("img, source").nodes() {
        let pixel = ["width", "height"]
            .iter()
            .all(|a| attr(img, a).as_deref() == Some("1"));
        let Some(url) = image_url(img, base).filter(|u| !pixel && !is_tracker(u)) else {
            continue;
        };
        if !seen.contains(&url) {
            seen.push(url.clone());
            result.push(ImageRef {
                url,
                alt: attr(img, "alt"),
                title: attr(img, "title"),
            });
        }
    }
    result
}

/// The images on a page that `selector` matches, in page order, with
/// relative URLs resolved: what site scripts ask for, such as SMBC's
/// red-button bonus panel that its feed leaves out. A bad selector matches
/// nothing.
pub fn matching_images(html: &str, page_url: &Url, selector: &str) -> Vec<ImageRef> {
    let doc = Document::from(html);
    let Some(matched) = doc.try_select(selector) else {
        return Vec::new();
    };
    let mut result: Vec<ImageRef> = Vec::new();
    for img in matched.nodes().iter().filter(|n| n.has_name("img")) {
        let Some(url) = image_url(img, Some(page_url)) else {
            continue;
        };
        if !result.iter().any(|i| i.url == url) {
            result.push(ImageRef {
                url,
                alt: attr(img, "alt"),
                title: attr(img, "title"),
            });
        }
    }
    result
}

/// FeedBurner and similar services append tracking images to every item.
fn is_tracker(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path();
    (host.ends_with("feedburner.com") && (path.starts_with("/~r/") || path.starts_with("/~ff/")))
        || host.ends_with("feedsportal.com")
        || host == "pixel.wp.com"
        || host == "stats.wordpress.com"
}

/// Whether an image's URL says it's a thumbnail, e.g. The Oatmeal's
/// `/thumbnails/…` teaser for a comic that is only on the page.
pub fn is_thumbnail(url: &Url) -> bool {
    url.path()
        .to_ascii_lowercase()
        .split(['/', '_', '-', '.'])
        .any(|part| matches!(part, "thumb" | "thumbs" | "thumbnail" | "thumbnails"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://example.org/posts/1").unwrap()
    }

    #[test]
    fn counts_visible_text_only() {
        assert_eq!(
            visible_text_length("<p>Hello <b>world</b></p><script>var x = 1;</script>"),
            10
        );
        assert_eq!(visible_text_length(""), 0);
    }

    #[test]
    fn resolves_only_http_urls() {
        assert_eq!(
            resolve("/a.png", Some(&base())).unwrap().as_str(),
            "https://example.org/a.png"
        );
        assert_eq!(resolve(" javascript:alert(1)", Some(&base())), None);
        assert_eq!(resolve("data:image/png;base64,AA", Some(&base())), None);
        assert_eq!(resolve("", Some(&base())), None);
        assert_eq!(resolve("x.png", None), None);
    }

    #[test]
    fn picks_largest_srcset_then_lazy_attributes() {
        let html = r#"<img src="ph.gif" srcset="a.jpg 300w, b.jpg 1200w, c.jpg 600w"><img src="ph.gif" data-src="lazy.jpg"><img src="plain.jpg">"#;
        let urls: Vec<_> = images(html, Some(&base()))
            .into_iter()
            .map(|i| i.url.path().to_string())
            .collect();
        assert_eq!(
            urls,
            ["/posts/b.jpg", "/posts/lazy.jpg", "/posts/plain.jpg"]
        );
    }

    #[test]
    fn skips_pixels_trackers_and_duplicates() {
        let html = r#"<img src="a.png" title=" Hover "><img src="a.png"><img src="p.gif" width="1" height="1"><img src="https://feeds.feedburner.com/~r/x/~4/y">"#;
        let found = images(html, Some(&base()));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title.as_deref(), Some("Hover"));
    }

    #[test]
    fn finds_the_images_a_selector_matches() {
        let page = r#"<img id="cc-comic" src="/comics/a.png" title="Hover text">
            <div id="aftercomic"><img src="https://www.smbc-comics.com/comics/after.png"><img src="/comics/a.png"></div>
            <div id="cc-comic"><span>not an image</span></div><img src="/other.png">"#;
        let page_url = Url::parse("https://www.smbc-comics.com/comic/a").unwrap();
        let found = matching_images(page, &page_url, "#cc-comic, #aftercomic img");
        let urls: Vec<_> = found.iter().map(|i| i.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://www.smbc-comics.com/comics/a.png",
                "https://www.smbc-comics.com/comics/after.png"
            ]
        );
        assert_eq!(found[0].title.as_deref(), Some("Hover text"));
        assert!(matching_images(page, &page_url, "#[").is_empty());
    }

    #[test]
    fn spots_thumbnails() {
        assert!(is_thumbnail(
            &Url::parse("https://theoatmeal.com/thumbnails/x.png").unwrap()
        ));
        assert!(is_thumbnail(
            &Url::parse("https://e.org/img/comic_thumb.jpg").unwrap()
        ));
        assert!(!is_thumbnail(
            &Url::parse("https://e.org/img/thumbtack.jpg").unwrap()
        ));
    }
}
