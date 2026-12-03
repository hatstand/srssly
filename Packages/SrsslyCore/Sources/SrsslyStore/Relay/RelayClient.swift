import Foundation

/// Signs relay requests. The app's implementation wraps SrsslyKeys'
/// `Session.signRequest`; this package doesn't link the Rust core.
public protocol RelaySigner: Sendable {
    /// The `Srssly-*` headers for one request, signed over exactly these
    /// values and a fresh nonce.
    func headers(method: String, origin: String, pathAndQuery: String, body: Data, time: UInt64) -> [String: String]
}

/// A non-2xx answer from the relay (docs/sync-protocol.md, "Error codes").
public struct RelayError: Error, Equatable {
    public var status: Int
    /// Stable: act on this, never on `message`.
    public var code: String
    public var message: String
    /// The relay's clock, sent with `clock_skew`.
    public var serverTime: UInt64?
}

/// HTTP to the sync relay: JSON bodies, request signing, error decoding and
/// clock correction. Endpoint calls build on `send`.
public actor RelayClient {
    public typealias Transport = @Sendable (URLRequest) async throws -> (Data, URLResponse)

    public let origin: URL
    private let signer: RelaySigner?
    private let transport: Transport
    private let now: @Sendable () -> Date
    /// Seconds to add to this device's clock to get the relay's.
    private(set) var clockOffset: Int64 = 0

    public init(
        origin: URL = URL(string: "https://srssly.purplehatstands.com")!,
        signer: RelaySigner?,
        transport: @escaping Transport = { try await URLSession.shared.data(for: $0) },
        now: @escaping @Sendable () -> Date = { .now }
    ) {
        self.origin = origin
        self.signer = signer
        self.transport = transport
        self.now = now
    }

    /// Sends one request and returns the body of a 2xx answer. Signed
    /// requests that fail with `clock_skew` are signed again, once, with the
    /// relay's time.
    public func send(_ method: String, _ pathAndQuery: String, body: Data? = nil, signed: Bool = true) async throws -> (Data, Int) {
        do {
            return try await attempt(method, pathAndQuery, body: body, signed: signed)
        } catch let error as RelayError where error.code == "clock_skew" && signed {
            guard let serverTime = error.serverTime else { throw error }
            clockOffset = Int64(serverTime) - Int64(now().timeIntervalSince1970)
            return try await attempt(method, pathAndQuery, body: body, signed: signed)
        }
    }

    private func attempt(_ method: String, _ pathAndQuery: String, body: Data?, signed: Bool) async throws -> (Data, Int) {
        guard let url = URL(string: pathAndQuery, relativeTo: origin) else { throw URLError(.badURL) }
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.httpBody = body
        if body != nil { request.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        if signed {
            guard let signer else { throw RelayError(status: 401, code: "unauthorized", message: "not signed in") }
            let time = UInt64(max(0, Int64(now().timeIntervalSince1970) + clockOffset))
            let origin = origin.absoluteString.hasSuffix("/") ? String(origin.absoluteString.dropLast()) : origin.absoluteString
            for (name, value) in signer.headers(method: method, origin: origin, pathAndQuery: pathAndQuery, body: body ?? Data(), time: time) {
                request.setValue(value, forHTTPHeaderField: name)
            }
        }
        let (data, response) = try await transport(request)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else { throw Self.error(status: status, body: data) }
        return (data, status)
    }

    private struct ErrorBody: Decodable {
        var error: String
        var message: String?
        var server_time: UInt64?
    }

    static func error(status: Int, body: Data) -> RelayError {
        let decoded = try? JSONDecoder().decode(ErrorBody.self, from: body)
        return RelayError(
            status: status, code: decoded?.error ?? "http_\(status)",
            message: decoded?.message ?? "", serverTime: decoded?.server_time
        )
    }
}
