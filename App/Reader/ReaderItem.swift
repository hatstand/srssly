import SrsslyCore
import SrsslyStore

extension ReaderDocument.Item {
    /// What the reader shows for `article` from its feed: its content, with
    /// its image enclosures, hover text and any extra images from its site
    /// script.
    init(article: Article, subscription: Subscription?) {
        let link = article.link
        let site = SiteScripts.bundled.site(article: link, feed: subscription?.feedURL)
        let byline = [subscription?.title, article.publishedAt.formatted(date: .abbreviated, time: .shortened)]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        let html = article.contentHTML ?? article.summaryHTML
        let enclosures = ReaderDocument.enclosuresToShow(article.imageEnclosures, feedHTML: html, base: link)
        self.init(
            title: article.title, byline: byline, link: link,
            html: html,
            // The feed's image enclosures (the comic, on Cyanide & Happiness)
            // come first, then images the site script found on the page.
            extraImages: enclosures.map { ImageReference(url: $0) } + article.extraImages,
            showsImageTitles: site?.showsImageTitles ?? false,
            // Only the page's extras hide, never the feed's own enclosures.
            hidesExtraImages: article.extraImagesHidden && !article.extraImages.isEmpty
        )
    }
}
