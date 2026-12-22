import Foundation
import SrsslyCore
import SwiftSoup
import Testing
@testable import SrsslyStore

/// The bonus panel never showed because SMBC sends its pages with HTTP 500.
/// These run the real saved pages through each step.
@Suite struct SMBCRegressionTests {
    let site = SiteScripts.bundled.site(article: URL(string: "https://www.smbc-comics.com/"), feed: nil)!

    @Test(arguments: SMBCFixtures.comics)
    func fetcherReadsTheRealPageDespiteThe500(comic: String) async throws {
        let session = SMBCFixtures.PageProtocol.session()
        let fetcher = HTTPResourceFetcher(wifiOnly: session, anyNetwork: session)
        let url = SMBCFixtures.pageURL(comic)

        await #expect(throws: ResourceFetchError.http(status: 500)) {
            _ = try await fetcher.fetch(url, allowsCellular: false)
        }
        let page = try await fetcher.fetch(url, allowsCellular: false, acceptsErrorStatus: site.pagesHaveErrorStatus)
        #expect(page.data == (try SMBCFixtures.data(comic, "html")))
    }

    @Test(arguments: SMBCFixtures.comics)
    func realPageHasTheComicHoverTextAndBonusPanel(comic: String) throws {
        let images = SiteScripts.bundled.pageExtras(
            site: site.name, html: try SMBCFixtures.page(comic), pageURL: SMBCFixtures.pageURL(comic)
        ).images
        #expect(images.count == 2)
        #expect(images.first?.title?.isEmpty == false, "hover text")
        #expect(images.last?.url.lastPathComponent.hasSuffix("after.webp") == true, "bonus panel")

        // The feed shows the same main comic, so only the bonus is extra.
        let feedHTML = try #require(try SMBCFixtures.item(comic).summaryHTML)
        #expect(feedHTML.contains(try #require(images.first).url.absoluteString))
        #expect(!feedHTML.contains(try #require(images.last).url.absoluteString))
    }

    @Test(arguments: SMBCFixtures.comics)
    func readerShowsTheRealBonusPanelBehindTheRedButton(comic: String) throws {
        let link = SMBCFixtures.pageURL(comic)
        let page = SiteScripts.bundled.pageExtras(site: site.name, html: try SMBCFixtures.page(comic), pageURL: link)
        let extras = page.images
        let item = ReaderDocument.Item(
            title: comic, byline: "", link: link, html: try SMBCFixtures.item(comic).summaryHTML,
            extraImages: extras, showsImageTitles: site.showsImageTitles, hidesExtraImages: page.hidden
        )
        let doc = try SwiftSoup.parse(ReaderDocument.feedContent(item, cached: { _ in nil }))
        let bonus = try doc.select("details.srssly-bonus figure img")
        #expect(bonus.size() == 1)
        #expect(try bonus.attr("src") == extras.last?.url.absoluteString)
        #expect(try doc.select("img").size() == 2, "the main comic isn't repeated")
        #expect(try doc.select("p.srssly-hover-text").text() == extras.first?.title)
    }
}
