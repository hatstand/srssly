import Foundation
@testable import SrsslyStore

/// An in-memory relay for sync tests: compare-and-swap writes and a change
/// feed, per docs/sync-protocol.md, without signatures or size checks.
final class FakeRelay: @unchecked Sendable {
    private let lock = NSLock()
    private(set) var records: [Data: RelayChange] = [:]
    private var sequence: UInt64 = 0
    private(set) var requests: [String] = []
    /// Cursors below this get `reset_required`, as after compaction.
    var floor: UInt64 = 0
    /// Answers every request with a 503, as when the relay is down.
    var unavailable = false

    var client: RelayClient {
        RelayClient(origin: URL(string: "https://relay.test")!, signer: FakeSigner()) { [self] in try handle($0) }
    }

    /// A write from another device.
    func put(id: Data, body: Data) {
        lock.withLock {
            sequence += 1
            records[id] = RelayChange(id: id, version: sequence, body: body)
        }
    }

    private func handle(_ request: URLRequest) throws -> (Data, URLResponse) {
        let url = request.url!
        let path = url.path()
        lock.withLock { requests.append("\(request.httpMethod!) \(path)") }
        if unavailable {
            return (Data(), HTTPURLResponse(url: url, statusCode: 503, httpVersion: nil, headerFields: nil)!)
        }
        let json: Any
        switch path {
        case "/v1/records":
            let writes = try JSONSerialization.jsonObject(with: request.httpBody!) as! [String: [[String: Any]]]
            json = ["results": writes["writes"]!.map(write)]
        case "/v1/changes":
            let query = URLComponents(url: url, resolvingAgainstBaseURL: true)?.queryItems ?? []
            let cursor = query.first { $0.name == "cursor" }?.value.flatMap { UInt64($0) }
            let limit = query.first { $0.name == "limit" }?.value.flatMap { Int($0) } ?? 500
            if let cursor, cursor < floor {
                let body = Data(#"{"error":"reset_required","message":""}"#.utf8)
                return (body, HTTPURLResponse(url: url, statusCode: 410, httpVersion: nil, headerFields: nil)!)
            }
            json = lock.withLock { changes(after: cursor, limit: limit) }
        default:
            return (Data(), HTTPURLResponse(url: url, statusCode: 404, httpVersion: nil, headerFields: nil)!)
        }
        let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
        return (try JSONSerialization.data(withJSONObject: json), response)
    }

    private func changes(after cursor: UInt64?, limit: Int) -> [String: Any] {
        let all = records.values.filter { $0.version > (cursor ?? 0) && (cursor != nil || !$0.body.isEmpty) }
            .sorted { $0.version < $1.version }
        let page = all.prefix(limit)
        let more = all.count > limit
        return [
            "changes": page.map { ["id": $0.id.base64URL, "version": $0.version, "body": $0.body.base64URL] },
            "cursor": String(more ? page.last!.version : sequence),
            "more": more,
        ]
    }

    private func write(_ w: [String: Any]) -> [String: Any] {
        lock.withLock {
            let id = Data(base64URL: w["id"] as! String)!
            let body = Data(base64URL: w["body"] as! String)!
            let current = records[id] ?? RelayChange(id: id, version: 0, body: Data())
            if current.body == body { return ["id": id.base64URL, "status": "ok", "version": current.version] }
            guard current.version == (w["expected_version"] as! NSNumber).uint64Value else {
                return ["id": id.base64URL, "status": "conflict", "version": current.version, "body": current.body.base64URL]
            }
            sequence += 1
            records[id] = RelayChange(id: id, version: sequence, body: body)
            return ["id": id.base64URL, "status": "ok", "version": sequence]
        }
    }

    struct FakeSigner: RelaySigner {
        func headers(method: String, origin: String, pathAndQuery: String, body: Data, time: UInt64) -> [String: String] { [:] }
    }
}
/// Record "sealing" that leaves content readable: the ID is the name and
/// the body is the content, behind the keyring's first byte, which must
/// match to open.
struct FakeSealer: RecordSealer {
    var keyring: UInt8 = 1

    static func id(_ name: String) -> Data { Data(name.utf8) }

    func recordID(name: String) -> Data { Self.id(name) }

    func seal(name: String, content: Data) throws -> (id: Data, body: Data) {
        (Self.id(name), Data([keyring]) + content)
    }

    func open(id: Data, body: Data) throws -> Data {
        guard body.first == keyring else { throw RelayRecordError.missingField }
        return Data(body.dropFirst())
    }
}

struct FakeKeys: RelayKeys {
    func openKeyring(_ body: Data) throws -> any RecordSealer { FakeSealer(keyring: body.first ?? 0) }
}
