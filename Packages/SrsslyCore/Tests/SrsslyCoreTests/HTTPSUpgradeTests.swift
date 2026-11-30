import Foundation
import Testing
import SrsslyCore

@Suite struct HTTPSUpgradeTests {
    @Test(arguments: [
        ("http://example.com/feed?a=1#top", "https://example.com/feed?a=1#top"),
        ("HTTP://Example.com/feed", "https://Example.com/feed"),
        ("http://example.com:80/feed", "https://example.com/feed"),
        ("http://example.com:8080/feed", "https://example.com:8080/feed"),
        ("https://example.com/feed", "https://example.com/feed"),
        ("feed://example.com/feed", "feed://example.com/feed"),
        ("srssly-cache://resource/a.png", "srssly-cache://resource/a.png"),
    ])
    func upgradesOnlyHTTP(_ input: String, _ expected: String) {
        #expect(URL(string: input)!.upgradedToHTTPS == URL(string: expected)!)
    }

    @Test func upgradesRequestAndKeepsHeaders() {
        var request = URLRequest(url: URL(string: "http://example.com/a.png")!)
        request.setValue("x", forHTTPHeaderField: "User-Agent")
        let upgraded = request.upgradedToHTTPS
        #expect(upgraded.url == URL(string: "https://example.com/a.png"))
        #expect(upgraded.value(forHTTPHeaderField: "User-Agent") == "x")
    }
}
