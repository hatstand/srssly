import Foundation
import Testing
@testable import SrsslyCore

/// The shared site scripts in JavaScriptCore, held to the cases every host
/// runs (sites/conformance.json), so iOS and the web can't drift.
@Suite struct SiteScriptsTests {
    static let sitesDir = URL(filePath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().appending(path: "sites")

    struct Conformance: Decodable {
        struct SiteFor: Decodable {
            var articleHost: String?
            var feedHost: String?
            var expect: SiteInfo?
        }
        struct Extras: Decodable {
            var site: String
            var page: String
            var pageURL: URL
            var expect: PageExtras
        }
        var apiVersion: Int
        var siteFor: [SiteFor]
        var pageExtras: [Extras]
    }

    static let conformance: Conformance = {
        let data = try! Data(contentsOf: sitesDir.appending(path: "conformance.json"))
        return try! JSONDecoder().decode(Conformance.self, from: data)
    }()

    let scripts = SiteScripts.bundled

    @Test func bundlesTheSharedScripts() throws {
        let shared = try String(contentsOf: Self.sitesDir.appending(path: "sites.js"), encoding: .utf8)
        // On failure: cp sites/sites.js Packages/SrsslyCore/Sources/SrsslyCore/Resources/
        #expect(SiteScripts.bundledSource == shared)
    }

    @Test func bundlesTheScriptsForThisContract() {
        #expect(Self.conformance.apiVersion == SiteScripts.apiVersion)
        #expect(scripts.site(article: URL(string: "https://xkcd.com/1/"), feed: nil)?.name == "xkcd")
    }

    @Test(arguments: SiteScriptsTests.conformance.siteFor.indices)
    func findsSitesAsTheConformanceCasesSay(_ index: Int) {
        let c = Self.conformance.siteFor[index]
        let url = { (host: String?) in host.flatMap { URL(string: "https://\($0)/a") } }
        #expect(scripts.site(article: url(c.articleHost), feed: url(c.feedHost)) == c.expect)
    }

    @Test(arguments: SiteScriptsTests.conformance.pageExtras.indices)
    func givesTheConformanceCasesPageExtras(_ index: Int) throws {
        let c = Self.conformance.pageExtras[index]
        let html = try String(contentsOf: Self.sitesDir.appending(path: "fixtures/\(c.page)"), encoding: .utf8)
        #expect(scripts.pageExtras(site: c.site, html: html, pageURL: c.pageURL) == c.expect)
    }

    @Test func scriptsForANewerContractAddNothing() {
        let newer = SiteScripts(source: """
            globalThis.srsslySites = { apiVersion: 99, siteFor: () => ({ name: "x", showsImageTitles: false,
              pagesHaveErrorStatus: false, readsPage: false }), pageExtras: async () => ({ images: [], hidden: true }) };
            """)
        #expect(newer.site(article: URL(string: "https://xkcd.com/"), feed: nil) == nil)
        #expect(SiteScripts(source: "throw new Error('broken')").site(article: URL(string: "https://xkcd.com/"), feed: nil) == nil)
    }
}
