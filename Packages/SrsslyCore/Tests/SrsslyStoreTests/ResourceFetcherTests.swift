import Foundation
import Testing
@testable import SrsslyStore

/// Serves `https://r.test/` URLs, redirecting `/old.png` to plain http, and
/// fails anything else so a plain http request shows up as an error.
private final class HTTPSOnlyProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        let url = request.url!
        guard url.scheme == "https" else {
            client?.urlProtocol(self, didFailWithError: URLError(.appTransportSecurityRequiresSecureConnection))
            return
        }
        if url.path == "/old.png" {
            let response = HTTPURLResponse(url: url, statusCode: 301, httpVersion: nil, headerFields: ["Location": "http://r.test/new.png"])!
            client?.urlProtocol(self, wasRedirectedTo: URLRequest(url: URL(string: "http://r.test/new.png")!), redirectResponse: response)
            return
        }
        let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: ["Content-Type": "image/png"])!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(url.path.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}

@Suite struct ResourceFetcherTests {
    let fetcher: HTTPResourceFetcher = {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [HTTPSOnlyProtocol.self]
        let session = URLSession(configuration: config)
        return HTTPResourceFetcher(wifiOnly: session, anyNetwork: session)
    }()

    @Test func plainHTTPIsFetchedOverHTTPS() async throws {
        let resource = try await fetcher.fetch(URL(string: "http://r.test/a.png")!, allowsCellular: true)
        #expect(resource.data == Data("/a.png".utf8))
        #expect(resource.finalURL == URL(string: "https://r.test/a.png"))
    }

    @Test func redirectToPlainHTTPIsFollowedOverHTTPS() async throws {
        let resource = try await fetcher.fetch(URL(string: "https://r.test/old.png")!, allowsCellular: false)
        #expect(resource.data == Data("/new.png".utf8))
    }
}
