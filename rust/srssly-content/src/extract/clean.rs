//! Cleaning an extracted article of leftover chrome and site styling.

use super::chrome::{class_and_id, contains_any};
use super::{select, tag};
use crate::html::{attr, text};
use dom_query::NodeRef;

/// Class or id words that make an element more likely the article.
const POSITIVE: &[&str] = &[
    "article",
    "body",
    "content",
    "entry",
    "hentry",
    "h-entry",
    "main",
    "page",
    "pagination",
    "post",
    "prose",
    "text",
    "blog",
    "story",
];
/// Class or id words that make an element less likely the article.
const NEGATIVE: &[&str] = &[
    "-ad-",
    "hidden",
    "banner",
    "combx",
    "comment",
    "com-",
    "contact",
    "footer",
    "gdpr",
    "masthead",
    "media",
    "meta",
    "outbrain",
    "promo",
    "related",
    "scroll",
    "share",
    "shoutbox",
    "sidebar",
    "skyscraper",
    "sponsor",
    "shopping",
    "tags",
    "widget",
    "author",
    "byline",
    "newsletter",
    "subscribe",
    "cta",
];

/// Attributes the reader keeps; the rest are site styling or scripting.
const KEPT_ATTRIBUTES: &[&str] = &[
    "href", "src", "alt", "title", "colspan", "rowspan", "start", "reversed", "type", "datetime",
    "lang", "dir", "cite",
];

/// +25 for each of class and id that sounds like the article, -25 for each
/// that sounds like chrome.
pub(super) fn class_weight(e: &NodeRef) -> f64 {
    let mut weight = 0.0;
    for part in [e.class(), e.id_attr()].into_iter().flatten() {
        let part = part.to_ascii_lowercase();
        if part.is_empty() {
            continue;
        }
        if contains_any(&part, NEGATIVE) || part.split_whitespace().any(|w| w == "hid") {
            weight -= 25.0;
        }
        if contains_any(&part, POSITIVE) {
            weight += 25.0;
        }
    }
    weight
}

/// Share of the element's text that is link text.
pub(super) fn link_density(e: &NodeRef) -> f64 {
    let length = text(e).chars().count();
    if length == 0 {
        return 0.0;
    }
    let links: usize = select(e, "a").iter().map(|a| text(a).chars().count()).sum();
    links as f64 / length as f64
}

fn normalised(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn number(e: &NodeRef, name: &str) -> i64 {
    attr(e, name).and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub(super) fn clean(content: &NodeRef, title: Option<&str>) {
    // The reader shows its own title. Sites append their name to og:title,
    // so the page's heading may be just the start of it. Only before the
    // article's text starts.
    let title = title.map(normalised).unwrap_or_default();
    if !title.is_empty() {
        for e in select(content, "h1, h2, h3, div, p, span")
            .into_iter()
            .take(40)
        {
            let heading = normalised(&text(&e));
            if heading.is_empty() || !select(&e, "img").is_empty() {
                continue;
            }
            if heading == title || (heading.chars().count() >= 10 && title.starts_with(&heading)) {
                e.remove_from_parent();
                break;
            }
            if tag(&e) == "p" {
                break;
            }
        }
    }
    for h1 in select(content, "h1") {
        h1.rename("h2");
    }

    // Leftover lists of links, share bars and tiny boxes, innermost first.
    for e in select(content, "div, section, header, ul, ol, table, figure")
        .into_iter()
        .rev()
    {
        if e.parent().is_none() {
            continue;
        }
        let length = text(&e).chars().count();
        let images = select(&e, "img").len();
        let paragraphs = select(&e, "p").len();
        let is = |t: &str| tag(&e) == t;
        if (class_weight(&e) < 0.0 && length < 500)
            || (images == 0 && length < 25 && select(&e, "pre, code, hr, br, table").is_empty())
            || (!is("figure") && link_density(&e) > 0.5 && paragraphs < 2)
            // A post's header: title, author, date, already shown.
            || (is("header") && images == 0 && paragraphs == 0 && length < 200)
        {
            e.remove_from_parent();
        }
    }

    // Avatars and icons.
    for img in select(content, "img") {
        let (width, height) = (number(&img, "width"), number(&img, "height"));
        let words = format!(
            "{} {}",
            class_and_id(&img),
            attr(&img, "src").unwrap_or_default().to_ascii_lowercase()
        );
        if (width > 0 && width < 64)
            || (height > 0 && height < 64)
            || words.contains("avatar")
            || words.contains("rounded-full")
        {
            img.remove_from_parent();
        }
    }

    // Site styling is gone, so presentational attributes only get in the
    // way (fixed widths are what make pages scroll sideways).
    for e in select(content, "*") {
        let is_code = tag(&e) == "code";
        for a in e.attrs() {
            let name = a.name.local.to_string().to_ascii_lowercase();
            let kept = KEPT_ATTRIBUTES.contains(&name.as_str())
                || (is_code && name == "class")
                || name.starts_with("data-src")
                || name == "srcset";
            if !kept {
                e.remove_attr(&a.name.local);
            }
        }
    }
}
