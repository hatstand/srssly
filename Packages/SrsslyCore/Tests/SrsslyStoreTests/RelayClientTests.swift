import Foundation
import Testing
@testable import SrsslyStore

struct RelayClientTests {
    /// Records what it signed and returns its inputs as headers.
    final class FakeSigner: RelaySigner, @unchecked Sendable {
        private let lock = NSLock()
        private(set) var times: [UInt64] = []

        func headers(method: String, origin: String, pathAndQuery: String, body: Data, time: UInt64) -> [String: String] {
            lock.withLock { times.append(time) }
            return ["Srssly-Time": "\(time)", "Srssly-Signature": "\(method) \(origin) \(pathAndQuery) \(body.count)"]
        }
    }

    /// Answers requests in order, recording them.
    final class FakeTransport: @unchecked Sendable {
        private let lock = NSLock()
        private var answers: [(Int, String)]
        private(set) var requests: [URLRequest] = []

        init(_ answers: [(Int, String)]) { self.answers = answers }

        func send(_ request: URLRequest) async throws -> (Data, URLResponse) {
            let (status, body) = lock.withLock {
                requests.append(request)
                return answers.removeFirst()
            }
            let response = HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!
            return (Data(body.utf8), response)
        }
    }

    private let origin = URL(string: "https://relay.example")!
    private let fixedNow: @Sendable () -> Date = { Date(timeIntervalSince1970: 1_800_000_000) }

    @Test func signsTheExactRequest() async throws {
        let signer = FakeSigner(), transport = FakeTransport([(200, "{}")])
        let client = RelayClient(origin: origin, signer: signer, transport: transport.send, now: fixedNow)
        let (data, status) = try await client.send("POST", "/v1/records", body: Data("{}".utf8))
        #expect(status == 200 && data == Data("{}".utf8))
        let request = try #require(transport.requests.first)
        #expect(request.url?.absoluteString == "https://relay.example/v1/records")
        #expect(request.value(forHTTPHeaderField: "Srssly-Signature") == "POST https://relay.example /v1/records 2")
        #expect(request.value(forHTTPHeaderField: "Srssly-Time") == "1800000000")
        #expect(request.value(forHTTPHeaderField: "Content-Type") == "application/json")
    }

    @Test func unsignedRequestsCarryNoSignature() async throws {
        let transport = FakeTransport([(200, "{}")])
        let client = RelayClient(origin: origin, signer: nil, transport: transport.send, now: fixedNow)
        _ = try await client.send("GET", "/v1/passkeys/abc", signed: false)
        #expect(transport.requests.first?.value(forHTTPHeaderField: "Srssly-Signature") == nil)
    }

    @Test func correctsTheClockAndRetriesOnce() async throws {
        let signer = FakeSigner()
        let transport = FakeTransport([
            (401, #"{"error":"clock_skew","message":"off","server_time":1800000300}"#),
            (200, "{}"),
        ])
        let client = RelayClient(origin: origin, signer: signer, transport: transport.send, now: fixedNow)
        _ = try await client.send("GET", "/v1/changes")
        #expect(signer.times == [1_800_000_000, 1_800_000_300])
        #expect(await client.clockOffset == 300)
    }

    @Test func decodesErrors() async throws {
        let transport = FakeTransport([(409, #"{"error":"conflict","message":"changed"}"#), (502, "<html>")])
        let client = RelayClient(origin: origin, signer: FakeSigner(), transport: transport.send, now: fixedNow)
        await #expect(throws: RelayError(status: 409, code: "conflict", message: "changed", serverTime: nil)) {
            try await client.send("PUT", "/v1/account/keys", body: Data())
        }
        await #expect(throws: RelayError(status: 502, code: "http_502", message: "", serverTime: nil)) {
            try await client.send("GET", "/v1/changes")
        }
    }

    @Test func signedRequestsNeedASigner() async {
        let client = RelayClient(origin: origin, signer: nil, transport: FakeTransport([]).send, now: fixedNow)
        await #expect(throws: RelayError.self) { try await client.send("GET", "/v1/changes") }
    }
}
