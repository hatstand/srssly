//! How to keep a feed's articles for offline reading.

/// How to keep a feed's articles for offline reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheMode {
    /// Pick a mode from what the feed provides (the default).
    Automatic,
    /// The feed's own content is enough, e.g. full-text blogs and most comics.
    FeedContent,
    /// Download the linked page and extract the article text and images.
    ExtractedArticle,
    /// Archive the whole linked page, e.g. comics whose feed only links out.
    FullPage,
}

impl CacheMode {
    /// The mode's name in sync records and settings.
    pub fn name(self) -> &'static str {
        match self {
            CacheMode::Automatic => "automatic",
            CacheMode::FeedContent => "feedContent",
            CacheMode::ExtractedArticle => "extractedArticle",
            CacheMode::FullPage => "fullPage",
        }
    }

    /// The mode with this name; a mode from a newer app reads as automatic.
    pub fn from_name(name: &str) -> Self {
        [
            CacheMode::FeedContent,
            CacheMode::ExtractedArticle,
            CacheMode::FullPage,
        ]
        .into_iter()
        .find(|m| m.name() == name)
        .unwrap_or(CacheMode::Automatic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_modes_round_trip_by_name() {
        for mode in [
            CacheMode::Automatic,
            CacheMode::FeedContent,
            CacheMode::ExtractedArticle,
            CacheMode::FullPage,
        ] {
            assert_eq!(CacheMode::from_name(mode.name()), mode);
        }
        assert_eq!(CacheMode::from_name("somethingNew"), CacheMode::Automatic);
    }
}
