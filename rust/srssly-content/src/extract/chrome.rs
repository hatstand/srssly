//! Removing what is never the article.

use super::{select, tag};
use dom_query::NodeRef;

/// Class or id words that mark chrome.
const UNLIKELY: &[&str] = &[
    "-ad-",
    "ai2html",
    "banner",
    "breadcrumbs",
    "combx",
    "comment",
    "community",
    "cover-wrap",
    "disqus",
    "extra",
    "footer",
    "gdpr",
    "header",
    "legends",
    "menu",
    "related",
    "remark",
    "replies",
    "rss",
    "shoutbox",
    "sidebar",
    "skyscraper",
    "social",
    "sponsor",
    "supplemental",
    "ad-break",
    "agegate",
    "pagination",
    "pager",
    "popup",
    "yom-remote",
    "navbar",
    "nav-",
    "cookie",
    "newsletter",
    "subscribe",
    "signup",
    "promo",
    // Bios below the article, which can outscore a short one.
    "about-author",
    "about-the-author",
    "author-bio",
    "author-box",
];
/// Words that save an unlikely-looking element ("main-header-content").
const MAYBE: &[&str] = &[
    "and", "article", "body", "column", "content", "main", "shadow", "prose", "post", "entry",
    "story",
];

/// Whether lowercase `s` contains any of `words`.
pub(super) fn contains_any(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

/// The element's class and id, lowercase.
pub(super) fn class_and_id(e: &NodeRef) -> String {
    let class = e.class().map(|c| c.to_string()).unwrap_or_default();
    let id = e.id_attr().map(|c| c.to_string()).unwrap_or_default();
    format!("{class} {id}").to_ascii_lowercase()
}

/// Removes scripts, forms, navigation, hidden elements, and containers
/// whose class or id says they're chrome.
pub(super) fn remove(body: &NodeRef) {
    let never = "script, style, noscript, template, link, meta, iframe, object, embed, form, button, input, select, \
                 textarea, nav, aside, footer, dialog, svg, canvas, [role=navigation], [role=banner], \
                 [role=contentinfo], [role=complementary], [role=dialog], [role=menu], [aria-hidden=true], [hidden]";
    for e in select(body, never) {
        e.remove_from_parent();
    }
    for e in select(body, "[style]") {
        let style = e
            .attr("style")
            .unwrap_or_default()
            .replace(' ', "")
            .to_ascii_lowercase();
        if style.contains("display:none") || style.contains("visibility:hidden") {
            e.remove_from_parent();
        }
    }
    for e in select(body, "*") {
        if matches!(tag(&e).as_str(), "body" | "a" | "article" | "main" | "html") {
            continue;
        }
        let words = class_and_id(&e);
        let in_code = super::ancestors(&e)
            .iter()
            .any(|a| matches!(tag(a).as_str(), "table" | "code" | "pre"));
        if contains_any(&words, UNLIKELY) && !contains_any(&words, MAYBE) && !in_code {
            e.remove_from_parent();
        }
    }
}
