import Foundation
import SrsslyCore
import Testing

/// Real SMBC responses saved on 2026-11-28: the RSS feed, and three comic
/// pages that the site served with HTTP 500 (it sends every page that way).
enum SMBCFixtures {
    static let comics = ["mustache", "breed", "staring"]

    static func data(_ name: String, _ ext: String) throws -> Data {
        let url = try #require(Bundle.module.url(forResource: name, withExtension: ext, subdirectory: "Fixtures/SMBC"))
        return try Data(contentsOf: url)
    }

    static func page(_ comic: String) throws -> String {
        String(decoding: try data(comic, "html"), as: UTF8.self)
    }

    static func pageURL(_ comic: String) -> URL {
        URL(string: "https://www.smbc-comics.com/comic/\(comic)")!
    }

    /// The feed item linking to a comic.
    static func item(_ comic: String) throws -> ParsedItem {
        let feed = try FeedParser.parse(try data("rss", "xml"))
        return try #require(feed.items.first { $0.link == pageURL(comic) })
    }

    /// Serves real pages with their real status, to a URLSession.
    final class PageProtocol: URLProtocol, @unchecked Sendable {
        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
        override func startLoading() {
            let url = request.url!
            guard let body = try? SMBCFixtures.data(url.lastPathComponent, "html") else {
                client?.urlProtocol(self, didFailWithError: URLError(.cannotFindHost))
                return
            }
            let response = HTTPURLResponse(url: url, statusCode: 500, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "text/html; charset=UTF-8"])!
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: body)
            client?.urlProtocolDidFinishLoading(self)
        }
        override func stopLoading() {}

        static func session() -> URLSession {
            let config = URLSessionConfiguration.ephemeral
            config.protocolClasses = [PageProtocol.self]
            return URLSession(configuration: config)
        }
    }
}
