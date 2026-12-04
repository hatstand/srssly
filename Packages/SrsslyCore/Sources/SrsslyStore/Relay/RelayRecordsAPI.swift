import Foundation

/// One compare-and-swap write: `expectedVersion` is the version last seen,
/// 0 for a record the relay shouldn't have yet. An empty body deletes.
public struct RelayWrite: Equatable, Sendable {
    public var id: Data
    public var expectedVersion: UInt64
    public var body: Data
}

public enum RelayWriteResult: Equatable, Sendable {
    case ok(id: Data, version: UInt64)
    /// Someone else wrote first: this is what the relay holds now.
    case conflict(RelayChange)
}

extension RelayClient {
    /// At most this many writes go in one request.
    public static let maxWrites = 200

    /// `POST /v1/records`. Each write succeeds or conflicts on its own.
    public func writeRecords(_ writes: [RelayWrite]) async throws -> [RelayWriteResult] {
        struct Write: Encodable { var id: String, expected_version: UInt64, body: String }
        struct Result: Decodable { var id: String, status: String, version: UInt64, body: String? }
        struct Response: Decodable { var results: [Result] }
        let body = try JSONEncoder().encode(["writes": writes.map {
            Write(id: $0.id.base64URL, expected_version: $0.expectedVersion, body: $0.body.base64URL)
        }])
        let (data, _) = try await send("POST", "/v1/records", body: body)
        return try JSONDecoder().decode(Response.self, from: data).results.map { r in
            guard let id = Data(base64URL: r.id) else { throw RelayError.malformedResponse }
            switch r.status {
            case "ok":
                return .ok(id: id, version: r.version)
            case "conflict":
                guard let body = Data(base64URL: r.body ?? "") else { throw RelayError.malformedResponse }
                return .conflict(RelayChange(id: id, version: r.version, body: body))
            default:
                throw RelayError.malformedResponse
            }
        }
    }
}

extension RelayError {
    static let malformedResponse = RelayError(status: 200, code: "malformed_response", message: "unexpected answer from the relay")
}

extension Data {
    /// Unpadded base64url, as the relay writes binary values.
    var base64URL: String {
        base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    init?(base64URL: String) {
        var s = base64URL.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        s += String(repeating: "=", count: (4 - s.count % 4) % 4)
        self.init(base64Encoded: s)
    }
}

/// One page of the change feed.
public struct RelayChangesPage: Equatable, Sendable {
    public var changes: [RelayChange]
    /// Where the next fetch starts. Opaque.
    public var cursor: String
    /// True when there are more changes past this page.
    public var more: Bool
}

extension RelayClient {
    /// `GET /v1/changes`: records written after `cursor`, oldest first, or
    /// every live record with no cursor. Throws `reset_required` when the
    /// cursor is no longer usable.
    public func changes(after cursor: String?, limit: Int = 500) async throws -> RelayChangesPage {
        struct Change: Decodable { var id: String, version: UInt64, body: String }
        struct Response: Decodable { var changes: [Change], cursor: String, more: Bool }
        // Cursors are base64url, which needs no escaping in a query.
        let query = cursor.map { "cursor=\($0)&" } ?? ""
        let (data, _) = try await send("GET", "/v1/changes?\(query)limit=\(limit)")
        let response = try JSONDecoder().decode(Response.self, from: data)
        return RelayChangesPage(
            changes: try response.changes.map {
                guard let id = Data(base64URL: $0.id), let body = Data(base64URL: $0.body) else {
                    throw RelayError.malformedResponse
                }
                return RelayChange(id: id, version: $0.version, body: body)
            },
            cursor: response.cursor, more: response.more
        )
    }
}
