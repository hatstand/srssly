//! Picks how to keep a feed's articles offline when its subscription is
//! set to [`CacheMode::Automatic`].
//!
//! Most feeds either carry the whole post (full-text blogs, and most
//! comics, whose items are just the image) or only a teaser that links out.
//! A feed whose items mostly have real content is `FeedContent`; otherwise
//! the article is extracted from the linked page (`ExtractedArticle`).
//! Whole pages (`FullPage`) are only kept when a site rule or the
//! subscription asks for them.

use crate::cache_mode::CacheMode;
use crate::html::{images, is_thumbnail, visible_text_length};
use url::Url;

/// Visible characters above which an item counts as a full post.
pub const FULL_TEXT_THRESHOLD: usize = 500;

/// What detection needs from a feed item.
#[derive(Clone, Debug, Default)]
pub struct FeedItem<'a> {
    pub link: Option<Url>,
    /// The item's content, else its summary.
    pub html: Option<&'a str>,
    pub has_image_enclosures: bool,
}

/// The mode for a feed, from its latest items.
pub fn detect(items: &[FeedItem]) -> CacheMode {
    let linked: Vec<_> = items.iter().filter(|i| i.link.is_some()).collect();
    // Nothing to fetch: the feed's content is all there is.
    if linked.is_empty() {
        return CacheMode::FeedContent;
    }
    let complete = linked.iter().filter(|i| has_content(i)).count();
    if complete * 2 >= linked.len() {
        CacheMode::FeedContent
    } else {
        CacheMode::ExtractedArticle
    }
}

/// The mode to use for an item: the subscription's choice; when that is
/// automatic, a site rule's mode; else the mode detected from the feed.
/// Detection used to say `FullPage` for summary-only feeds; that is read as
/// `ExtractedArticle`.
pub fn effective_mode(
    chosen: CacheMode,
    site_rule: Option<CacheMode>,
    detected: CacheMode,
) -> CacheMode {
    match (chosen, site_rule, detected) {
        (CacheMode::Automatic, Some(rule), _) => rule,
        (CacheMode::Automatic, None, CacheMode::FullPage) => CacheMode::ExtractedArticle,
        (CacheMode::Automatic, None, detected) => detected,
        (chosen, _, _) => chosen,
    }
}

/// Whether an item's own HTML is worth reading on its own: long enough to
/// be the post, or carrying an image (a comic) that isn't just a thumbnail
/// of what's on the page.
pub fn has_content(item: &FeedItem) -> bool {
    let html = item.html.unwrap_or("");
    item.has_image_enclosures
        || images(html, item.link.as_ref())
            .iter()
            .any(|i| !is_thumbnail(&i.url))
        || visible_text_length(html) >= FULL_TEXT_THRESHOLD
}

#[cfg(test)]
mod tests {
    use super::*;
    use CacheMode::*;

    fn item(html: &str) -> FeedItem<'_> {
        FeedItem {
            link: Url::parse("https://example.org/p").ok(),
            html: Some(html),
            has_image_enclosures: false,
        }
    }

    #[test]
    fn full_posts_and_comics_are_feed_content() {
        let long = "word ".repeat(120);
        assert_eq!(
            detect(&[item(&long), item("<img src=\"comic.png\">")]),
            FeedContent
        );
    }

    #[test]
    fn teasers_and_thumbnails_are_extracted() {
        let long = "x".repeat(600);
        let items = [
            item("Read more…"),
            item("<img src=\"/thumbnails/a.png\">"),
            item(&long),
        ];
        assert_eq!(detect(&items), ExtractedArticle);
    }

    #[test]
    fn unlinked_items_need_nothing_fetched() {
        assert_eq!(
            detect(&[FeedItem {
                html: Some("hi"),
                ..Default::default()
            }]),
            FeedContent
        );
        assert_eq!(detect(&[]), FeedContent);
    }

    #[test]
    fn image_enclosures_count_as_content() {
        assert!(has_content(&FeedItem {
            has_image_enclosures: true,
            ..item("")
        }));
    }

    #[test]
    fn choice_beats_rule_beats_detection() {
        assert_eq!(
            effective_mode(FullPage, Some(ExtractedArticle), FeedContent),
            FullPage
        );
        assert_eq!(
            effective_mode(Automatic, Some(ExtractedArticle), FeedContent),
            ExtractedArticle
        );
        assert_eq!(effective_mode(Automatic, None, FeedContent), FeedContent);
        assert_eq!(effective_mode(Automatic, None, FullPage), ExtractedArticle);
    }
}
