import Foundation
import SwiftSoup
import Testing
@testable import SrsslyCore

@Suite struct ArticleExtractorTests {
    let pageURL = URL(string: "https://blog.test/posts/netmap")!
    let paragraph = "<p>" + String(repeating: "Tailscale keeps working, even when the connection does not, which is nice. ", count: 4) + "</p>"

    /// A page like a modern blog's: banner, nav menus, a header with the
    /// title and author, the post, related posts and a footer.
    private var page: String {
        """
        <html><head>
        <title>Netmap caching | Blog</title>
        <meta property="og:title" content="Netmap caching">
        <meta property="og:image" content="https://cdn.test/hero.png">
        </head><body>
        <section class="sticky banner"><a href="/events">Visit us at ReInvent</a></section>
        <header class="site-header"><ul><li><a href="/blog">Blog</a></li><li><a href="/docs">Docs</a></li><li><a href="/download">Download</a></li></ul></header>
        <div class="menu"><a href="/a">How it works</a><a href="/b">Features</a><a href="/c">Integrations</a></div>
        <main>
          <div class="post-header"><h1>Netmap caching</h1><img class="avatar" src="/me.png" width="32" height="32">By Claus</div>
          <div class="blog-content-prose" style="width: 1200px">
            \(paragraph)
            <h2>How it works</h2>
            \(paragraph)
            <figure><img src="/diagram.png" srcset="/diagram.png 1x, /diagram@2x.png 2x" width="3840" loading="lazy"><figcaption>The diagram</figcaption></figure>
            <p>Read <a href="../docs/caching">the docs</a> or <a href="#top">go up</a>.</p>
            <script>alert(1)</script>
            <div class="share-buttons"><a href="https://x.test/share">Share</a></div>
          </div>
        </main>
        <div class="related-posts"><a href="/1">Another post</a><a href="/2">And another</a></div>
        <footer><a href="/privacy">Privacy</a></footer>
        </body></html>
        """
    }

    private func extracted() throws -> (ArticleExtractor.Article, Document) {
        let article = try #require(ArticleExtractor.extract(page, pageURL: pageURL))
        return (article, try SwiftSoup.parseBodyFragment(article.html))
    }

    @Test func keepsTheArticleAndDropsTheSiteAroundIt() throws {
        let (article, doc) = try extracted()
        let text = try doc.text()
        #expect(text.contains("Tailscale keeps working"))
        #expect(text.contains("How it works"))
        #expect(try doc.select("figcaption").text() == "The diagram")
        for chrome in ["ReInvent", "Download", "Integrations", "Another post", "Privacy", "Share"] {
            #expect(!text.contains(chrome), "\(chrome) is site chrome")
        }
        #expect(!article.html.contains("<script"))
        #expect(article.title == "Netmap caching")
    }

    @Test func dropsTheTitleAndAvatarTheReaderAlreadyShows() throws {
        let (_, doc) = try extracted()
        #expect(try doc.select("h1").isEmpty())
        #expect(try !doc.text().hasPrefix("Netmap caching"))
        #expect(try doc.select("img[src*=me.png]").isEmpty())
    }

    @Test func removesFixedWidthsSoThePageFitsTheScreen() throws {
        let (article, doc) = try extracted()
        #expect(!article.html.contains("1200px"))
        #expect(try doc.select("[width], [style], [class]").isEmpty())
    }

    @Test func makesLinksAndImagesAbsolute() throws {
        let (_, doc) = try extracted()
        #expect(try doc.select("a").first()?.attr("href") == "https://blog.test/docs/caching")
        #expect(try doc.select("a:not([href])").text() == "go up", "in-page anchors don't lead anywhere in the reader")
        let diagram = try #require(try doc.select("figure img").first())
        #expect(try diagram.attr("src") == "https://blog.test/diagram@2x.png")
        #expect(!diagram.hasAttr("srcset"))
        #expect(!diagram.hasAttr("loading"))
    }

    @Test func leadsWithTheSharingImageWhenTheArticleDoesNot() throws {
        let (_, doc) = try extracted()
        #expect(try doc.select("img").first()?.attr("src") == "https://cdn.test/hero.png")

        let generic = page.replacingOccurrences(of: "https://cdn.test/hero.png", with: "https://cdn.test/default-og-image.png")
        let article = try #require(ArticleExtractor.extract(generic, pageURL: pageURL))
        #expect(!article.html.contains("default-og-image"))
    }

    @Test func pagesWithoutAnArticleGiveNothing() {
        #expect(ArticleExtractor.extract(#"<div id="root">Loading…</div><nav><a href="/">Home</a></nav>"#, pageURL: pageURL) == nil)
        #expect(ArticleExtractor.extract("", pageURL: pageURL) == nil)
    }

    /// A comic page like Penny Arcade's: the panels, an avatar, a news post
    /// beside the comic, and an older comic in the sidebar.
    private var comicPage: String {
        """
        <html><head><meta property="og:title" content="Victor Von Dumb"></head><body>
        <div id="logo"><img src="/img/site-logo.png"></div>
        <article class="content"><div class="comic-area"><a id="comic-panels">
          <div class="comic-panel"><img src="/comics/p1.jpg" srcset="/comics/p1.jpg 540w, /comics/p1@2x.jpg 1080w" title="Hover"></div>
          <div class="comic-panel"><img src="/comics/p2.jpg"></div>
          <div class="comic-panel"><img src="/comics/p3.jpg"></div>
        </a></div></article>
        <div id="news"><article class="content"><div class="avatar"><img src="/img/tycho.jpg" width="100"></div>
          \(paragraph)\(paragraph)
        </article></div>
        <div id="sidebar"><a class="related-comic"><img src="/comics/old.jpg"></a></div>
        </body></html>
        """
    }

    @Test func picturePostsGiveTheComicNotTheNewsBesideIt() throws {
        let article = try #require(ArticleExtractor.extract(comicPage, pageURL: pageURL, picturesFirst: true))
        let doc = try SwiftSoup.parseBodyFragment(article.html)
        #expect(try doc.select("img").array().map { try $0.attr("src") } == [
            "https://blog.test/comics/p1@2x.jpg", "https://blog.test/comics/p2.jpg", "https://blog.test/comics/p3.jpg",
        ])
        #expect(try doc.select("img").first()?.attr("title") == "Hover")
        #expect(!article.html.contains("Tailscale"))
        // Otherwise the page's text wins.
        let text = try #require(ArticleExtractor.extract(comicPage, pageURL: pageURL))
        #expect(text.html.contains("Tailscale"))
    }

    @Test func pagesOfPicturesWithoutMuchTextGiveThePictures() throws {
        // Like The Oatmeal: the strip in one container, with a line of
        // text, then thumbnails of other comics.
        let strip = (1...6).map { #"<p><img src="/blog/news/\#($0).png"></p>"# }.joined()
        let page = """
        <html><body><div class="ghost"><img src="/thumbnails/news_big.png"></div>
        <div id="blog"><div class="post"><div class="post_body"><p>I have exciting news.</p>\(strip)
        <p><a href="/comics/wombats"><img src="/thumbnails/wombats_big.png"></a></p></div></div></div>
        </body></html>
        """
        let article = try #require(ArticleExtractor.extract(page, pageURL: pageURL))
        let images = try SwiftSoup.parseBodyFragment(article.html).select("img").array().map { try $0.attr("src") }
        #expect(images == (1...6).map { "https://blog.test/blog/news/\($0).png" })
        #expect(article.html.contains("exciting news"))
    }

    @Test func picturePostsHaveLittleTextInTheFeed() {
        #expect(ArticleExtractor.isPicturePost(feedHTML: "New Comic: Victor Von Dumb"))
        #expect(ArticleExtractor.isPicturePost(feedHTML: nil))
        #expect(!ArticleExtractor.isPicturePost(feedHTML: paragraph))
    }

    /// Phoronix writes articles as text and `<br>`s around a picture, with
    /// the author's bio in a real paragraph below; the bio used to win.
    @Test func textBetweenLineBreaksIsTheArticleNotTheBioBelowIt() throws {
        let sentence = "The kernel's zlib code dates from the late 1990s, and now it is being updated, finally. "
        let page = """
            <html><body><article>
            <div class="content"><div style="text-align: center;"><img src="/deflate.png" width="800"></div>
            \(String(repeating: sentence, count: 4))<br /><br />\(String(repeating: sentence, count: 3))<br /><br />More in <a href="/git">the pull</a>.
            </div>
            <div class="bio"><p>Michael Larabel is the principal author of Phoronix.com and founded the site in 2004, with a focus on Linux hardware, performance, graphics drivers, and other topics.</p></div>
            </article></body></html>
            """
        let article = try #require(ArticleExtractor.extract(page, pageURL: URL(string: "https://www.phoronix.com/news/zlib")!))
        #expect(article.html.contains("late 1990s"))
        #expect(article.html.contains("deflate.png"))
    }

    @Test func savedPagesRoundTrip() throws {
        let article = ArticleExtractor.Article(html: "<p>Hi</p>", title: nil)
        let saved = String(decoding: ArticleExtractor.savedPage(article), as: UTF8.self)
        #expect(ArticleExtractor.fragment(fromSavedPage: saved) == "<p>Hi</p>")
        #expect(ArticleExtractor.fragment(fromSavedPage: "<html><body><p>Hi</p></body></html>") == nil)
    }
}
