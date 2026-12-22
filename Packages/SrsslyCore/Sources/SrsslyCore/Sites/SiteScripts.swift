import Foundation
import JavaScriptCore
import SrsslyRust

/// A site's settings from the shared site scripts.
public struct SiteInfo: Sendable, Equatable, Decodable {
    public var name: String
    /// Overrides cache-mode detection; the subscription's own setting wins.
    public var cacheMode: CacheMode?
    /// Whether image title text is hover text, shown as a caption.
    public var showsImageTitles: Bool
    /// Whether the site sends real pages with an error status (SMBC: 500).
    public var pagesHaveErrorStatus: Bool
    /// Whether the site's page hook should see each article's page.
    public var readsPage: Bool
}

/// What a site's page hook adds to an article.
public struct PageExtras: Sendable, Equatable, Decodable {
    /// Images the feed leaves out; those already in the article are skipped.
    public var images: [ImageReference]
    /// Whether they start hidden behind a button, like SMBC's red button.
    public var hidden: Bool

    public static let none = PageExtras(images: [], hidden: false)
}

/// Runs the site scripts shared with the web client (`sites/sites.js`, its
/// contract in `sites/types.d.ts`) in JavaScriptCore. Scripts get a `Page`
/// whose calls are answered by the shared Rust code, so a site is handled
/// the same way on every platform.
public final class SiteScripts: @unchecked Sendable {
    /// The scripts bundled with the app.
    public static let bundled = SiteScripts(source: bundledSource)
    /// The contract version this host implements.
    public static let apiVersion = 1

    // A JSContext must be used by one thread at a time.
    private let lock = NSLock()
    private let context: JSContext
    private let sites: JSValue?

    public init(source: String) {
        context = JSContext()
        let images: @convention(block) (String, String, String) -> String = { html, url, selector in
            let found = matchingImages(html: html, pageUrl: url, selector: selector).map { image in
                ["url": image.url, "alt": image.alt, "title": image.title].compactMapValues { $0 }
            }
            let data = (try? JSONSerialization.data(withJSONObject: found)) ?? Data("[]".utf8)
            return String(decoding: data, as: UTF8.self)
        }
        context.setObject(unsafeBitCast(images, to: AnyObject.self), forKeyedSubscript: "__srsslyMatchingImages" as NSString)
        context.evaluateScript(source)
        let sites = context.objectForKeyedSubscript("srsslySites")
        let version = sites?.objectForKeyedSubscript("apiVersion")?.toInt32() ?? 0
        // A script for a newer contract (or one that failed to run) adds nothing.
        self.sites = sites?.isObject == true && Int(version) <= Self.apiVersion ? sites : nil
    }

    /// The site for an article: by its link, else its feed's URL.
    public func site(article link: URL?, feed: URL?) -> SiteInfo? {
        lock.withLock {
            let args: [Any] = [link?.host() ?? NSNull(), feed?.host() ?? NSNull()]
            guard let info = sites?.invokeMethod("siteFor", withArguments: args), info.isObject else { return nil }
            return decode(SiteInfo.self, info)
        }
    }

    /// Runs the named site's page hook on an article's fetched page.
    public func pageExtras(site: String, html: String, pageURL: URL) -> PageExtras {
        lock.withLock {
            guard sites != nil else { return .none }
            let run = context.evaluateScript("""
                (site, html, url) => srsslySites.pageExtras(site, {
                  url, images: async (selector) => JSON.parse(__srsslyMatchingImages(html, url, selector)),
                })
                """)
            guard let promise = run?.call(withArguments: [site, html, pageURL.absoluteString]) else { return .none }
            // JavaScriptCore runs pending promise jobs as each call from Swift
            // returns, so a hook that only awaits the Page has settled by the
            // time `then` returns. One that waits on anything else adds nothing.
            var result: JSValue?
            let settled: @convention(block) (JSValue) -> Void = { result = $0 }
            promise.invokeMethod("then", withArguments: [unsafeBitCast(settled, to: AnyObject.self)])
            return result.flatMap { decode(PageExtras.self, $0) } ?? .none
        }
    }

    private func decode<T: Decodable>(_ type: T.Type, _ value: JSValue) -> T? {
        guard let json = context.objectForKeyedSubscript("JSON")?.invokeMethod("stringify", withArguments: [value])?.toString()
        else { return nil }
        return try? JSONDecoder().decode(type, from: Data(json.utf8))
    }

    /// The bundled `sites.js`: a copy of `sites/sites.js`, since SwiftPM
    /// copies a symlinked resource as the link, which breaks in the bundle.
    static var bundledSource: String {
        guard let url = Bundle.module.url(forResource: "sites", withExtension: "js"),
              let source = try? String(contentsOf: url, encoding: .utf8)
        else { return "" }
        return source
    }
}
