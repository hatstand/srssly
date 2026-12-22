//! Comics: the pictures of the element holding most of the page's
//! pictures, with any text among them (Penny Arcade's panels, The
//! Oatmeal's strip).

use super::clean::clean;
use super::{Article, absolutize, ancestors, chrome, page_title, select};
use crate::html::{attr, image_url, is_thumbnail};
use dom_query::{Document, NodeId, NodeRef};
use std::collections::HashMap;
use url::Url;

/// Share of a page's pictures that one element must hold to be where the
/// comic is.
const PICTURE_SHARE: f64 = 2.0 / 3.0;

pub(super) fn extract(html: &str, page_url: &Url) -> Option<Article> {
    let doc = Document::from(html);
    let body = doc.body()?;
    chrome::remove(&body);
    let images: Vec<_> = select(&body, "img")
        .into_iter()
        .filter(|i| is_picture(i, page_url))
        .collect();
    if images.is_empty() {
        return None;
    }
    let mut counts: HashMap<NodeId, usize> = HashMap::new();
    for image in &images {
        for a in ancestors(image) {
            *counts.entry(a.id).or_default() += 1;
        }
    }
    // Down to the deepest element that still holds enough of them.
    let needed = (images.len() as f64 * PICTURE_SHARE).ceil() as usize;
    let mut top = body;
    while let Some(child) = top
        .element_children()
        .into_iter()
        .find(|c| counts.get(&c.id).copied().unwrap_or(0) >= needed)
    {
        top = child;
    }
    let content = doc.tree.new_element("div");
    content.append_child(&top);
    for img in select(&content, "img") {
        if !is_picture(&img, page_url) {
            img.remove_from_parent();
        }
    }
    let title = page_title(&doc);
    clean(&content, title.as_deref());
    absolutize(&content, page_url);
    if select(&content, "img").is_empty() {
        return None;
    }
    Some(Article {
        html: content.inner_html().to_string(),
        title,
    })
}

/// An image that could be the content: not a thumbnail, logo, avatar or
/// icon, nor declared small.
fn is_picture(img: &NodeRef, base: &Url) -> bool {
    let Some(url) = image_url(img, Some(base)).filter(|u| !is_thumbnail(u)) else {
        return false;
    };
    let path = url.path().to_ascii_lowercase();
    if ["logo", "avatar", "icon", "sprite", "spacer"]
        .iter()
        .any(|w| path.contains(w))
    {
        return false;
    }
    !["width", "height"].iter().any(|a| {
        attr(img, a)
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|v| v < 150)
    })
}
