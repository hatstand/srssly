import Foundation
import SwiftSoup
import Testing
@testable import SrsslyCore

@Suite struct OfflinePreviewTests {
    let url = URL(string: "https://theoatmeal.com/comics/oracle_scars")!
    let teaser = #"<a href="https://theoatmeal.com/comics/oracle_scars"><img src="https://s3.amazonaws.com/theoatmeal-img/thumbnails/oracle_scars.png"></a>"#

    private func item() -> ReaderDocument.Item {
        .init(title: "Oracle scars", byline: "The Oatmeal", link: url, html: teaser)
    }

    private func images(_ html: String) throws -> [String] {
        try SwiftSoup.parse(html).select("img").array().map { try $0.attr("src") }
    }

    @Test func onlyArticleAndFullPageNeedThePage() {
        #expect(CacheMode.allCases.filter(OfflinePreview.needsPage) == [.extractedArticle, .fullPage])
    }

    @Test func feedContentShowsTheFeedsTeaserEvenWithThePage() throws {
        let page = try Fixture.string("theoatmeal-comic-oracle_scars.html")
        let html = OfflinePreview.html(item(), mode: .feedContent, page: page, pageURL: url)
        #expect(try images(html) == ["https://s3.amazonaws.com/theoatmeal-img/thumbnails/oracle_scars.png"])
        #expect(html.contains("srssly-title"))
    }

    @Test func articleShowsTheComicFromThePageInTheReaderStyle() throws {
        let page = try Fixture.string("theoatmeal-comic-oracle_scars.html")
        let html = OfflinePreview.html(item(), mode: .extractedArticle, page: page, pageURL: url)
        let images = try images(html)
        #expect(images.first == "https://s3.amazonaws.com/theoatmeal-img/comics/oracle_scars/oracle_scars.png")
        #expect(!images.contains { $0.contains("/thumbnails/") })
        #expect(try SwiftSoup.parse(html).select("h1.srssly-title").text() == "Oracle scars")
    }

    @Test func fullPageKeepsTheWholePageFittedToTheScreen() throws {
        let page = try Fixture.string("theoatmeal-comic-oracle_scars.html")
        let doc = try SwiftSoup.parse(OfflinePreview.html(item(), mode: .fullPage, page: page, pageURL: url))
        #expect(try doc.select("h1.srssly-title").isEmpty())
        #expect(try !doc.select("style#srssly-fit").isEmpty())
        #expect(try doc.select("script").isEmpty())
    }

    @Test func articleWithNothingToExtractKeepsTheWholePage() throws {
        let page = "<html><head><title>Empty</title></head><body><nav>Menu</nav></body></html>"
        let doc = try SwiftSoup.parse(OfflinePreview.html(item(), mode: .extractedArticle, page: page, pageURL: url))
        #expect(try !doc.select("style#srssly-fit").isEmpty())
    }

    @Test func withoutThePageShowsTheFeedContent() throws {
        let html = OfflinePreview.html(item(), mode: .fullPage, page: nil, pageURL: nil)
        #expect(try images(html) == ["https://s3.amazonaws.com/theoatmeal-img/thumbnails/oracle_scars.png"])
    }
}
