import SrsslyCore
import SrsslyStore

extension ReaderDocument.Item {
    /// What the reader shows for `article` from its feed: its content, with
    /// its image enclosures, hover text and any extra images from site rules.
    init(article: Article, subscription: Subscription?) {
        let link = article.link
        let rule = SiteRules.rule(article: link, feed: subscription?.feedURL)
        let byline = [subscription?.title, article.publishedAt.formatted(date: .abbreviated, time: .shortened)]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        let html = article.contentHTML ?? article.summaryHTML
        let enclosures = ReaderDocument.enclosuresToShow(article.imageEnclosures, feedHTML: html, base: link)
        self.init(
            title: article.title, byline: byline, link: link,
            html: html,
            // The feed's image enclosures (the comic, on Cyanide & Happiness)
            // come first, then images a site rule found on the page.
            extraImages: enclosures.map { ImageReference(url: $0) } + article.extraImages,
            showsImageTitles: rule?.showsImageTitles ?? false,
            hidesExtraImages: rule?.hidesExtraImages ?? false
        )
    }
}
