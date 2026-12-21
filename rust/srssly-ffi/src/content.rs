//! The iOS app's per-feed logic, from srssly-content: the same article
//! extraction, page images and cache-mode detection as the web client.
//! Unrelated to keys; it lives in this crate because an app can link only
//! one Rust static library.

use srssly_content::{CacheMode, FeedItem, detect, effective_mode, extract};
use url::Url;

/// An article pulled out of its page.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct ExtractedArticle {
    /// An HTML fragment with absolute URLs, styled by the reader.
    pub html: String,
    pub title: Option<String>,
}

/// An image on an article's page.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct PageImage {
    pub url: String,
    pub alt: Option<String>,
    /// Hover text on comics such as xkcd.
    pub title: Option<String>,
}

/// What cache-mode detection needs from a feed item.
#[derive(Debug, uniffi::Record)]
pub struct FeedItemContent {
    pub link: Option<String>,
    /// The item's content, else its summary.
    pub html: Option<String>,
    pub has_image_enclosures: bool,
}

/// The article in a page, or nil if nothing there looks like one.
/// `pictures_first` for picture posts (see `is_picture_post`).
#[uniffi::export]
pub fn extract_article(
    html: String,
    page_url: String,
    pictures_first: bool,
) -> Option<ExtractedArticle> {
    let article = extract::extract(&html, &Url::parse(&page_url).ok()?, pictures_first)?;
    Some(ExtractedArticle {
        html: article.html,
        title: article.title,
    })
}

/// Whether a post whose feed entry is `feed_html` is mostly pictures.
#[uniffi::export]
pub fn is_picture_post(feed_html: Option<String>) -> bool {
    extract::is_picture_post(feed_html.as_deref())
}

/// The images on a page that `selector` matches, in page order.
#[uniffi::export]
pub fn matching_images(html: String, page_url: String, selector: String) -> Vec<PageImage> {
    let Ok(page_url) = Url::parse(&page_url) else {
        return Vec::new();
    };
    srssly_content::html::matching_images(&html, &page_url, &selector)
        .into_iter()
        .map(|i| PageImage {
            url: i.url.into(),
            alt: i.alt,
            title: i.title,
        })
        .collect()
}

/// The cache mode for a feed, from its latest items: `feedContent` or
/// `extractedArticle`.
#[uniffi::export]
pub fn detect_cache_mode(items: Vec<FeedItemContent>) -> String {
    let items: Vec<_> = items
        .iter()
        .map(|i| FeedItem {
            link: i.link.as_deref().and_then(|l| Url::parse(l).ok()),
            html: i.html.as_deref(),
            has_image_enclosures: i.has_image_enclosures,
        })
        .collect();
    detect(&items).name().into()
}

/// The mode to keep an article in: the subscription's choice, else the
/// site script's, else the mode detected from the feed.
#[uniffi::export]
pub fn effective_cache_mode(chosen: String, site: Option<String>, detected: String) -> String {
    let site = site.map(|m| CacheMode::from_name(&m));
    effective_mode(
        CacheMode::from_name(&chosen),
        site,
        CacheMode::from_name(&detected),
    )
    .name()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosses_the_extractor_and_detection() {
        let page = format!(
            "<html><body><article><p>{}</p></article></body></html>",
            "Words, and more words. ".repeat(20)
        );
        let article = extract_article(page, "https://e.org/p".into(), false).unwrap();
        assert!(article.html.contains("Words, and more words."));
        assert_eq!(
            extract_article("<p>x</p>".into(), "not a url".into(), false),
            None
        );
        let teaser = FeedItemContent {
            link: Some("https://e.org/1".into()),
            html: Some("More…".into()),
            has_image_enclosures: false,
        };
        assert_eq!(detect_cache_mode(vec![teaser]), "extractedArticle");
        assert_eq!(
            effective_cache_mode(
                "automatic".into(),
                Some("fullPage".into()),
                "feedContent".into()
            ),
            "fullPage"
        );
    }

    #[test]
    fn crosses_page_images() {
        let found = matching_images(
            r#"<img id="c" src="/a.png" title="T">"#.into(),
            "https://e.org/p".into(),
            "#c".into(),
        );
        assert_eq!(
            found,
            [PageImage {
                url: "https://e.org/a.png".into(),
                alt: None,
                title: Some("T".into())
            }]
        );
        assert!(is_picture_post(None));
    }
}
