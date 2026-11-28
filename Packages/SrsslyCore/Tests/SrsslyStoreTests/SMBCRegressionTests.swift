import Foundation
import SrsslyCore
import Testing
@testable import SrsslyStore

/// The bonus panel never showed because SMBC sends its pages with HTTP 500.
/// These run the real saved pages through each step.
@Suite struct SMBCRegressionTests {
    let rule = SiteRules.builtIn.first { $0.name == "SMBC" }!

    @Test(arguments: SMBCFixtures.comics)
    func fetcherReadsTheRealPageDespiteThe500(comic: String) async throws {
        let session = SMBCFixtures.PageProtocol.session()
        let fetcher = HTTPResourceFetcher(wifiOnly: session, anyNetwork: session)
        let url = SMBCFixtures.pageURL(comic)

        await #expect(throws: ResourceFetchError.http(status: 500)) {
            _ = try await fetcher.fetch(url, allowsCellular: false)
        }
        let page = try await fetcher.fetch(url, allowsCellular: false, acceptsErrorStatus: rule.pagesHaveErrorStatus)
        #expect(page.data == (try SMBCFixtures.data(comic, "html")))
    }

    @Test(arguments: SMBCFixtures.comics)
    func realPageHasTheComicHoverTextAndBonusPanel(comic: String) throws {
        let images = SiteRules.pageImages(
            try SMBCFixtures.page(comic), pageURL: SMBCFixtures.pageURL(comic), selectors: rule.pageImageSelectors
        )
        #expect(images.count == 2)
        #expect(images.first?.title?.isEmpty == false, "hover text")
        #expect(images.last?.url.lastPathComponent.hasSuffix("after.webp") == true, "bonus panel")

        // The feed shows the same main comic, so only the bonus is extra.
        let feedHTML = try #require(try SMBCFixtures.item(comic).summaryHTML)
        #expect(feedHTML.contains(try #require(images.first).url.absoluteString))
        #expect(!feedHTML.contains(try #require(images.last).url.absoluteString))
    }
}
