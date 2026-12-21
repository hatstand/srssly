//! Text articles: a small take on Mozilla's Readability. Paragraphs score
//! their ancestors, the best-scoring container (less its share of link
//! text) is the article, and siblings that belong with it join it.

use super::clean::{class_weight, link_density};
use super::{ancestors, select, tag};
use crate::html::{attr, text};
use dom_query::{NodeId, NodeRef};
use std::collections::HashMap;

const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "ul",
];

fn is_block(node: &NodeRef) -> bool {
    node.is_element() && BLOCK_TAGS.contains(&tag(node).as_str())
}

fn chars(node: &NodeRef) -> usize {
    text(node).chars().count()
}

/// Wraps text sitting directly in a container beside blocks (an article
/// written as text and `<br>`s around a picture, as on Phoronix) in
/// paragraphs, so it scores as the article does.
pub(super) fn wrap_loose_text(body: &NodeRef) {
    for e in select(body, "div, section, article, main") {
        let nodes = e.children();
        if !nodes.iter().any(is_block) {
            continue;
        }
        let mut run: Vec<NodeRef> = Vec::new();
        let flush = |run: &mut Vec<NodeRef>| {
            let words = run.iter().map(|n| n.text().to_string()).collect::<String>();
            if let Some(first) = run.first().filter(|_| !words.trim().is_empty()) {
                let p = e.tree.new_element("p");
                first.insert_before(&p);
                for node in run.iter() {
                    p.append_child(node);
                }
            }
            run.clear();
        };
        for node in nodes {
            if is_block(&node) {
                flush(&mut run)
            } else {
                run.push(node)
            }
        }
        flush(&mut run);
    }
}

/// The element whose paragraphs make it the article.
pub(super) struct Candidate<'a> {
    pub element: NodeRef<'a>,
    pub score: f64,
    /// Every scored element's score, less its share of link text.
    pub scores: HashMap<NodeId, f64>,
}

fn base_score(e: &NodeRef) -> f64 {
    class_weight(e)
        + match tag(e).as_str() {
            "div" | "article" | "main" => 5.0,
            "pre" | "td" | "blockquote" => 3.0,
            "address" | "ol" | "ul" | "dl" | "dd" | "dt" | "li" => -3.0,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => -5.0,
            _ => 0.0,
        }
}

pub(super) fn top_candidate<'a>(body: &NodeRef<'a>) -> Option<Candidate<'a>> {
    let mut scores: HashMap<NodeId, f64> = HashMap::new();
    // In page order, so ties go to the first.
    let mut scored: Vec<NodeRef<'a>> = Vec::new();
    for e in select(body, "p, pre, td, div, section") {
        // A div holding only text and inline elements is a paragraph.
        if matches!(tag(&e).as_str(), "div" | "section")
            && e.element_children().iter().any(is_block)
        {
            continue;
        }
        let words = text(&e);
        let length = words.chars().count();
        if length < 25 {
            continue;
        }
        let commas = words
            .split(',')
            .filter(|s| !s.is_empty())
            .count()
            .saturating_sub(1);
        let score = 1.0 + commas as f64 + (length as f64 / 100.0).min(3.0);
        for (level, a) in ancestors(&e).into_iter().take(5).enumerate() {
            let entry = scores.entry(a.id).or_insert_with(|| {
                scored.push(a);
                base_score(&a)
            });
            *entry += score / [1.0, 2.0].get(level).copied().unwrap_or(level as f64 * 3.0);
        }
    }

    let mut best: Option<(NodeRef<'a>, f64)> = None;
    for e in &scored {
        let adjusted = scores[&e.id] * (1.0 - link_density(e));
        scores.insert(e.id, adjusted);
        if best.is_none_or(|(_, s)| adjusted > s) {
            best = Some((*e, adjusted));
        }
    }
    let (mut top, top_score) = best?;

    // When other strong candidates (sections of a post split into separate
    // blocks) share an ancestor with the best one, that ancestor is the
    // article.
    let mut alternatives: Vec<_> = scored
        .iter()
        .filter(|e| e.id != top.id && scores[&e.id] >= top_score * 0.75)
        .collect();
    alternatives.sort_by(|a, b| scores[&b.id].total_cmp(&scores[&a.id]));
    alternatives.truncate(4);
    if alternatives.len() >= 3 {
        let sets: Vec<Vec<NodeId>> = alternatives
            .iter()
            .map(|e| ancestors(e).iter().map(|a| a.id).collect())
            .collect();
        if let Some(shared) = ancestors(&top)
            .into_iter()
            .filter(|a| tag(a) != "body")
            .find(|a| sets.iter().filter(|s| s.contains(&a.id)).count() >= 3)
        {
            top = shared;
        }
    }

    // A wrapper with nothing else in it is the same article, and its
    // siblings (a lead image, say) are worth considering.
    while let Some(parent) = top.parent().filter(|p| p.is_element() && tag(p) != "body") {
        if parent.element_children().len() != 1 {
            break;
        }
        top = parent;
    }
    Some(Candidate {
        element: top,
        score: top_score,
        scores,
    })
}

/// The top candidate plus siblings that belong with it: a lead image just
/// before it, or sections and paragraphs split off into their own
/// containers.
pub(super) fn assemble<'a>(candidate: &Candidate<'a>, container: &NodeRef<'a>) {
    let top = candidate.element;
    let Some(parent) = top.parent().filter(|p| p.is_element() && tag(p) != "body") else {
        container.append_child(&top);
        return;
    };
    let top_class = top.class().map(|c| c.to_string()).unwrap_or_default();
    // Siblings scoring a fifth of the article are more of it (posts split
    // into sections, an image with a caption).
    let threshold = (candidate.score * 0.2).max(10.0);
    let siblings = parent.element_children();
    let top_index = siblings.iter().position(|s| s.id == top.id).unwrap_or(0);
    for (index, sibling) in siblings.iter().enumerate() {
        let same_class = !top_class.is_empty() && sibling.class().is_some_and(|c| *c == *top_class);
        let mut score = candidate.scores.get(&sibling.id).copied().unwrap_or(0.0);
        if same_class {
            score += candidate.score * 0.2;
        }
        let keep = sibling.id == top.id
            || score >= threshold
            || (same_class && chars(sibling) > 80)
            || (tag(sibling) == "p" && chars(sibling) > 80 && link_density(sibling) < 0.25)
            || (index + 1 == top_index && is_lead_image(sibling));
        if keep {
            container.append_child(sibling);
        }
    }
}

/// An image (or figure) with little text, that isn't an avatar or icon.
fn is_lead_image(e: &NodeRef) -> bool {
    let images = if tag(e) == "img" {
        vec![*e]
    } else {
        select(e, "img")
    };
    let [image] = images.as_slice() else {
        return false;
    };
    let width: i64 = attr(image, "width")
        .and_then(|w| w.parse().ok())
        .unwrap_or(0);
    chars(e) < 200 && (width == 0 || width >= 300)
}

/// Whether an image comes before the first paragraph of text.
pub(super) fn starts_with_image(content: &NodeRef) -> bool {
    for e in select(content, "img, p") {
        if tag(&e) == "img" {
            return true;
        }
        if chars(&e) > 40 {
            return false;
        }
    }
    false
}
