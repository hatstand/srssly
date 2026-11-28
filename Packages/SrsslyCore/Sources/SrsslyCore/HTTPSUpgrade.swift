import Foundation

extension URL {
    /// This URL with `http` swapped for `https`; any other URL as it is.
    ///
    /// App Transport Security blocks plain http, and most old `http` feed,
    /// page and image URLs work over https anyway. A port of 80 is dropped
    /// with the scheme; any other port is kept.
    public var upgradedToHTTPS: URL {
        guard scheme?.lowercased() == "http",
              var components = URLComponents(url: self, resolvingAgainstBaseURL: true)
        else { return self }
        components.scheme = "https"
        if components.port == 80 { components.port = nil }
        return components.url ?? self
    }
}

extension URLRequest {
    /// This request, sent over https if it was going to use plain http.
    public var upgradedToHTTPS: URLRequest {
        guard let url, url.scheme?.lowercased() == "http" else { return self }
        var request = self
        request.url = url.upgradedToHTTPS
        return request
    }
}
