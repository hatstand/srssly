//! The web client's per-feed logic, from srssly-content: the same site
//! rules, offline-mode detection and article extraction as the iOS app. A
//! module of its own, apart from the keys, so the browser loads it only when
//! an article needs its page.

use srssly_content::{CacheMode, FeedItem, detect, effective_mode, extract};
use url::Url;
use wasm_bindgen::prelude::*;

fn parse(url: Option<String>) -> Option<Url> {
    url.and_then(|u| Url::parse(&u).ok())
}

/// The mode to keep an article in: the subscription's choice, else the
/// site script's, else the mode detected from the feed's latest items.
#[wasm_bindgen(js_name = effectiveCacheMode)]
pub fn effective_cache_mode(chosen: &str, site: Option<String>, detected: &str) -> String {
    let rule = site.map(|m| CacheMode::from_name(&m));
    effective_mode(
        CacheMode::from_name(chosen),
        rule,
        CacheMode::from_name(detected),
    )
    .name()
    .into()
}

/// Collects a feed's latest items to detect its cache mode.
#[wasm_bindgen]
#[derive(Default)]
pub struct CacheModeDetector {
    items: Vec<(Option<Url>, String, bool)>,
}

#[wasm_bindgen]
impl CacheModeDetector {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an item: its link, its content (else summary) HTML, and whether
    /// it has image enclosures.
    pub fn add(&mut self, link: Option<String>, html: Option<String>, has_image_enclosures: bool) {
        self.items
            .push((parse(link), html.unwrap_or_default(), has_image_enclosures));
    }

    /// `feedContent` or `extractedArticle`.
    pub fn detect(&self) -> String {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|(link, html, enclosures)| FeedItem {
                link: link.clone(),
                html: Some(html),
                has_image_enclosures: *enclosures,
            })
            .collect();
        detect(&items).name().into()
    }
}

/// An article pulled out of its page.
#[wasm_bindgen(getter_with_clone)]
pub struct ExtractedArticle {
    /// An HTML fragment with absolute URLs; still to be sanitized.
    pub html: String,
    pub title: Option<String>,
}

/// The article in a page, or undefined if nothing there looks like one.
/// `picturesFirst` for picture posts (see `isPicturePost`).
#[wasm_bindgen(js_name = extractArticle)]
pub fn extract_article(
    html: &str,
    page_url: &str,
    pictures_first: bool,
) -> Option<ExtractedArticle> {
    let article = extract::extract(html, &Url::parse(page_url).ok()?, pictures_first)?;
    Some(ExtractedArticle {
        html: article.html,
        title: article.title,
    })
}

/// Whether a post whose feed entry is `feedHTML` is mostly pictures.
#[wasm_bindgen(js_name = isPicturePost)]
pub fn is_picture_post(feed_html: Option<String>) -> bool {
    extract::is_picture_post(feed_html.as_deref())
}

/// An image on an article's page.
#[wasm_bindgen(getter_with_clone)]
pub struct PageImage {
    pub url: String,
    pub alt: Option<String>,
    pub title: Option<String>,
}

/// The images on a page that `selector` matches, in page order.
#[wasm_bindgen(js_name = matchingImages)]
pub fn matching_images(html: &str, page_url: &str, selector: &str) -> Vec<PageImage> {
    let Ok(page_url) = Url::parse(page_url) else {
        return Vec::new();
    };
    srssly_content::html::matching_images(html, &page_url, selector)
        .into_iter()
        .map(|i| PageImage {
            url: i.url.into(),
            alt: i.alt,
            title: i.title,
        })
        .collect()
}
